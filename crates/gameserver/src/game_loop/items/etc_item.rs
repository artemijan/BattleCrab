//! EtcItem "use" handlers: the ItemHandler dispatch, seeds, item skills,
//! consume checks and extractables.

use super::destroy_item_by_id;
use super::use_shot_item;
use crate::data::item_data::kinds::ItemHandler;
use crate::game_loop::skills::item_skills;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc, skills};

use crate::game_loop::character::inventory;
use crate::game_loop::net::broadcast;
use crate::model::inventory::Inventory;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;
use tracing::warn;

/// The carried item's id with its template's handler, reuse and group.
fn item_facts(
    world: &World,
    object_id: i32,
    item_object_id: i32,
) -> Option<(i32, ItemHandler, i32, i32)> {
    let item = world
        .objects
        .get_component::<Inventory>(&object_id)?
        .by_object_id(item_object_id)?;
    let t = world.data.item_data.get(item.item_id);
    Some((
        item.item_id,
        t.map(|t| t.handler).unwrap_or_default(),
        t.map_or(0, |t| t.reuse_delay),
        t.map_or(0, |t| t.shared_reuse_group),
    ))
}

/// The `EtcItem` branch of `UseItem.runImpl`: the handler, then on a true
/// answer the item's reuse with its group gauge and `OnItemUse` (the
/// `useitem` daily mission).
pub(super) fn use_etc_item(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) {
    let Some((item_id, handler, reuse_delay, shared_reuse_group)) =
        item_facts(world, object_id, item_object_id)
    else {
        return;
    };
    // `UseItem`: an extractable item does nothing while the auto peel runs.
    if super::auto_peel::is_peeling(world, object_id)
        && world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| !t.capsuled_items.is_empty())
    {
        return;
    }
    // `handler.onItemUse(...)` returned true: the item's reuse starts (the
    // skill's own reuse is the cast's business), then `OnItemUse` fires.
    if run_handler(
        world,
        client_id,
        object_id,
        item_object_id,
        item_id,
        handler,
    ) {
        if reuse_delay > 0 {
            super::item_reuse::add_stamp(world, object_id, item_object_id, item_id, reuse_delay);
            super::item_reuse::send_shared_group_update(
                world,
                client_id,
                item_id,
                shared_reuse_group,
                reuse_delay as i64,
                reuse_delay,
            );
        }
        crate::game_loop::character::daily_missions::on_item_use(world, object_id, item_id);
    }
    // `UseItem`'s tail, whatever the handler answered: a mineral (a life stone)
    // opens the variation window with itself in it, an ensoul stone opens the
    // ensoul window.
    if world.data.variations.has_variation(item_id) {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::ex_show_variation_make_window(),
        );
        helpers::send_to_client(
            world,
            client_id,
            server_packets::ex_put_intensive_result_for_variation_make_item(item_object_id),
        );
    } else if world.data.ensoul.stone(item_id).is_some() {
        helpers::send_to_client(world, client_id, server_packets::ex_show_ensoul_window());
    }
}

/// `AutoUseTaskManager`'s item legs (supply items, the potion, the pet
/// potion): skipped while the item's **own** stamp runs (no group check, no
/// message), the handler, then on a true answer the stamp with no gauge, and
/// `OnItemUse` only where Java fires it (`notify`: not the pet potion).
pub(crate) fn auto_use_item(world: &mut World, player_oid: i32, item_object_id: i32, notify: bool) {
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    let Some((item_id, handler, reuse_delay, _)) = item_facts(world, player_oid, item_object_id)
    else {
        return;
    };
    if reuse_delay > 0 && super::item_reuse::item_remaining(world, player_oid, item_object_id) > 0 {
        return;
    }
    if run_handler(
        world,
        client_id,
        player_oid,
        item_object_id,
        item_id,
        handler,
    ) {
        if reuse_delay > 0 {
            super::item_reuse::add_stamp(world, player_oid, item_object_id, item_id, reuse_delay);
        }
        if notify {
            crate::game_loop::character::daily_missions::on_item_use(world, player_oid, item_id);
        }
    }
}

/// `AutoPotionTaskManager`'s `getHandler(...).onItemUse(player, potion,
/// false)`: the handler alone — no reuse gate, no stamp, no event.
pub(crate) fn use_item_handler(world: &mut World, player_oid: i32, item_object_id: i32) {
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    if let Some((item_id, handler, ..)) = item_facts(world, player_oid, item_object_id) {
        run_handler(
            world,
            client_id,
            player_oid,
            item_object_id,
            item_id,
            handler,
        );
    }
}

/// `ExRequestItemAutoPeel`'s `getHandler(item.getEtcItem()).onItemUse(player,
/// item, false)` on the request's item id: `None` with no handler. The
/// extractable handler runs by id, as the box may be gone.
pub(super) fn run_item_handler(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
    item_id: i32,
) -> Option<bool> {
    let handler = world.data.item_data.get(item_id).map(|t| t.handler)?;
    match handler {
        ItemHandler::None => None,
        ItemHandler::ExtractableItems => Some(extract_by_id(
            world,
            client_id,
            object_id,
            item_object_id,
            item_id,
        )),
        _ => Some(run_handler(
            world,
            client_id,
            object_id,
            item_object_id,
            item_id,
            handler,
        )),
    }
}

/// `ItemHandler.getHandler(etcItem).onItemUse(...)`: each arm answers Java's
/// bool; an item with no handler is Java's "Unmanaged Item handler" leg.
fn run_handler(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
    item_id: i32,
    handler: ItemHandler,
) -> bool {
    match handler {
        ItemHandler::ExtractableItems => extract_item(world, client_id, object_id, item_object_id),
        // `ItemSkills`: "Item skills not allowed on Olympiad".
        ItemHandler::ItemSkills => {
            if crate::game_loop::olympiad::in_match(world, object_id) {
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::THE_ITEM_CANNOT_BE_USED_IN_THE_OLYMPIAD,
                );
                return false;
            }
            use_item_skills(world, client_id, object_id, item_object_id)
        }
        ItemHandler::ItemSkillsTemplate => {
            use_item_skills(world, client_id, object_id, item_object_id)
        }
        ItemHandler::Elixir => use_elixir(world, client_id, object_id, item_object_id),
        ItemHandler::Seed => use_seed_item(world, client_id, object_id, item_object_id),
        ItemHandler::SoulShots
        | ItemHandler::BlessedSoulShots
        | ItemHandler::SpiritShot
        | ItemHandler::BlessedSpiritShot
        | ItemHandler::BeastSoulShot
        | ItemHandler::BeastSpiritShot
        | ItemHandler::FishShots => use_shot_item(world, object_id, item_id, handler),
        ItemHandler::EnchantScrolls => {
            crate::game_loop::items::enchant::open(world, client_id, object_id, item_object_id)
        }
        ItemHandler::BlessingScrolls => super::blessing::open(world, client_id, object_id, item_id),
        ItemHandler::Appearance => {
            super::appearance::use_stone(world, client_id, object_id, item_object_id, item_id)
        }
        ItemHandler::Recipes => crate::game_loop::commerce::crafting::learn_recipe(
            world,
            client_id,
            object_id,
            item_object_id,
        ),
        // `SummonItems extends ItemSkillsTemplate` — the guards, then the same
        // cast. `use_item_skills` is what parks the collar as Java's
        // `PetItemHolder`, so the delegation is not a shortcut: it is where the
        // summon effect gets the item it needs.
        ItemHandler::SummonItems => {
            summon_item_allowed(world, client_id, object_id)
                && use_item_skills(world, client_id, object_id, item_object_id)
        }
        ItemHandler::Book => read_book(world, client_id, object_id, item_object_id),
        ItemHandler::RollingDice => roll_dice(world, client_id, object_id, item_object_id),
        ItemHandler::PetFood => feed_mount(world, client_id, object_id, item_object_id),
        ItemHandler::MercTicket => crate::game_loop::siege::use_mercenary_ticket(
            world,
            client_id,
            object_id,
            item_object_id,
            item_id,
        ),
        ItemHandler::ClassChangeCoupon => {
            crate::game_loop::character::class_coupon::use_coupon(world, object_id, item_id)
        }
        ItemHandler::AddSpiritExp => {
            crate::game_loop::character::elemental_spirits::use_add_spirit_exp(
                world,
                client_id,
                object_id,
                item_object_id,
            )
        }
        ItemHandler::RelicSummonCoupon => crate::game_loop::character::relics::use_summon_coupon(
            world,
            client_id,
            object_id,
            item_object_id,
        ),
        ItemHandler::BlackCoupon => {
            crate::game_loop::events::black_coupon::use_coupon(world, client_id, item_id)
        }
        // `Maps`: the item's own map.
        ItemHandler::Maps => {
            helpers::send_to_client(world, client_id, server_packets::show_mini_map(item_id));
            true
        }
        ItemHandler::Bypass => show_item_html(world, client_id, object_id, item_object_id),
        ItemHandler::LimitedSayha => {
            use_limited_sayha(world, client_id, object_id, item_object_id, item_id)
        }
        // `Calculator` / `NicknameColor`: a window, nothing spent.
        ItemHandler::Calculator => {
            crate::game_loop::helpers::send_to_client(
                world,
                client_id,
                crate::network::server_packets::show_calculator(item_id),
            );
            true
        }
        ItemHandler::NicknameColor => super::nickname_emote::open(world, client_id, item_id),
        ItemHandler::ChallengePointsCoupon => crate::game_loop::items::enchant::use_points_coupon(
            world,
            client_id,
            object_id,
            item_object_id,
            item_id,
        ),
        // No handler: Java's "Unmanaged Item handler" leg never calls one.
        ItemHandler::None => false,
    }
}

/// `handlers/itemhandlers/SummonItems`' guard block, in Java's order.
///
/// The observer-mode and casting legs are folded into the two the port models:
/// `all_skills_disabled` already covers Java's `isAllSkillsDisabled()`, and an
/// in-flight cast is the `Casting` component.
fn summon_item_allowed(world: &mut World, client_id: u32, object_id: i32) -> bool {
    use crate::network::server_packets::sm_ids;
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::ItemPetSummon,
    ) {
        return false;
    }
    if crate::game_loop::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&object_id)
    {
        return false;
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, object_id) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_ACTIONS_AND_SKILLS_WHILE_THE_CHARACTER_IS_SITTING,
        );
        return false;
    }
    // `player.hasPet() || player.isMounted()` — one summon at a time, and a
    // rider is already using theirs.
    let mounted = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(crate::model::Player::is_mounted);
    if mounted || crate::game_loop::servitor::pet_of(world, object_id).is_some() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ALREADY_HAVE_A_PET);
        return false;
    }
    if world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_SUMMON_DURING_COMBAT);
        return false;
    }
    true
}

/// `handlers/itemhandlers/Book` — show `data/html/help/<itemId>.htm`.
///
/// The book is **not** consumed, and Java answers with `ActionFailed` after the
/// page so the client stops waiting on the use.
fn read_book(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return false;
    };
    let path = format!("{}data/html/help/{item_id}.htm", world.data.root);
    // Java's missing-file branch says so in the window rather than staying
    // silent, which is how a datapack gap gets noticed.
    let html = crate::data::htm_cache::read_htm_for(world, object_id, &path).unwrap_or_else(|| {
        format!("<html><body>My Text is missing:<br>data/html/help/{item_id}.htm</body></html>")
    });
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, item_id, &html),
    );
    helpers::send_action_failed(world, client_id);
    true
}

/// `handlers/items/Bypass`: `data/html/item/<id>.htm` with `%itemId%` set to
/// the item's object id, or a "My Text is missing" page.
fn show_item_html(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return false;
    };
    let path = format!("{}data/html/item/{item_id}.htm", world.data.root);
    let html = match crate::data::htm_cache::read_htm_for(world, object_id, &path) {
        Some(content) => content.replace("%itemId%", &item_object_id.to_string()),
        None => {
            format!("<html><body>My Text is missing:<br>data/html/item/{item_id}.htm</body></html>")
        }
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, item_id, &html),
    );
    true
}

/// `handlers/items/LimitedSayha`: 71899 is 30 days, 71900 one day and 71901
/// seven; the time only extends an earlier end, and the item is spent only then.
fn use_limited_sayha(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
    item_id: i32,
) -> bool {
    const DAY_MS: i64 = 86_400_000;
    let time = match item_id {
        71899 => DAY_MS * 30,
        71900 => DAY_MS,
        71901 => DAY_MS * 7,
        _ => 0,
    };
    if time > 0
        && crate::game_loop::character::vitality::set_limited_sayha_grace_end_time(
            world,
            object_id,
            commons::util::now_millis() + time,
        )
    {
        destroy_used_item(world, object_id, item_object_id);
        return true;
    }
    helpers::send_message(
        world,
        client_id,
        "Your Limited Sayha's Grace remaining time is greater than item's.",
    );
    false
}

/// `handlers/itemhandlers/RollingDice` — roll 1–6 and land the die in front of
/// the roller.
fn roll_dice(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::network::server_packets::sm_ids;
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return false;
    };
    // Java's `rollDice` returns 0 when the flood protector refuses, and the
    // caller turns that into the "try again later" message.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::RollDice,
    ) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_THROW_THE_DICE_AT_THIS_TIME_TRY_AGAIN_LATER,
        );
        return false;
    }
    // `Rnd.get(1, 6)`.
    let number = world.roll(6) + 1;

    // "Retail dice position land calculation": 40 units along the heading,
    // then geo-validated so the die cannot land through a wall.
    let Some(pos) = maybe_position(world, object_id) else {
        return false;
    };
    let radian = (pos.heading as f64) * (360.0 / 65536.0) * std::f64::consts::PI / 180.0;
    let course = std::f64::consts::PI;
    let x = pos.x + ((std::f64::consts::PI + radian + course).cos() * 40.0) as i32;
    let y = pos.y + ((std::f64::consts::PI + radian + course).sin() * 40.0) as i32;
    let (dx, dy, dz) = world
        .geo
        .get_valid_location(pos.x, pos.y, pos.z, x, y, pos.z);

    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::dice(object_id, item_id, number, dx, dy, dz),
    );

    // The result line: always to the roller; also to everyone nearby in a peace
    // zone, or to the party outside one (Java's own `TODO: Verify this!`).
    let name = helpers::player_name(world, object_id).unwrap_or_default();
    let sm = server_packets::system_message_with(
        sm_ids::C1_HAS_ROLLED_A_S2,
        &[SmParam::Text(name), SmParam::Int(number)],
    );
    helpers::send_to_client(world, client_id, sm.clone());
    let in_peace = crate::game_loop::space::zones::has_zone_flag(
        world,
        object_id,
        crate::data::zone_data::ZoneKind::Peace,
    );
    if in_peace {
        broadcast::broadcast_from(world, object_id, &sm);
    } else if let Some(party) =
        crate::game_loop::party::command_channel::party_id_of(world, object_id)
    {
        crate::game_loop::party::broadcast_to_party(world, party, &sm, Some(object_id));
    }
    true
}

/// `handlers/itemhandlers/PetFood`'s **player** branch: a mounted rider eating
/// the food their mount takes.
///
/// The pet-eats-from-its-own-bag branch is a different packet entirely
/// (`RequestPetUseItem` → `servitor::handle_pet_use_item`), which was ported
/// with G29; only this half was missing.
fn feed_mount(world: &mut World, _client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::network::server_packets::sm_ids;
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return false;
    };
    let mount_npc_id = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .filter(|p| p.is_mounted())
        .map(|p| p.mount_npc_id)
        .unwrap_or(0);
    let eats = mount_npc_id != 0
        && world
            .data
            .pet_data
            .get(mount_npc_id)
            .is_some_and(|t| t.food_item_id == item_id);
    if !eats {
        // Java's fall-through for every other case, mount or not.
        helpers::send_sm_to_player(
            world,
            object_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[SmParam::ItemName(item_id)],
        );
        // `onItemUse` ignores `useFood`'s answer: a player always gets true.
        return true;
    }
    // `player.destroyItem("Consume", objectId, 1, null, false)`.
    let changes = destroy_item_by_id(world, object_id, item_id, 1);
    if changes.is_empty() {
        return true;
    }
    inventory::send_inventory_update(world, object_id, changes);
    for (skill_id, skill_level) in item_skills(world, item_id) {
        if let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) {
            skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
        }
    }
    true
}

/// Port of `handlers/itemhandlers/ItemSkillsTemplate.useItem` (potions, buff
/// scrolls, escape scrolls, …). Each of the item's `<skills>` entries takes
/// one of Java's two branches:
///
/// * **instant** (`SkillCaster.triggerCast`) when the skill is
///   `withoutAction` or the item carries `immediate_effect`/
///   `ex_immediate_effect` — the effects land at once, no cast bar. This is
///   the potion/herb/capsule path.
/// * **cast** (`playable.useMagic(itemSkill, item, …)`) otherwise — a real
///   cast bar of the skill's own `hitTime`, interruptible by damage. This is
///   the scroll path: a Scroll of Escape (736 → 2013) casts for 20 s, a
///   Scroll: Might (3933 → 2057) for 4 s.
///
/// Consumption follows `checkConsume` (see [`check_consume`]) and, as in
/// Java, happens as soon as the branch *starts* — a scroll is spent even if
/// the cast is interrupted, since `useMagic` returning true is what sets
/// `successfulUse`.
///
/// `<cond>` gating is **not** a narrowing any more: `UseItem` runs
/// `ItemTemplate.checkCondition` (`items::conditions`) before it reaches this
/// dispatch, which is exactly where Java's `UseItem` runs it — so an etc item
/// whose conditions fail never gets here. Java's pet and Olympiad legs are not
/// narrowings either — both subsystems landed (G29, G25) — but this path has
/// never routed to them; wiring them is the open half, not their absence.
/// A timed item skill that loses the race against a running cast is queued as
/// `QueuedAction::UseItem` and replayed when the cast ends — the port's
/// equivalent of Java's `_queuedSkill` (an immediate-effect item, a potion,
/// never raced: its branch bypasses `Casting` entirely).
/// Port of `handlers/itemhandlers/Seed.useItem` — sow a manor seed on the
/// player's targeted monster: validate the target, flag the mob with the seed
/// (`Attackable.setSeeded(seed, player)`), then cast the item's Sow skill (which
/// runs [`skills::effects`]'s `Sow`). The item is consumed by
/// the skill cast, as with any `<skills>` item.
///
/// The sow-location gate (`seed.getCastleId() == target.getTaxCastle()`) is
/// honored, `THIS_SEED_MAY_NOT_BE_SOWN_HERE` included.
fn use_seed_item(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::model::npc::Npc;
    use crate::network::server_packets::sm_ids;

    if !world.cfg.general.allow_manor {
        return false;
    }
    let item_id = inventory::item_id_of(world, object_id, item_object_id);
    let Some(item_id) = item_id else {
        return false;
    };
    let send = |world: &World, sm: i16| {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm, &[]),
        );
    };

    // The seeded target is the player's current target.
    let Some(target_oid) = crate::game_loop::combat::target::current(world, object_id)
        .filter(|oid| crate::game_loop::combat::is_npc_oid(*oid))
    else {
        send(world, sm_ids::INVALID_TARGET);
        return false;
    };
    // Must be a live, `canBeSown` monster that isn't already seeded.
    let can_be_sown = npc::npc_template(world, target_oid).is_some_and(|t| t.can_be_sown);
    let dead = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&target_oid)
        .map(|v| v.dead)
        .unwrap_or(true);
    let already_seeded = world
        .objects
        .get_component::<Npc>(&target_oid)
        .map(|n| n.seeded)
        .unwrap_or(false);
    if !can_be_sown || dead {
        // Java: THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING / INVALID_TARGET.
        send(world, sm_ids::INVALID_TARGET);
        return false;
    }
    if already_seeded {
        helpers::send_action_failed(world, client_id);
        return false;
    }
    // The seed must be in the catalogue (Java `getSeed(itemId)`)…
    let Some(seed_castle) = world.data.manor.seed_by_id(item_id).map(|s| s.castle_id) else {
        return false;
    };
    // …and it may only be sown inside its own castle's territory (Java
    // `(taxCastle == null) || (seed.getCastleId() != taxCastle.getResidenceId())`).
    if crate::game_loop::siege::treasury::npc_tax_castle(world, target_oid) != Some(seed_castle) {
        send(world, sm_ids::THIS_SEED_MAY_NOT_BE_SOWN_HERE);
        return false;
    }

    // Flag the mob (Java `setSeeded(seed, player)` — sets seed + seeder, not the
    // seeded state; the Sow effect sets that on success).
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
        npc.seed_id = item_id;
        npc.seeder_object_id = object_id;
    }
    // Cast the item's Sow skill (consumes the seed, applies the `Sow` effect).
    use_item_skills(world, client_id, object_id, item_object_id);
    true
}

/// `ItemSkillsTemplate.onItemUse`; `true` when a skill was used
/// (`successfulUse`).
fn use_item_skills(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::game_loop::skills::cast::{
        check_skill_reuse, resolve_cast_target, set_skill_reuse, start_casting,
    };
    use crate::game_loop::skills::effects::apply_skill_effects;
    use crate::model::Player;
    use crate::model::components::combat::Casting;
    use crate::model::skill::target::TargetType;

    let (item_skills, immediate_effect, ex_immediate_effect, default_action, item_potion) = {
        let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
            return false;
        };
        let Some(item) = inventory.by_object_id(item_object_id) else {
            return false;
        };
        let Some(template) = world.data.item_data.get(item.item_id) else {
            return false;
        };
        (
            template.item_skills.clone(),
            template.immediate_effect,
            template.ex_immediate_effect,
            template.default_action,
            matches!(
                template.etc_item_type,
                crate::data::item_data::kinds::EtcItemType::Potion
                    | crate::data::item_data::kinds::EtcItemType::Elixir
            ),
        )
    };
    if item_skills.is_empty() {
        return false;
    }
    // Java's `SummonItems` handler attaches a `PetItemHolder` to the player
    // before casting, because the `SummonPet` effect never receives the item.
    // Park the collar's object id the same way; the effect *takes* it, so an
    // unused one cannot linger into an unrelated cast.
    {
        let is_collar = inventory::item_id_of(world, object_id, item_object_id)
            .is_some_and(|item_id| world.data.pet_data.is_pet_collar(item_id));
        if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
            p.pending_pet_collar = if is_collar {
                Some(item_object_id)
            } else {
                None
            };
        }
    }

    let mut used = false;
    // `hasConsumeSkill` — Java sets it for every listed skill, *before* any of
    // the per-skill `continue`s, so a skill that never fires still counts.
    let mut has_consume_skill = false;
    for (skill_id, skill_level) in item_skills {
        let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        if skill.item_consume_id > 0 {
            has_consume_skill = true;
        }
        // `!SUMMON_PET && !itemSkill.checkCondition(playable, getTarget(), true)`.
        if !skill
            .effects
            .iter()
            .any(|e| matches!(e, crate::model::skill::effects::SkillEffect::SummonPet))
        {
            let selected = crate::game_loop::combat::target::current(world, object_id).unwrap_or(0);
            if let Err(refusal) = skills::conditions::check_cast(world, object_id, &skill, selected)
            {
                skills::conditions::send_refusal_lines(
                    world, client_id, object_id, &skill, selected, &refusal,
                );
                continue;
            }
        }
        if !check_skill_reuse(world, client_id, object_id, &skill) {
            continue;
        }
        // `playable.isSkillDisabled(itemSkill)`.
        if skills::cast::is_skill_disabled(world, object_id, &skill) {
            continue;
        }
        let target_oid = match skill.target_type {
            TargetType::Self_ => object_id,
            _ => {
                let Some(player) = world.objects.get_component::<Player>(&object_id) else {
                    continue;
                };
                let Some(pos) = maybe_position(world, object_id) else {
                    continue;
                };
                let target_ref = crate::game_loop::combat::target::current(world, object_id);
                match resolve_cast_target(world, player, &pos, target_ref, &skill, true, false) {
                    Ok(oid) => oid,
                    Err(_) => continue,
                }
            }
        };
        if skill.without_action || immediate_effect || ex_immediate_effect {
            world.skill_item_potion = item_potion;
            world.skill_from_item = true;
            apply_skill_effects(world, object_id, target_oid, &skill);
            world.skill_item_potion = false;
            world.skill_from_item = false;
            set_skill_reuse(world, object_id, &skill);
        } else {
            if world.objects.has_component::<Casting>(&object_id) {
                // Java's `useMagic` queues the skill that loses this race
                // (`Player._queuedSkill`); the port queues the *item use* and
                // replays it when the running cast ends — same observable,
                // and the consume happens on the replay's own branch.
                world.objects.add_components(
                    &object_id,
                    crate::model::components::combat::QueuedAction::UseItem { item_object_id },
                );
                continue;
            }
            // `start_casting` registers the reuse itself.
            start_casting(world, client_id, object_id, &skill, target_oid);
            skills::cast::set_cast_from_item(world, object_id);
            if item_potion {
                skills::cast::set_cast_item_potion(world, object_id);
            }
            // Java `SkillCaster(caster, target, skill, item, …)`: a
            // `SKILL_REDUCE_ON_SKILL_SUCCESS` item rides the cast and is spent
            // by `finishSkill` only if it lands.
            if default_action
                == crate::data::item_data::kinds::ActionType::SkillReduceOnSkillSuccess
            {
                skills::cast::set_cast_trigger_item(world, object_id, item_object_id);
            }
        }
        used = true;
    }

    if used && check_consume(default_action, has_consume_skill, immediate_effect) {
        destroy_used_item(world, object_id, item_object_id);
    }
    used
}

/// `handlers/items/Elixir` — `ItemSkills` behind the stat-point elixir
/// gate. Under level 76, or with `5 + (int) ELIXIR_USAGE_LIMIT` elixirs
/// already drunk, `THE_ELIXIR_IS_UNAVAILABLE`; otherwise a successful use
/// counts one more `ELIXIRS_AVAILABLE`, reports the new total and rebroadcasts
/// the user info. (Java's "not for a guardian" refusal cannot arise: an
/// etc-item use always arrives from the player's own inventory.)
fn use_elixir(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::model::components::player::ELIXIRS_AVAILABLE;
    use crate::network::server_packets::{SmParam, sm_ids};
    let effect_bonus = crate::game_loop::helpers::stat_value(
        world,
        object_id,
        crate::model::stats::Stat::ElixirUsageLimit,
        0.0,
    ) as i32;
    let elixirs_available = world
        .objects
        .get_component::<crate::model::components::player::PlayerVariables>(&object_id)
        .map_or(0, |v| v.get_int(ELIXIRS_AVAILABLE, 0));
    let level = crate::game_loop::helpers::level_of(world, object_id).unwrap_or(0);
    if level < 76 || elixirs_available >= 5 + effect_bonus {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ELIXIR_IS_UNAVAILABLE);
        return false;
    }
    if use_item_skills(world, client_id, object_id, item_object_id) {
        if let Some(vars) = world
            .objects
            .get_component_mut::<crate::model::components::player::PlayerVariables>(&object_id)
        {
            vars.set_int(ELIXIRS_AVAILABLE, elixirs_available + 1);
        }
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::DUE_TO_THE_ELIXIR_S_EFFECT_YOUR_STATS_S1,
            &[SmParam::Int(elixirs_available + 1)],
        );
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
        return true;
    }
    false
}

/// `ItemSkillsTemplate.onItemUse(playable, item, false)` for a herb lifted off
/// the ground (`hasExImmediateEffect`) by a player or a pet: every skill that
/// passes its condition, reuse and disabled checks fires through
/// `triggerCast`. What would reach a pet's client goes to its owner. `true`
/// when a skill fired.
///
/// Kept from Java:
/// - a pet refuses an untradable herb with 544, and the caller destroys it
///   anyway;
/// - a herb whose handler consumes (`checkConsume`) asks the playable to
///   destroy an item that is no longer in any inventory, which fails with
///   `INCORRECT_ITEM_COUNT_2`.
///
/// `checkReuse(playable, null, item)` is not ported: no herb on this dist has
/// an item reuse delay.
pub(crate) fn use_picked_herb(world: &mut World, playable: i32, item_id: i32) -> bool {
    use crate::model::skill::target::TargetType;
    let is_pet = crate::game_loop::servitor::is_pet(world, playable);
    let owner = if is_pet {
        crate::game_loop::servitor::owner_of(world, playable).unwrap_or(0)
    } else {
        playable
    };
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return false;
    };
    let Some(t) = world.data.item_data.get(item_id) else {
        return false;
    };
    let (skills_list, tradable, default_action, immediate_effect, item_potion) = (
        t.item_skills.clone(),
        t.trade_flags.tradable,
        t.default_action,
        t.immediate_effect,
        matches!(
            t.etc_item_type,
            crate::data::item_data::kinds::EtcItemType::Potion
                | crate::data::item_data::kinds::EtcItemType::Elixir
                | crate::data::item_data::kinds::EtcItemType::Scroll
        ),
    );
    if is_pet && !tradable {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_TRANSFERRED_TO_A_GUARDIAN,
        );
        return false;
    }
    if skills_list.is_empty() {
        return false;
    }
    let mut has_consume_skill = false;
    let mut successful = false;
    for (skill_id, level) in skills_list {
        let Some(skill) = skills::skill_by_id(world, skill_id, level) else {
            continue;
        };
        if skill.item_consume_id > 0 {
            has_consume_skill = true;
        }
        let selected = crate::game_loop::combat::target::current(world, playable).unwrap_or(0);
        if let Err(refusal) = skills::conditions::check_cast(world, playable, &skill, selected) {
            skills::conditions::send_refusal_lines(
                world, client_id, playable, &skill, selected, &refusal,
            );
            continue;
        }
        if !skills::cast::check_skill_reuse(world, client_id, playable, &skill) {
            continue;
        }
        if skills::cast::is_skill_disabled(world, playable, &skill) {
            continue;
        }
        if !item_potion
            && world
                .objects
                .has_component::<crate::model::components::combat::Casting>(&playable)
        {
            continue;
        }
        if is_pet {
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::YOUR_PET_USES_S1,
                &[SmParam::SkillName {
                    id: skill.id,
                    level: skill.level,
                }],
            );
        }
        // `triggerCast(playable, OTHERS ? playable.getTarget() : null, …)`.
        let queue = if skill.target_type == TargetType::Others && selected != 0 {
            selected
        } else {
            playable
        };
        skills::cast::trigger_cast_at_own_target(world, playable, queue, skill);
        successful = true;
    }
    if successful && check_consume(default_action, has_consume_skill, immediate_effect) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
    }
    successful
}

/// Port of `ItemSkillsTemplate.checkConsume`: whether the *item handler* is
/// the one that destroys the item.
fn check_consume(
    default_action: crate::data::item_data::kinds::ActionType,
    has_consume_skill: bool,
    immediate_effect: bool,
) -> bool {
    use crate::data::item_data::kinds::ActionType;
    match default_action {
        // Java: `if (!hasConsumeSkill && hasImmediateEffect()) return true;`
        // then falls out of the switch to `return hasConsumeSkill`.
        ActionType::Capsule | ActionType::SkillReduce => has_consume_skill || immediate_effect,
        // Java returns false: these are destroyed by `SkillCaster.finishSkill`
        // when the cast actually *lands* — the cast carries the item
        // (`CastState.trigger_item_object_id`) and the finish phase spends
        // `itemConsumeCount` of it, so an interrupted cast costs nothing.
        ActionType::SkillReduceOnSkillSuccess => false,
        _ => has_consume_skill,
    }
}

/// Destroys one unit of a used etc item and notifies the client — the
/// consume tail of `ItemSkills`.
fn destroy_used_item(world: &mut World, object_id: i32, item_object_id: i32) {
    let Some(destroyed) = ({
        let Some(inventory) = world.objects.get_component_mut::<Inventory>(&object_id) else {
            return;
        };
        inventory.remove_by_object_id(item_object_id, 1)
    }) else {
        return;
    };
    // Memory-first: the count decrement / removal already applied to the
    // `Inventory` component; it persists on the next flush.
    inventory::send_inventory_update(world, object_id, vec![destroyed]);
}

/// `handlers/items/ExtractableItems.onItemUse`: the bag gate, the item
/// spent (a `DailyResetManager.RESET_ITEMS` box is not), the products
/// rolled, then the messages and the auto peel answer.
///
/// `extractableCountMin > 0` re-rolls the whole list until that many
/// distinct items came out; Java's `while` has no bound, the port stops after
/// 1000 passes so a box whose chances can never reach the minimum cannot hang
/// the game loop.
///
/// Java quirks kept: "do not extract the same item" only skips a repeat when
/// the list is at least `extractableCountMax` long, a nothing-found box still
/// returns true (and still answers the auto peel), the PC point product's
/// `ExPCCafePointInfo` carries the new total where the add should be, and a
/// granted item's `InventoryUpdate` goes out before its enchant, which gets a
/// second one.
///
/// Difference: Java keys the extracted items by `Item` identity in a
/// `HashMap`, so its messages and the auto peel rewards come in identity
/// hash order; the port keeps the order they were granted in.
fn extract_item(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    match inventory::item_id_of(world, object_id, item_object_id) {
        Some(item_id) => extract_by_id(world, client_id, object_id, item_object_id, item_id),
        None => false,
    }
}

/// [`extract_item`] on a known item id: the auto peel's box may be gone
/// already, and then the destroy is what fails.
fn extract_by_id(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
    item_id: i32,
) -> bool {
    let Some((capsules, count_min, count_max)) = world.data.item_data.get(item_id).map(|t| {
        (
            t.capsuled_items.clone(),
            t.extractable_count_min,
            t.extractable_count_max,
        )
    }) else {
        return false;
    };
    if capsules.is_empty() {
        return false;
    }

    if !crate::game_loop::stats::weight::is_inventory_under_80(world, object_id) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_SPACE_IN_INVENTORY_UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_IS_LESS_THAN_80_AND_SLOT_COUNT_IS_LESS_THAN_90_OF_CAPACITY,
        );
        return false;
    }

    if !crate::game_loop::upkeep::daily_tasks::RESET_ITEMS.contains(&item_id) {
        if inventory::item_id_of(world, object_id, item_object_id).is_none() {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
            return false;
        }
        if inventory::destroy_item_with_message(world, client_id, object_id, item_object_id, 1)
            .is_none()
        {
            return false;
        }
    }

    let mut special_reward = false;
    // (object id, item id, count): Java's `Map<Item, Long>`.
    let mut extracted: Vec<(i32, i32, i64)> = Vec::new();
    let mut enchanted: Vec<i32> = Vec::new();
    let passes = if count_min > 0 { 1000 } else { 1 };
    for _ in 0..passes {
        if count_min > 0 && extracted.len() as i32 >= count_min {
            break;
        }
        for product in &capsules {
            if count_max > 0 && extracted.len() as i32 == count_max {
                break;
            }
            if world.roll(100_000) > product.chance {
                continue;
            }
            let rate = world.cfg.rates.rate_extractable;
            let min = (product.min as f64 * rate) as i64;
            let max = (product.max as f64 * rate) as i64;
            let mut amount = if max == min {
                min
            } else {
                world.roll_i64(max - min + 1) + min
            };
            if amount == 0 {
                continue;
            }
            if count_min > 0 {
                let already = extracted.iter().any(|e| e.1 == product.item_id);
                if already && capsules.len() as i32 >= count_max {
                    continue;
                }
            }
            match product.item_id {
                // Prime points.
                -1 => {
                    let points =
                        crate::game_loop::commerce::prime_shop::prime_points(world, object_id);
                    crate::game_loop::commerce::prime_shop::set_prime_points(
                        world,
                        object_id,
                        points + amount as i32,
                    );
                    helpers::send_message(
                        world,
                        client_id,
                        &format!("You have obtained {} Euro!", amount / 100),
                    );
                    special_reward = true;
                    continue;
                }
                PC_CAFE_POINTS => {
                    let current = crate::game_loop::character::pc_cafe::points_of(world, object_id);
                    let upgrade = current + amount as i32;
                    crate::game_loop::character::pc_cafe::set_points(world, object_id, upgrade);
                    helpers::send_sm_to_client(
                        world,
                        client_id,
                        sm_ids::YOU_HAVE_RECEIVED_S1_POINT_S_AS_A_DAILY_REWARD_FOR_USING_BLESSING_OF_ABUNDANCE,
                        &[SmParam::Int(amount as i32)],
                    );
                    helpers::send_to_client(
                        world,
                        client_id,
                        server_packets::ex_pccafe_point_info(current, upgrade, 1),
                    );
                    special_reward = true;
                    continue;
                }
                HONOR_COINS => {
                    let coins =
                        crate::game_loop::clans::pledge_donation::honor_coins(world, object_id);
                    crate::game_loop::clans::pledge_donation::set_honor_coins(
                        world,
                        object_id,
                        coins + i64::from(amount as i32),
                    );
                    helpers::send_message(
                        world,
                        client_id,
                        &format!("You have obtained {amount} Honor Coin."),
                    );
                    special_reward = true;
                    continue;
                }
                _ => {}
            }
            let Some(stackable) = world
                .data
                .item_data
                .get(product.item_id)
                .map(|t| t.is_stackable)
            else {
                warn!(
                    "ExtractableItems: Could not find {item_id} product template with id {}!",
                    product.item_id
                );
                continue;
            };
            let per_add = if stackable || amount == 1 { amount } else { 1 };
            while amount > 0 {
                let Some(added) = inventory::add_inventory_item_tracked(
                    world,
                    object_id,
                    product.item_id,
                    per_add,
                ) else {
                    warn!(
                        "ExtractableItems: object-id pool exhausted, dropping {}",
                        product.item_id
                    );
                    break;
                };
                let changes = inventory::added_changes(world, object_id, &added);
                inventory::send_inventory_update(world, object_id, changes);
                for &(oid, _) in &added {
                    if product.max_enchant > 0 {
                        let level = product.min_enchant
                            + world.roll(product.max_enchant - product.min_enchant + 1);
                        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&object_id)
                        {
                            inv.set_item_enchant(oid, level);
                        }
                        enchanted.push(oid);
                    }
                    match extracted.iter_mut().find(|e| e.0 == oid) {
                        Some(e) => e.2 += per_add,
                        None => extracted.push((oid, product.item_id, per_add)),
                    }
                }
                amount -= per_add;
            }
        }
        if count_min <= 0 {
            break;
        }
    }

    if extracted.is_empty() && !special_reward {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::FAILED_TO_CHANGE_THE_ITEM);
    }

    if !enchanted.is_empty() {
        let changes: Vec<_> = world
            .objects
            .get_component::<Inventory>(&object_id)
            .map(|inv| {
                enchanted
                    .iter()
                    .filter_map(|oid| inv.by_object_id(*oid))
                    .map(|i| crate::model::inventory::ItemChange::Modified(*i))
                    .collect()
            })
            .unwrap_or_default();
        inventory::send_inventory_update(world, object_id, changes);
    }

    for &(oid, product_id, count) in &extracted {
        let enchant = world
            .objects
            .get_component::<Inventory>(&object_id)
            .and_then(|inv| inv.by_object_id(oid))
            .map_or(0, |i| i.enchant_level);
        let packet = if count > 1 {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
                &[SmParam::ItemName(product_id), SmParam::Long(count)],
            )
        } else if enchant > 0 {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_OBTAINED_S1_S2,
                &[SmParam::Int(enchant), SmParam::ItemName(product_id)],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_OBTAINED_S1,
                &[SmParam::ItemName(product_id)],
            )
        };
        helpers::send_to_client(world, client_id, packet);
    }

    let rewards: Vec<(i32, i64)> = extracted.iter().map(|e| (e.1, e.2)).collect();
    super::auto_peel::after_extract(world, client_id, object_id, &rewards);
    true
}

/// `SpecialItemType.PC_CAFE_POINTS`.
const PC_CAFE_POINTS: i32 = -100;
/// `SpecialItemType.HONOR_COINS`.
const HONOR_COINS: i32 = -700;
