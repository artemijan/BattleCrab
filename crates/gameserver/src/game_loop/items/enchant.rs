use commons::network::PacketReader;

use crate::game_loop::character::inventory;
use crate::game_loop::world::World;
use data::item_data::kinds::EtcItemType;
use data::model::components::commerce::EnchantRequest;
use data::model::inventory::Inventory;
use network::server_packets::{self as sp, enchant_result};

use crate::game_loop::helpers::{
    player_and_fields, player_and_ints, player_of, send_to_client as send,
};
use crate::game_loop::items::{finish_equip_change, unequip_if_worn};
use crate::game_loop::moderation::punishment;
use crate::game_loop::quests::{self, ItemEvent};
fn item_facts(world: &World, player: i32, object_id: i32) -> Option<(i32, i32)> {
    inventory::item_copy(world, player, object_id).map(|it| (it.item_id, it.enchant_level))
}

pub(crate) fn open(world: &mut World, client_id: u32, player: i32, scroll_object_id: i32) {
    if world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_some_and(data::model::Player::is_mounted)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::INAPPROPRIATE_ENCHANT_CONDITIONS,
        );
        return;
    }
    if is_busy(world, client_id, player) {
        return;
    }
    let Some((scroll_item_id, _)) = item_facts(world, player, scroll_object_id) else {
        return;
    };
    world.objects.add_components(
        &player,
        EnchantRequest {
            scroll_oid: scroll_object_id,
            item_oid: 0,
            support_oid: 0,
            processing: false,
            // Only the four window packets stamp this; opening the window does
            // not.
            stamped_tick: None,
        },
    );
    send(world, client_id, sp::choose_inventory_item(scroll_item_id));
    crate::game_loop::helpers::send_sm_bare_to_client(
        world,
        client_id,
        sp::sm_ids::SELECT_ITEM_TO_ENCHANT,
    );
}

pub(crate) fn handle_add_scroll(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [scroll_oid, item_oid])) = player_and_ints(world, client_id, body) else {
        return;
    };

    let processing = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .map(|q| q.processing);
    match processing {
        Some(false) => {}
        _ => return,
    }

    let scroll_ok = item_facts(world, player, scroll_oid)
        .is_some_and(|(id, _)| world.data.enchant.scroll(id).is_some());
    let item_ok = item_facts(world, player, item_oid).is_some();
    if !scroll_ok || !item_ok {
        if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
            q.item_oid = 0;
            q.scroll_oid = 0;
        }
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::INAPPROPRIATE_ENCHANT_CONDITIONS,
        );
        send(world, client_id, sp::ex_put_enchant_scroll_item_result(0));
        return;
    }

    let tick = world.tick;
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.scroll_oid = scroll_oid;
        q.item_oid = item_oid;
        q.stamped_tick = Some(tick);
    }
    send(
        world,
        client_id,
        sp::ex_put_enchant_scroll_item_result(scroll_oid),
    );
}

fn waiting_scroll(world: &World, player: i32) -> Option<i32> {
    world
        .comp_opt::<EnchantRequest>(player)
        .filter(|q| !q.processing && q.scroll_oid != 0)
        .map(|q| q.scroll_oid)
}

pub(crate) fn handle_put_target(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, item_oid)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };

    let Some(scroll_oid) = waiting_scroll(world, player) else {
        return;
    };

    let valid = validity(world, player, scroll_oid, item_oid);
    if !valid {
        if item_facts(world, player, item_oid).is_some() {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                client_id,
                sp::sm_ids::DOES_NOT_FIT_STRENGTHENING_CONDITIONS_OF_THE_SCROLL,
            );
        }
        world.objects.remove_component::<EnchantRequest>(&player);
        send(world, client_id, sp::ex_put_enchant_target_item_result(0));
        return;
    }
    let tick = world.tick;
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.item_oid = item_oid;
        q.stamped_tick = Some(tick);
    }
    send(
        world,
        client_id,
        sp::ex_put_enchant_target_item_result(item_oid),
    );
}

pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    send(
        world,
        client_id,
        enchant_result(enchant_result::ERROR, 0, 0, 0, [0; 3]),
    );
    world.objects.remove_component::<EnchantRequest>(&player);
}

pub(crate) fn handle_put_support(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [support_oid, item_oid])) = player_and_ints(world, client_id, body) else {
        return;
    };

    let Some(scroll_oid) = waiting_scroll(world, player) else {
        return;
    };

    if !support_valid(world, player, scroll_oid, item_oid, support_oid) {
        if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
            q.support_oid = 0;
        }
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::INAPPROPRIATE_ENCHANT_CONDITIONS,
        );
        send(world, client_id, sp::ex_put_enchant_support_item_result(0));
        return;
    }
    let tick = world.tick;
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.item_oid = item_oid;
        q.support_oid = support_oid;
        q.stamped_tick = Some(tick);
    }
    send(
        world,
        client_id,
        sp::ex_put_enchant_support_item_result(support_oid),
    );
}

pub(crate) fn handle_remove_support(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let tick = world.tick;
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.support_oid = 0;
        q.stamped_tick = Some(tick);
    }
    send(
        world,
        client_id,
        sp::ex_remove_enchant_support_item_result(),
    );
}

fn support_valid(
    world: &World,
    player: i32,
    scroll_oid: i32,
    item_oid: i32,
    support_oid: i32,
) -> bool {
    let (Some((scroll_item_id, _)), Some((item_id, enchant)), Some((support_item_id, _))) = (
        item_facts(world, player, scroll_oid),
        item_facts(world, player, item_oid),
        item_facts(world, player, support_oid),
    ) else {
        return false;
    };
    let (Some(scroll_tpl), Some(target), Some(support_tpl), Some(support)) = (
        world.data.item_data.get(scroll_item_id),
        world.data.item_data.get(item_id),
        world.data.item_data.get(support_item_id),
        world.data.enchant.support(support_item_id),
    ) else {
        return false;
    };
    world.data.enchant.is_support_valid(
        scroll_tpl.etc_item_type,
        support,
        support_tpl.etc_item_type,
        target,
        enchant,
        target_gates(world, item_id),
    )
}

fn validity(world: &World, player: i32, scroll_oid: i32, item_oid: i32) -> bool {
    let Some((scroll_item_id, _)) = item_facts(world, player, scroll_oid) else {
        return false;
    };
    let Some((item_id, enchant)) = item_facts(world, player, item_oid) else {
        return false;
    };
    let Some(scroll) = world.data.enchant.scroll(scroll_item_id) else {
        return false;
    };
    let Some(scroll_tpl) = world.data.item_data.get(scroll_item_id) else {
        return false;
    };
    let Some(target) = world.data.item_data.get(item_id) else {
        return false;
    };
    world.data.enchant.is_target_valid(
        scroll,
        scroll_tpl.etc_item_type.enchant_traits().weapon,
        target,
        enchant,
        target_gates(world, item_id),
    )
}

fn target_gates(world: &World, item_id: i32) -> data::enchant_data::TargetGates {
    data::enchant_data::TargetGates {
        blacklisted: world
            .cfg
            .character
            .enchant_black_list
            .binary_search(&item_id)
            .is_ok(),
    }
}

fn enchant_over_limit(
    world: &World,
    scroll: &data::enchant_data::EnchantScroll,
    target: &data::item_data::template::ItemTemplate,
    current: i32,
) -> bool {
    world.cfg.character.disable_over_enchanting
        && (current == scroll.max_enchant
            || (target.enchant_limit != 0 && current == target.enchant_limit))
}

fn consume_one(world: &mut World, client_id: u32, player: i32, item_oid: i32, what: &str) -> bool {
    let removed = inventory::remove_inventory_item_change(world, player, item_oid, 1).is_some();
    if !removed {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::INCORRECT_ITEM_COUNT_2,
        );
        punishment::illegal_action(
            world,
            player,
            &format!("Player {player} tried to enchant with a {what} he doesn't have"),
        );
    }
    removed
}

pub(crate) fn handle_enchant(world: &mut World, client_id: u32, body: &[u8]) {
    // In ticks of 100 ms (2 s).
    const AUTOENCHANT_MIN_TICKS: u64 = 20;

    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let Some(item_oid) = r.read_i32() else { return };
    let support_id = r.read_i32().unwrap_or(0);

    match world
        .objects
        .get_component::<EnchantRequest>(&player)
        .map(|q| q.processing)
    {
        Some(false) => {}
        _ => return,
    }
    let (scroll_oid, support_object) = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .map_or((0, 0), |q| (q.scroll_oid, q.support_oid));
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.item_oid = item_oid;
        q.processing = true;
    }

    if crate::game_loop::character::requests::is_trading_or_in_store(world, player) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        world.objects.remove_component::<EnchantRequest>(&player);
        return;
    }

    let err = |world: &mut World| {
        world.objects.remove_component::<EnchantRequest>(&player);
        send(
            world,
            client_id,
            enchant_result(enchant_result::ERROR, 0, 0, 0, [0; 3]),
        );
    };
    let inappropriate = |world: &mut World| {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::INAPPROPRIATE_ENCHANT_CONDITIONS,
        );
        err(world);
    };

    let (Some((scroll_item_id, _)), Some((item_id, current))) = (
        item_facts(world, player, scroll_oid),
        item_facts(world, player, item_oid),
    ) else {
        world.objects.remove_component::<EnchantRequest>(&player);
        return;
    };
    let Some(scroll) = world.data.enchant.scroll(scroll_item_id).cloned() else {
        world.objects.remove_component::<EnchantRequest>(&player);
        return;
    };
    let Some(scroll_tpl) = world.data.item_data.get(scroll_item_id).cloned() else {
        return;
    };
    let Some(target_tpl) = world.data.item_data.get(item_id).cloned() else {
        return;
    };
    let etc = scroll_tpl.etc_item_type;

    if !world.data.enchant.is_target_valid(
        &scroll,
        etc.enchant_traits().weapon,
        &target_tpl,
        current,
        target_gates(world, target_tpl.item_id),
    ) || enchant_over_limit(world, &scroll, &target_tpl, current)
    {
        inappropriate(world);
        return;
    }

    if support_object != 0 && support_id != support_object {
        err(world);
        return;
    }
    let support = match support_object {
        0 => None,
        oid => {
            let Some((sid, _)) = item_facts(world, player, oid) else {
                err(world);
                return;
            };
            let Some(sup) = world.data.enchant.support(sid).copied() else {
                err(world);
                return;
            };
            let support_type = world
                .data
                .item_data
                .get(sid)
                .map_or_default(|t| t.etc_item_type);
            if !world.data.enchant.is_support_valid(
                etc,
                &sup,
                support_type,
                &target_tpl,
                current,
                target_gates(world, target_tpl.item_id),
            ) {
                inappropriate(world);
                return;
            }
            Some(sup)
        }
    };

    // Anti-auto-enchant: under 2 s since the last window interaction is
    // refused. Must stay between the validation and the destroys.
    let stamped = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .and_then(|q| q.stamped_tick);
    if stamped.is_none_or(|t| world.tick.saturating_sub(t) < AUTOENCHANT_MIN_TICKS) {
        let punish = world.cfg.general.default_punish;
        punishment::handle_illegal_player_action(
            world,
            player,
            &format!("Player {player} use autoenchant program "),
            punish,
        );
        world.objects.remove_component::<EnchantRequest>(&player);
        send(
            world,
            client_id,
            enchant_result(enchant_result::ERROR, 0, 0, 0, [0; 3]),
        );
        return;
    }

    // The client cannot press Enchant without the scroll in the bag, so a
    // missing one is punished.
    if !consume_one(world, client_id, player, scroll_oid, "scroll") {
        err(world);
        return;
    }
    if support.is_some() && !consume_one(world, client_id, player, support_object, "support item") {
        err(world);
        return;
    }

    // `chance_no_bonus` includes the safe-enchant short circuit but not the
    // flat bonus.
    let chance_no_bonus = world.data.enchant.base_chance(
        &target_tpl,
        target_tpl.is_magic_weapon,
        scroll.scroll_group_for(target_tpl.item_id),
        current,
        scroll.safe_enchant,
        0.0,
    );
    if chance_no_bonus < 0.0 {
        inappropriate(world);
        return;
    }
    let support_bonus = support.map_or(0.0, |s| s.bonus_rate);
    let crystal_level = target_tpl.crystal_type.level();
    let enchant_rate_stat = if crystal_level > data::item_data::kinds::CrystalType::None.level()
        && crystal_level < data::item_data::kinds::CrystalType::Event.level()
    {
        crate::game_loop::helpers::stat_value(
            world,
            player,
            data::model::stats::Stat::EnchantRate,
            0.0,
        )
    } else {
        0.0
    };
    let final_chance =
        (chance_no_bonus + scroll.bonus_rate + support_bonus + enchant_rate_stat).min(100.0);
    let success = world.roll_f64() * 100.0 < final_chance
        || crate::game_loop::character::luck::try_luck(world, player);

    if world.cfg.general.log_item_enchants {
        let char_name = world
            .objects
            .get_component::<data::model::Player>(&player)
            .map(|p| p.name.clone());
        commons::audit::record(
            commons::audit::Category::Enchant,
            serde_json::json!({
                "kind": "item",
                "result": if success { "success" } else { "fail" },
                "char_name": char_name,
                "oid": player,
                "item_oid": item_oid,
                "enchant_from": current,
                "chance": final_chance,
                "scroll_id": scroll.id,
                "support_id": support.as_ref().map(|s| s.id),
            }),
        );
    }

    if success {
        // A support item, when present, supplies both the step range and the
        // cap; otherwise the scroll does.
        let (cap, min, max) = match &support {
            Some(s) => (s.max_enchant, s.random_min, s.random_max),
            None => (scroll.max_enchant, scroll.random_min, scroll.random_max),
        };
        let step = roll_enchant_step(world, min, max);
        apply_success(
            world,
            client_id,
            player,
            item_oid,
            current,
            chance_no_bonus,
            step,
            cap,
        );
        announce_success(world, player, item_oid, &target_tpl);
        quests::notify_item_event(world, client_id, player, item_id, ItemEvent::Improved);
    } else {
        apply_failure(
            world,
            client_id,
            player,
            item_oid,
            current,
            etc,
            &target_tpl,
        );
    }

    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.processing = false;
    }
    inventory::send_inventory_item_list(world, player);
}

#[allow(clippy::too_many_arguments)]
/// Random step, inclusive at both ends; `min` when `min >= max`.
fn roll_enchant_step(world: &mut World, min: i32, max: i32) -> i32 {
    if max > min {
        min + world.roll(max - min + 1)
    } else {
        min
    }
}

fn shown_options(world: &World, player: i32, item_oid: i32) -> [i32; 3] {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(item_oid))
        .and_then(|it| {
            world
                .data
                .item_data
                .get(it.item_id)
                .map(|t| t.enchant_options_at(it.enchant_level))
        })
        .unwrap_or([0; 3])
}

fn apply_success(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_oid: i32,
    current: i32,
    chance_no_bonus: f64,
    step: i32,
    cap: i32,
) {
    let new_level = if chance_no_bonus > 0.0 {
        (current + step).min(cap)
    } else {
        current
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.set_item_enchant(item_oid, new_level);
    }
    super::agathion::on_enchant_change(world, player, item_oid, current);
    super::enchant_options::on_enchant_change(world, player, item_oid);
    let options = shown_options(world, player, item_oid);
    send(
        world,
        client_id,
        enchant_result(enchant_result::SUCCESS, 0, 0, new_level, options),
    );
    if world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some())
    {
        super::item_skills::on_armor_enchanted(world, player, item_oid);
        finish_equip_change(world, client_id, player, &[item_oid]);
    }
}

fn announce_success(
    world: &mut World,
    player: i32,
    item_oid: i32,
    target_tpl: &data::item_data::template::ItemTemplate,
) {
    const FIREWORK: (i32, i32) = (5965, 1);

    let Some((_, level)) = item_facts(world, player, item_oid) else {
        return;
    };
    let announced = if target_tpl.kind == data::item_data::kinds::ItemKind::Armor {
        level == 6
    } else {
        level == 7 || level == 15
    };
    if !announced {
        return;
    }
    // Sent before the firework lookups, which may return early.
    let name = crate::game_loop::helpers::player_name_or_empty(world, player);
    crate::game_loop::net::broadcast::broadcast_including_self(
        world,
        player,
        &sp::system_message_with(
            sp::sm_ids::C1_HAS_SUCCESSFULLY_ENCHANTED_A_S2_S3,
            &[
                sp::SmParam::Text(name),
                sp::SmParam::Int(level),
                sp::SmParam::ItemName(target_tpl.item_id),
            ],
        ),
    );
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, player) else {
        return;
    };
    let Some((hit_time, reuse_delay)) = world
        .data
        .skill_data
        .get(FIREWORK.0, FIREWORK.1)
        .map(|s| (s.hit_time, s.reuse_delay))
    else {
        return;
    };
    let at = (player, pos.x, pos.y, pos.z);
    crate::game_loop::net::broadcast::broadcast_including_self(
        world,
        player,
        &sp::magic_skill_use_raw(
            at,
            at,
            FIREWORK.0,
            FIREWORK.1,
            hit_time,
            reuse_delay,
            crate::game_loop::skills::cast::skill_world_position(world, player),
        ),
    );
}

fn apply_failure(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_oid: i32,
    current: i32,
    etc: EtcItemType,
    target_tpl: &data::item_data::template::ItemTemplate,
) {
    let scroll = etc.enchant_traits();
    if scroll.safe {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::ENCHANT_FAILED_THE_ENCHANT_VALUE_FOR_THE_CORRESPONDING_ITEM_WILL_BE_EXACTLY_RETAINED,
        );
        send(
            world,
            client_id,
            enchant_result(
                enchant_result::SAFE_FAIL,
                0,
                0,
                current,
                shown_options(world, player, item_oid),
            ),
        );
        return;
    }

    if world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some())
    {
        crate::game_loop::items::send_equip_line(
            world,
            client_id,
            target_tpl.item_id,
            current,
            false,
        );
    }
    unequip_if_worn(world, client_id, player, item_oid);

    if scroll.blessed || scroll.blessed_down {
        let new_level = if scroll.blessed_down {
            (current - 1).max(0)
        } else {
            0
        };
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
            inv.set_item_enchant(item_oid, new_level);
        }
        if scroll.blessed_down {
            crate::game_loop::helpers::send_message(
                world,
                client_id,
                "The enchant value is decreased by 1.",
            );
        } else {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                client_id,
                sp::sm_ids::THE_BLESSED_ENCHANT_FAILED_THE_ENCHANT_VALUE_OF_THE_ITEM_BECAME_0,
            );
        }
        send(
            world,
            client_id,
            enchant_result(enchant_result::BLESSED_FAIL, 0, 0, 0, [0; 3]),
        );
        return;
    }

    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_by_object_id(item_oid, 1);
    }
    let count = if target_tpl.is_crystallizable() {
        i64::from(
            (target_tpl.crystal_count_at(current) - (target_tpl.crystal_count + 1) / 2).max(0),
        )
    } else {
        0
    };
    let crystal_id = target_tpl.crystal_type.crystal_item_id();
    match (crystal_id, count) {
        (Some(cid), n) if n > 0 => {
            if let Some(new_oid) = world.alloc_object_id()
                && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
            {
                inv.add_item(&world.data.item_data, new_oid, cid, n);
                crate::game_loop::character::inventory::record_item_change(
                    world,
                    player,
                    cid,
                    n,
                    "enchant_fail",
                );
            }
            crate::game_loop::helpers::send_sm_to_client(
                world,
                client_id,
                sp::sm_ids::YOU_HAVE_EARNED_S2_S1_S,
                &[sp::SmParam::ItemName(cid), sp::SmParam::Long(n)],
            );
            send(
                world,
                client_id,
                enchant_result(enchant_result::FAIL, cid, n, 0, [0; 3]),
            );
        }
        _ => send(
            world,
            client_id,
            enchant_result(enchant_result::NO_CRYSTAL, 0, 0, 0, [0; 3]),
        ),
    }
}

fn over_enchant_ceiling(world: &World, item_id: i32, enchant_level: i32) -> Option<i32> {
    let t = world.data.item_data.get(item_id)?;
    if !t.is_equipable() {
        return None;
    }
    let ceiling = world.data.enchant.max_enchant_for_type2(t.type2)?;
    (enchant_level > ceiling).then_some(ceiling)
}

fn over_enchant_protects(world: &World, player: i32) -> bool {
    world.cfg.character.over_enchant_protection
        && !world
            .objects
            .get_component::<data::model::Player>(&player)
            .is_some_and(|p| p.is_gm(&world.data))
}

fn punish_over_enchant(world: &mut World, player: i32) {
    let punishment = world.cfg.character.over_enchant_punishment;
    if punishment == data::model::punishment::IllegalActionPunishment::None {
        return;
    }
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "[Server]: You have over-enchanted items!",
        );
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "[Server]: Respect our server rules.",
        );
    }
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        network::server_packets::ex_show_screen_message("You have over-enchanted items!", 2, 6000),
    );
    crate::game_loop::moderation::punishment::handle_illegal_player_action(
        world,
        player,
        "has over-enchanted items.",
        punishment,
    );
}

pub(crate) fn over_enchant_sweep(world: &mut World, player: i32) {
    if !over_enchant_protects(world, player) {
        return;
    }
    // Keyed on object id: destroying by item id would also take a plain
    // duplicate.
    let offenders: Vec<(i32, i32, i32, i32, i64)> = {
        let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
            return;
        };
        inv.items()
            .iter()
            .filter_map(|it| {
                let ceiling = over_enchant_ceiling(world, it.item_id, it.enchant_level)?;
                Some((
                    it.object_id,
                    it.item_id,
                    it.enchant_level,
                    ceiling,
                    it.count,
                ))
            })
            .collect()
    };
    if offenders.is_empty() {
        return;
    }
    for (object_id, item_id, enchant, ceiling, count) in &offenders {
        tracing::info!(
            "Over-enchanted (+{enchant}) item {item_id} (ceiling {ceiling}) removed from player {player}"
        );
        crate::game_loop::items::destroy_item_by_object_id(world, player, *object_id, *count);
    }
    punish_over_enchant(world, player);
}

pub(crate) fn over_enchant_on_use(world: &mut World, player: i32, item_object_id: i32) -> bool {
    if !over_enchant_protects(world, player) {
        return false;
    }
    let Some((item_id, enchant, count)) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(item_object_id))
        .map(|it| (it.item_id, it.enchant_level, it.count))
    else {
        return false;
    };
    let Some(ceiling) = over_enchant_ceiling(world, item_id, enchant) else {
        return false;
    };
    tracing::info!(
        "Over-enchanted (+{enchant}) item {item_id} (ceiling {ceiling}) removed from player {player}"
    );
    crate::game_loop::items::destroy_item_by_object_id(world, player, item_object_id, count);
    punish_over_enchant(world, player);
    true
}

pub(super) fn is_busy(world: &World, client_id: u32, player: i32) -> bool {
    use crate::game_loop::helpers::{has_item_request, send_sm_bare_to_client};
    if world.has::<data::model::components::combat::Casting>(player) {
        return true;
    }
    let has_window = has_item_request(world, player);
    if has_window {
        let message = sp::sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN;
        send_sm_bare_to_client(world, client_id, message);
    }
    has_window
}
