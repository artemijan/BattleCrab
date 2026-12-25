//! EtcItem "use" handlers: the ItemHandler dispatch, seeds, item skills,
//! consume checks and extractables.

use super::charge_fish_shot;
use super::charge_shot;
use super::destroy_item_by_id;
use crate::data::item_data::kinds::{ActionType, ItemHandler};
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

/// The `EtcItem` branch of `UseItem.runImpl` (Java:
/// `ItemHandler.getInstance().getHandler(etcItem)`). Dispatches on
/// `ItemTemplate.handler`; only `ExtractableItems` (pack/box items) is
/// implemented so far. Anything else is consumed as a no-op, matching Java's
/// "Unmanaged Item handler" branch (logged, no visible effect to the player).
pub(crate) fn use_etc_item(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
) -> bool {
    let handler = {
        let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
            return false;
        };
        let Some(item) = inventory.by_object_id(item_object_id) else {
            return false;
        };
        world
            .data
            .item_data
            .get(item.item_id)
            .map(|t| t.handler)
            .unwrap_or_default()
    };
    // Java `IItemHandler.onItemUse`'s answer, which decides the item's reuse
    // stamp. The handlers whose items carry a `reuse_delay` (ItemSkills,
    // ExtractableItems, RollingDice, SummonItems) answer as Java does; the
    // rest answer `true` once they have run.
    match handler {
        ItemHandler::ExtractableItems => extract_item(world, client_id, object_id, item_object_id),
        // `ItemSkills` (and `Elixir`, its subclass): no item use in an
        // Olympiad match.
        ItemHandler::ItemSkills | ItemHandler::Elixir => {
            if crate::game_loop::olympiad::in_match(world, object_id) {
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::YOU_CANNOT_USE_THAT_ITEM_IN_A_OLYMPIAD_MATCH,
                );
                return false;
            }
            use_item_skills(world, client_id, object_id, item_object_id)
        }
        ItemHandler::ItemSkillsTemplate => {
            use_item_skills(world, client_id, object_id, item_object_id)
        }
        ItemHandler::Seed => {
            use_seed_item(world, client_id, object_id, item_object_id);
            true
        }
        ItemHandler::SoulShots | ItemHandler::SpiritShot | ItemHandler::BlessedSpiritShot => {
            let item_id = inventory::item_id_of(world, object_id, item_object_id);
            if let Some(item_id) = item_id {
                charge_shot(world, object_id, item_id, handler, false);
            }
            true
        }
        // `BeastSoulShot` / `BeastSpiritShot.onItemUse`: clicked by hand, a
        // Beast shot charges the pet and every living servitor.
        ItemHandler::BeastSoulShot | ItemHandler::BeastSpiritShot => {
            match inventory::item_id_of(world, object_id, item_object_id) {
                Some(item_id) => super::shots::use_beast_shot(world, object_id, item_id, handler),
                None => false,
            }
        }
        ItemHandler::EnchantScrolls => {
            crate::game_loop::items::enchant::open(world, client_id, object_id, item_object_id);
            true
        }
        ItemHandler::Appearance => {
            crate::game_loop::items::appearance::open(world, client_id, object_id, item_object_id);
            true
        }
        ItemHandler::EnchantAttribute => {
            crate::game_loop::items::attributes::open_stone(
                world,
                client_id,
                object_id,
                item_object_id,
            );
            true
        }
        ItemHandler::ChangeAttributeCrystal => {
            crate::game_loop::items::attributes::open_change_crystal(
                world,
                client_id,
                object_id,
                item_object_id,
            );
            true
        }
        // Java `NicknameColor`: open the color dialog for this item.
        ItemHandler::NicknameColor => {
            if let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) {
                crate::game_loop::helpers::send_to_client(
                    world,
                    client_id,
                    crate::network::server_packets::ex_change_nickname_ncolor(item_id),
                );
            }
            true
        }
        ItemHandler::Recipes => {
            crate::game_loop::commerce::crafting::learn_recipe(
                world,
                client_id,
                object_id,
                item_object_id,
            );
            true
        }
        // A fishing shot used by hand charges immediately (the fishing engine
        // otherwise charges it on cast via `rechargeShots(fish=true)`).
        ItemHandler::FishShots => {
            let item_id = inventory::item_id_of(world, object_id, item_object_id);
            if let Some(item_id) = item_id {
                charge_fish_shot(world, object_id, item_id);
            }
            true
        }
        // `SummonItems extends ItemSkillsTemplate` — the guards, then the same
        // cast. `use_item_skills` is what parks the collar as Java's
        // `PetItemHolder`, so the delegation is not a shortcut: it is where the
        // summon effect gets the item it needs.
        ItemHandler::SummonItems => {
            summon_item_allowed(world, client_id, object_id)
                && use_item_skills(world, client_id, object_id, item_object_id)
        }
        ItemHandler::Book => {
            read_book(world, client_id, object_id, item_object_id);
            true
        }
        ItemHandler::Bypass => {
            show_item_html(world, client_id, object_id, item_object_id);
            true
        }
        ItemHandler::RollingDice => roll_dice(world, client_id, object_id, item_object_id),
        ItemHandler::PetFood => {
            feed_mount(world, client_id, object_id, item_object_id);
            true
        }
        ItemHandler::MercTicket => {
            if let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) {
                crate::game_loop::siege::use_mercenary_ticket(
                    world,
                    client_id,
                    object_id,
                    item_object_id,
                    item_id,
                );
            }
            true
        }
        ItemHandler::CharmOfCourage => {
            use_charm_of_courage(world, client_id, object_id, item_object_id)
        }
        ItemHandler::FatedSupportBox => {
            super::support_boxes::use_fated_box(world, client_id, object_id, item_object_id)
        }
        ItemHandler::PaulinasSupportBox => {
            super::support_boxes::use_paulinas_box(world, client_id, object_id, item_object_id)
        }
        ItemHandler::Harvester => use_harvester(world, client_id, object_id, item_object_id),
        // `Maps`, `Calculator` and `SpecialXMas`: open a client window keyed
        // by the item's id.
        ItemHandler::Maps | ItemHandler::Calculator | ItemHandler::SpecialXMas => {
            let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
                return false;
            };
            let packet = match handler {
                ItemHandler::Maps => server_packets::show_mini_map(item_id),
                ItemHandler::Calculator => server_packets::show_calculator(item_id),
                _ => server_packets::show_xmas_seal(item_id),
            };
            helpers::send_to_client(world, client_id, packet);
            true
        }
        // No handler: Java's `handler == null` branch, nothing used. F216: an
        // item that starts a quest and has no page for its link (17747, 34033
        // and 35702) starts it at once.
        ItemHandler::None => {
            if let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id)
                && world
                    .data
                    .item_data
                    .get(item_id)
                    .is_some_and(|t| t.default_action == ActionType::StartQuest)
            {
                crate::game_loop::quests::dispatch::notify_item_talk(
                    world, client_id, object_id, item_id,
                );
            }
            false
        }
    }
}

/// `CharmOfCourage.onItemUse`: the charm's grade must reach the user's level
/// band; then it is spent and the charm flag set until the next death.
fn use_charm_of_courage(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
) -> bool {
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return false;
    };
    let item_level = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.crystal_type.level());
    let level = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map_or(0, |p| p.level);
    let band = match level {
        ..20 => 0,
        20..40 => 1,
        40..52 => 2,
        52..61 => 3,
        61..76 => 4,
        _ => 5,
    };
    if item_level < band {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
                &[SmParam::ItemName(item_id)],
            ),
        );
        return false;
    }
    destroy_used_item(world, object_id, item_object_id);
    world
        .objects
        .add_components(&object_id, crate::model::components::player::CharmOfCourage);
    helpers::send_etc_status_update(world, client_id, object_id);
    true
}

/// `Harvester.onItemUse`: manor on, and the target a dead monster; then the
/// item's skill (Harvesting, 2098) is cast like any item skill.
fn use_harvester(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    if !world.cfg.general.allow_manor {
        return false;
    }
    let dead_monster =
        crate::game_loop::combat::target::current(world, object_id).is_some_and(|target| {
            npc::npc_template(world, target).is_some_and(|t| t.is_monster())
                && world
                    .objects
                    .get_component::<crate::model::components::stats::Vitals>(&target)
                    .is_some_and(|v| v.dead)
        });
    if !dead_monster {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        helpers::send_action_failed(world, client_id);
        return false;
    }
    use_item_skills(world, client_id, object_id, item_object_id)
}

/// `handlers/itemhandlers/SummonItems`' guard block, in Java's order.
///
/// `isAllSkillsDisabled()` is `all_skills_disabled`, and an in-flight cast is
/// the `Casting` component.
fn summon_item_allowed(world: &mut World, client_id: u32, object_id: i32) -> bool {
    use crate::network::server_packets::sm_ids;
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::ItemPetSummon,
    ) {
        return false;
    }
    // `player.getBlockCheckerArena() != -1`.
    if crate::game_loop::events::block_checker::arena_of(world, object_id).is_some() {
        return false;
    }
    // `player.inObserverMode()` — either kind of spectator.
    if crate::game_loop::space::observation::is_observing(world, object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id)
    {
        return false;
    }
    if crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&object_id)
    {
        return false;
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, object_id) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_MOVE_WHILE_SITTING);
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
fn read_book(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) {
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return;
    };
    let path = format!("{}data/html/help/{item_id}.htm", world.data.root);
    // Java's missing-file branch says so in the window rather than staying
    // silent, which is how a datapack gap gets noticed. Only that branch
    // builds `NpcHtmlMessage(0, itemId)`; the page itself goes out as a plain
    // `new NpcHtmlMessage()`, item id 0.
    let packet = match crate::game_loop::helpers::read_htm_for(world, object_id, &path) {
        Some(html) => server_packets::npc_html_message(0, &html),
        None => server_packets::npc_html_message_item(
            0,
            item_id,
            &format!(
                "<html><body>My Text is missing:<br>data/html/help/{item_id}.htm</body></html>"
            ),
        ),
    };
    helpers::send_to_client(world, client_id, packet);
    helpers::send_action_failed(world, client_id);
}

/// `handlers/items/Bypass`: the item's own page, `%itemId%` standing for its
/// object id.
fn show_item_html(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) {
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return;
    };
    let file = format!("data/html/item/{item_id}.htm");
    let path = format!("{}{file}", world.data.root);
    let html = match crate::game_loop::helpers::read_htm_for(world, object_id, &path) {
        Some(html) => html.replace("%itemId%", &item_object_id.to_string()),
        None => format!("<html><body>My Text is missing:<br>{file}</body></html>"),
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, item_id, &html),
    );
}

/// `handlers/itemhandlers/RollingDice` — roll 1–6 and land the die in front of
/// the roller.
fn roll_dice(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::network::server_packets::sm_ids;
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return false;
    };
    if crate::game_loop::olympiad::in_match(world, object_id) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_THAT_ITEM_IN_A_OLYMPIAD_MATCH,
        );
        return false;
    }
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
        .geo_of(object_id)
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
fn feed_mount(world: &mut World, _client_id: u32, object_id: i32, item_object_id: i32) {
    use crate::network::server_packets::sm_ids;
    let Some(item_id) = inventory::item_id_of(world, object_id, item_object_id) else {
        return;
    };
    // `skills.forEach(holder -> useFood(...))`: each of the food's skills is
    // its own bite, with its own item spent, animation and effects.
    for (skill_id, skill_level) in item_skills(world, item_id) {
        let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
            continue;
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
                .is_some_and(|t| t.food.contains(&item_id));
        // `player.destroyItem(NONE, objectId, 1, null, false)`.
        let changes = if eats {
            destroy_item_by_id(world, object_id, item_id, 1)
        } else {
            Vec::new()
        };
        if changes.is_empty() {
            // Java's fall-through for every other case, mount or not.
            helpers::send_sm_to_player(
                world,
                object_id,
                sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
                &[SmParam::ItemName(item_id)],
            );
            continue;
        }
        inventory::send_inventory_update(world, object_id, changes);
        // `player.broadcastSkillPacket(new MagicSkillUse(player, player,
        // skillId, skillLevel, 0, 0), player)`.
        if let Some(pos) = maybe_position(world, object_id) {
            let at = (object_id, pos.x, pos.y, pos.z);
            broadcast::broadcast_including_self(
                world,
                object_id,
                &server_packets::magic_skill_use_raw(
                    at,
                    at,
                    skill_id,
                    skill_level,
                    0,
                    0,
                    crate::game_loop::skills::cast::skill_world_position(world, object_id),
                ),
            );
        }
        skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
    }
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
/// A timed item skill that meets a running cast or swing is dropped, as in
/// Java, which never queues a skill that came from an item (an
/// immediate-effect item, a potion, never raced: its branch bypasses
/// `Casting` entirely).
/// Port of `handlers/itemhandlers/Seed.useItem` — sow a manor seed on the
/// player's targeted monster: validate the target, flag the mob with the seed
/// (`Attackable.setSeeded(seed, player)`), then cast the item's Sow skill (which
/// runs [`skills::effects`]'s `Sow`). The `Sow` effect spends the seed, as in
/// Java.
///
/// The sow-location gate (`seed.getCastleId() == target.getTaxCastle()`) is
/// honored, `THIS_SEED_MAY_NOT_BE_SOWN_HERE` included.
fn use_seed_item(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) {
    use crate::model::npc::Npc;
    use crate::network::server_packets::sm_ids;

    if !world.cfg.general.allow_manor {
        return;
    }
    let item_id = inventory::item_id_of(world, object_id, item_object_id);
    let Some(item_id) = item_id else {
        return;
    };
    let send = |world: &World, sm: i16| {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm, &[]),
        );
    };

    // The seeded target is the player's current target, an NPC.
    let Some(target_oid) = crate::game_loop::combat::target::current(world, object_id)
        .filter(|oid| crate::game_loop::combat::is_npc_oid(*oid))
    else {
        send(world, sm_ids::INVALID_TARGET);
        return;
    };
    // `!tgt.isMonster() || isRaid() || (tgt instanceof Chest)`. Whether the
    // monster can be sown at all is the Sow effect's question, not this one.
    let sowable_kind = npc::npc_template(world, target_oid)
        .is_some_and(|t| t.is_monster() && !t.is_raid() && t.type_name != "Chest");
    if !sowable_kind {
        send(world, sm_ids::THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING);
        return;
    }
    let dead = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&target_oid)
        .map(|v| v.dead)
        .unwrap_or(true);
    if dead {
        send(world, sm_ids::INVALID_TARGET);
        return;
    }
    let already_seeded = world
        .objects
        .get_component::<Npc>(&target_oid)
        .map(|n| n.seeded)
        .unwrap_or(false);
    if already_seeded {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // The seed must be in the catalogue (Java `getSeed(itemId)`)…
    let Some(seed_castle) = world.data.manor.seed_by_id(item_id).map(|s| s.castle_id) else {
        return;
    };
    // …and it may only be sown inside its own castle's territory (Java
    // `(taxCastle == null) || (seed.getCastleId() != taxCastle.getResidenceId())`).
    if crate::game_loop::siege::treasury::npc_tax_castle(world, target_oid) != Some(seed_castle) {
        send(world, sm_ids::THIS_SEED_MAY_NOT_BE_SOWN_HERE);
        return;
    }

    // Flag the mob (Java `setSeeded(seed, player)` — sets seed + seeder, not the
    // seeded state; the Sow effect sets that on success).
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
        npc.seed_id = item_id;
        npc.seeder_object_id = object_id;
    }
    // Cast the item's Sow skill (its `Sow` effect spends the seed).
    use_item_skills(world, client_id, object_id, item_object_id);
}

/// Use one carried etc item through its handler, on the player's own behalf:
/// what Java's auto-use and auto-potion tasks do
/// (`ItemHandler.getHandler(etcItem).onItemUse(player, item, false)`).
/// `true` when the handler did.
pub(crate) fn use_item_by_object_id(
    world: &mut World,
    player_oid: i32,
    item_object_id: i32,
) -> bool {
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return false;
    };
    use_etc_item(world, client_id, player_oid, item_object_id)
}

/// `ItemSkillsTemplate.onItemUse`: `true` when a skill was used.
fn use_item_skills(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    use crate::game_loop::skills::cast::{resolve_cast_target, set_skill_reuse, start_casting};
    use crate::game_loop::skills::effects::apply_skill_effects;
    use crate::model::Player;
    use crate::model::components::combat::Casting;
    use crate::model::skill::target::TargetType;

    let (item_id, item_skills, immediate_effect, ex_immediate_effect, default_action, item_potion) = {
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
            item.item_id,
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
    // `checkReuse(playable, null, item)`: the item's own stamp, before any
    // skill is looked at.
    let item_left =
        crate::game_loop::items::item_reuse::remaining_ms(world, object_id, item_object_id);
    if item_left > 0 {
        crate::game_loop::items::item_reuse::send_remaining_message(
            world,
            client_id,
            SmParam::ItemName(item_id),
            item_left,
        );
        return false;
    }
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
        // `hasEffectType(EXTRACT_ITEM)` with a bag past 80 %: the whole use
        // stops.
        if skill.has_extract_item_effect()
            && !crate::game_loop::stats::weight::is_inventory_under_80(world, object_id)
        {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_VE_EXCEEDED_THE_LIMIT_AND_CANNOT_RETRIEVE_THE_ITEM_PLEASE_CHECK_YOUR_LIMIT_IN_THE_INVENTORY,
            );
            return false;
        }
        if skill.item_consume_id > 0 {
            has_consume_skill = true;
        }
        // `!hasEffectType(SUMMON_PET) && !checkCondition(playable,
        // playable.getTarget())`: the skill's own conditions, against the
        // current target, before anything else about the cast.
        let summons_pet = skill
            .effects
            .iter()
            .any(|e| matches!(e, crate::model::skill::effects::SkillEffect::SummonPet));
        if !summons_pet {
            let target = crate::game_loop::combat::target::current(world, object_id).unwrap_or(0);
            if let Err(refusal) =
                crate::game_loop::skills::conditions::check_cast(world, object_id, &skill, target)
            {
                crate::game_loop::skills::conditions::send_refusal_lines(
                    world, client_id, object_id, &skill, target, &refusal,
                );
                continue;
            }
        }
        // `checkReuse(playable, itemSkill, item)`: the skill's own stamp, told
        // as the time left under the item's name for a static skill and the
        // skill's otherwise, with no `ActionFailed` and no short-reuse
        // variant; then `isSkillDisabled` (a bare lock, a stun) skips the
        // skill in silence.
        let skill_left_ms = world
            .objects
            .get_component::<crate::model::components::skills::Reuses>(&object_id)
            .and_then(|r| r.0.get(&skill.reuse_key()))
            .filter(|r| r.until_tick > world.tick)
            .map_or(0, |r| (r.until_tick - world.tick) as i64 * 100);
        if skill_left_ms > 0 {
            let name = if skill.is_static() {
                SmParam::ItemName(item_id)
            } else {
                skill.name_param()
            };
            crate::game_loop::items::item_reuse::send_remaining_message(
                world,
                client_id,
                name,
                skill_left_ms,
            );
            continue;
        }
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
        // `SkillCaster.run`'s `instantCast` also covers `isAbnormalInstant()`
        // (the herbs): such a skill reaching `useMagic` is trigger-cast at once.
        if skill.without_action || skill.abnormal_instant || immediate_effect || ex_immediate_effect
        {
            world.skill_item_potion = item_potion;
            apply_skill_effects(world, object_id, target_oid, &skill);
            world.skill_item_potion = false;
            // `triggerCast` → `activateSkill`'s tail: a shot is spent only by
            // `useSpiritShot()` / `useSoulShot()`, which a potion or a buff
            // scroll never answers.
            crate::game_loop::skills::effects::uncharge_cast_shot(world, object_id, &skill);
            set_skill_reuse(world, object_id, &skill);
            // Java's `triggerCast` tells no NPC of the skill, so one that
            // waits for an item used on it (the cannons of the Emerald
            // Square) never learnt of it. F248: the one aimed at does.
            if let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, target_oid) {
                crate::game_loop::quests::notify_skill_see(
                    world,
                    object_id,
                    target_oid,
                    npc_id,
                    skill_id,
                    skill_level,
                    &[target_oid],
                    false,
                );
            }
        } else {
            // A timed item skill that meets a running cast or swing is
            // dropped, not held back: `ItemSkillsTemplate` skips it outright
            // mid-cast unless the item is a potion, elixir or scroll, and
            // `Player.useMagic` never queues a skill that came from an item
            // ("Do not queue skill if called by an item") — it answers
            // `ActionFailed` and that is all.
            let casting = world.objects.has_component::<Casting>(&object_id);
            let mid_swing = world
                .objects
                .get_component::<crate::model::components::combat::AttackState>(&object_id)
                .is_some_and(|st| st.attack_end_tick > world.tick);
            if casting || mid_swing {
                let scroll = world
                    .objects
                    .get_component::<Inventory>(&object_id)
                    .and_then(|inv| inv.by_object_id(item_object_id))
                    .and_then(|it| world.data.item_data.get(it.item_id))
                    .is_some_and(|t| {
                        t.etc_item_type == crate::data::item_data::kinds::EtcItemType::Scroll
                    });
                if item_potion || scroll || !casting {
                    helpers::send_action_failed(world, client_id);
                }
                continue;
            }
            // `useMagic` → `SkillCaster.checkUseConditions`: the air ship and
            // the event leg (an escape scroll in TvT). The message, then
            // `doCast`'s `ActionFailed`.
            if skills::cast::refused_on_air_ship(world, client_id, object_id, &skill)
                || skills::cast::refused_on_event(world, client_id, object_id, &skill)
            {
                helpers::send_action_failed(world, client_id);
                continue;
            }
            // `start_casting` registers the reuse itself.
            start_casting(world, client_id, object_id, &skill, target_oid);
            if item_potion {
                skills::cast::set_cast_item_potion(world, object_id);
            }
            // Java `SkillCaster(caster, target, skill, item, …)`: a
            // `SKILL_REDUCE_ON_SKILL_SUCCESS` item rides the cast and is spent
            // by `finishSkill` only if it lands.
            if default_action == ActionType::SkillReduceOnSkillSuccess {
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

/// Port of `ItemSkillsTemplate.checkConsume`: whether the *item handler* is
/// the one that destroys the item.
pub(crate) fn check_consume(
    default_action: ActionType,
    has_consume_skill: bool,
    immediate_effect: bool,
) -> bool {
    match default_action {
        // Java: `if (!hasConsumeSkill && hasImmediateEffect()) return true;`
        // then falls out of the switch to `return hasConsumeSkill`.
        ActionType::Capsule | ActionType::SkillReduce => has_consume_skill || immediate_effect,
        // Java returns false: these are destroyed by `SkillCaster.finishSkill`
        // when the cast actually *lands* — the cast carries the item
        // (`CastState.trigger_item_object_id`) and the finish phase spends
        // `itemConsumeCount` of it, so an interrupted cast costs nothing.
        ActionType::SkillReduceOnSkillSuccess => false,
        // Summon shots are never consumed by the item-use tail: the Beast
        // shot handler spends the stack itself, in the count the summons'
        // per-hit costs demand.
        ActionType::SummonSoulshot | ActionType::SummonSpiritshot => false,
        ActionType::None | ActionType::Other | ActionType::StartQuest => has_consume_skill,
    }
}

/// Destroys one unit of a used etc item and notifies the client — the
/// consume tail shared by `ExtractableItems` and `ItemSkills`.
pub(super) fn destroy_used_item(world: &mut World, object_id: i32, item_object_id: i32) {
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

/// Port of `handlers/itemhandlers/ExtractableItems.useItem`: destroys the
/// used item, then rolls its `<capsuled_items>` list and grants what hits.
/// `extractableCountMin == 0` (every currently-loaded pack/box item) takes a
/// single pass over the list; `> 0` re-rolls the whole list until at least
/// that many entries have been granted, mirroring Java's `while` loop (used
/// by "pick one of N" reward boxes) — capped at a generous iteration count
/// so a misconfigured item (chances that can never sum to the minimum)
/// can't hang the single-threaded game loop the way it could a Java
/// per-client thread. `RateExtractable` scales each product's min and max,
/// and the "You have obtained" lines go out per item instance once
/// everything is in the bag.
fn extract_item(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) -> bool {
    let (capsules, count_min, count_max) = {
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
            template.capsuled_items.clone(),
            template.extractable_count_min.max(0),
            template.extractable_count_max,
        )
    };
    if capsules.is_empty() {
        return false;
    }

    // Port of `Player.isInventoryUnder80(false)`, the gate
    // `ExtractableItems.useItem` checks before touching the item: refuse
    // (leaving the box and inventory untouched) if the bag is already too
    // full for the reward roll to have anywhere to go.
    // The canonical `Player.isInventoryUnder80` — the hand-rolled copy this
    // replaces read the plain race cap, dropping the GM cap and the
    // `EnlargeSlot` passive bonus `weight::inventory_limit` folds in.
    if !crate::game_loop::stats::weight::is_inventory_under_80(world, object_id) {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm_ids::YOU_VE_EXCEEDED_THE_LIMIT_AND_CANNOT_RETRIEVE_THE_ITEM_PLEASE_CHECK_YOUR_LIMIT_IN_THE_INVENTORY, &[]),
        );
        return false;
    }

    // `DailyResetManager.RESET_ITEMS` (the Balthus Knights supply box) is
    // kept: its reuse is what limits it, and the daily reset clears that.
    // Everything else goes through `destroyItem(FEE, objectId, 1, player,
    // true)`, whose `sendMessage` is the "$s1 disappeared." line.
    let item_id = inventory::item_id_of(world, object_id, item_object_id).unwrap_or(0);
    if !crate::game_loop::upkeep::daily_tasks::RESET_ITEMS.contains(&item_id) {
        destroy_used_item(world, object_id, item_object_id);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_DISAPPEARED,
            &[SmParam::ItemName(item_id)],
        );
    }

    // Java's `extractedItems` map: one entry per item instance the box put
    // into the bag, with the count it received. Its size, not the number of
    // products that hit, is what `extractableCountMin`/`Max` compare against:
    // a stackable product rolled twice is one entry, a non-stackable product
    // of three is three.
    let rate = world.cfg.rates.rate_extractable;
    let mut extracted: Vec<(i32, i32, i64)> = Vec::new();
    // `extractableCountMin > 0` re-rolls the whole list until the map holds
    // that many entries. Java's `while` can spin for ever on a list that
    // cannot reach the minimum; the single game thread stops after 1000
    // passes instead.
    let mut passes = 0;
    loop {
        for product in &capsules {
            if count_max > 0 && extracted.len() as i32 == count_max {
                break;
            }
            if world.roll(100_000) > product.chance {
                continue;
            }
            // `(long) (expi.getMin() * RATE_EXTRACTABLE)`, and the same for
            // the max.
            let min = (product.min as f64 * rate) as i64;
            let max = (product.max as f64 * rate) as i64;
            let amount = if max == min {
                min
            } else {
                min + world.roll((max - min + 1) as i32) as i64
            };
            if amount == 0 {
                continue;
            }
            // "Do not extract the same item", only on the re-rolling branch.
            if count_min > 0
                && extracted.iter().any(|e| e.1 == product.item_id)
                && capsules.len() as i32 >= count_max
            {
                continue;
            }
            if world.data.item_data.get(product.item_id).is_none() {
                warn!(
                    "ExtractableItems: no product template with id {}",
                    product.item_id
                );
                continue;
            }
            let Some(added) =
                inventory::add_inventory_item_tracked(world, object_id, product.item_id, amount)
            else {
                warn!(
                    "ExtractableItems: object-id pool exhausted, dropping {}x{amount}",
                    product.item_id
                );
                continue;
            };
            // `if (expi.getMaxEnchant() > 0) newItem.setEnchantLevel(Rnd.get(
            // minEnchant, maxEnchant))`, once per instance created: a
            // stackable (or a single item) is one instance, a non-stackable
            // count one each.
            if product.max_enchant > 0 {
                for &(oid, _) in &added {
                    let level = product.min_enchant
                        + world.roll(product.max_enchant - product.min_enchant + 1);
                    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&object_id) {
                        inv.set_item_enchant(oid, level);
                    }
                }
            }
            let per_instance = if added.len() == 1 { amount } else { 1 };
            for &(oid, _) in &added {
                match extracted.iter_mut().find(|e| e.0 == oid) {
                    Some(entry) => entry.2 += per_instance,
                    None => extracted.push((oid, product.item_id, per_instance)),
                }
            }
            let changes = inventory::added_changes(world, object_id, &added);
            inventory::send_inventory_update(world, object_id, changes);
        }
        passes += 1;
        if count_min <= 0 || extracted.len() as i32 >= count_min || passes >= 1000 {
            break;
        }
    }

    if extracted.is_empty() {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm_ids::THERE_WAS_NOTHING_FOUND_INSIDE, &[]),
        );
    }
    // `sendMessage`, per instance and after everything is in the bag: the
    // count when more than one, else the enchant level when there is one.
    for (oid, product_id, count) in extracted {
        let enchant = world
            .objects
            .get_component::<Inventory>(&object_id)
            .and_then(|inv| inv.by_object_id(oid))
            .map_or(0, |it| it.enchant_level);
        let sm = if count > 1 {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_OBTAINED_S2_S1,
                &[SmParam::ItemName(product_id), SmParam::Long(count)],
            )
        } else if enchant > 0 {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
                &[SmParam::Int(enchant), SmParam::ItemName(product_id)],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_OBTAINED_S1,
                &[SmParam::ItemName(product_id)],
            )
        };
        helpers::send_to_client(world, client_id, sm);
    }
    true
}
