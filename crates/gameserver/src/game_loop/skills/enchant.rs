use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::character::inventory::{count_of, destroy_item_by_item_id, reduce_adena};
use crate::game_loop::helpers::{send_sm_bare_to_client, send_sm_to_client, send_to_client};
use crate::game_loop::world::World;
use commons::network::PacketReader;
use commons::number::ToNumber;
use data::enchant_skill_groups::EnchantSkillCost;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::skills::{Reuses, SkillBook, SkillEnchants};
use network::server_packets;

const NORMAL: i32 = 0;
const BLESSED: i32 = 1;
const UNTRAIN: i32 = 2;
const CHANGE: i32 = 3;
const IMMORTAL: i32 = 4;

fn type_name(t: i32) -> Option<&'static str> {
    match t {
        NORMAL => Some("NORMAL"),
        BLESSED => Some("BLESSED"),
        UNTRAIN => Some("UNTRAIN"),
        CHANGE => Some("CHANGE"),
        IMMORTAL => Some("IMMORTAL"),
        _ => None,
    }
}

/// Only an awakened (sixth class) player may enchant; while `AwakeningEnabled`
/// is off, a 4th class may.
fn may_enchant(world: &World, object_id: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return false;
    };
    let is = |category| world.data.categories.contains(category, p.class_id);
    is("SIXTH_CLASS_GROUP") || (!world.cfg.character.awakening_enabled && is("FOURTH_CLASS_GROUP"))
}

fn busy_for_enchant(world: &World, object_id: i32) -> bool {
    let transformed_or_selling = world
        .objects
        .get_component::<Player>(&object_id)
        .is_none_or(|p| p.transform_id != 0 || p.selling_buffs);
    transformed_or_selling
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&object_id)
        || crate::game_loop::space::shuttles::in_boat_or_air_ship(world, object_id)
        || world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::combat::has_attack_stance(world, object_id)
        || crate::game_loop::olympiad::in_match(world, object_id)
}

pub(crate) fn handle_request_enchant_skill_info(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let mut r = PacketReader::new(ex_body);
    let (Some(skill_id), Some(level), Some(sub)) = (r.read_i32(), r.read_i16(), r.read_i16())
    else {
        return;
    };
    let (level, sub) = (i32::from(level), i32::from(sub));
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if skill_id <= 0 || level <= 0 || sub < 0 || !may_enchant(world, object_id) {
        return;
    }
    if crate::game_loop::skills::skill_variant(world, skill_id, level, sub).is_none() {
        return;
    }
    let routes = world.data.skill_data.enchant_routes(skill_id, level);
    if routes.is_empty() {
        return;
    }
    let known = known_skill(world, object_id, skill_id);
    if known != Some((level, sub)) {
        return;
    }
    let pkt = info_packet(world, skill_id, level, sub);
    send_to_client(world, client_id, pkt);
}

fn info_packet(world: &World, skill_id: i32, level: i32, sub: i32) -> Vec<u8> {
    let mut route_starts: Vec<i32> = world
        .data
        .skill_data
        .enchant_routes(skill_id, level)
        .iter()
        .map(|&(first, _)| first)
        .collect();
    java_hash_set_order(&mut route_starts);
    let max_enchant = world.data.enchant_skill_groups.len().to_i32();
    network::enter_world::ex_enchant_skill_info(
        skill_id,
        level,
        sub,
        sub,
        &route_starts,
        max_enchant,
    )
}

/// The client packet lists the routes in hash-set order: by bucket (`value &
/// (capacity - 1)`, capacity 16, doubled past 0.75 load), then insertion order,
/// so 2001, 4001, 1001, 3001.
pub(crate) fn java_hash_set_order(values: &mut [i32]) {
    let mut capacity = 16usize;
    while values.len() * 4 > capacity * 3 {
        capacity *= 2;
    }
    let mask = capacity.to_i32() - 1;
    values.sort_by_key(|&v| (v ^ (v.cast_unsigned() >> 16).cast_signed()) & mask);
}

/// Without a cost row the packet is its four header fields only; a type the row
/// does not list reads SP 0, chance 100 and no items.
fn info_detail_packet(world: &World, ty: i32, skill_id: i32, level: i32, sub: i32) -> Vec<u8> {
    let name = type_name(ty).unwrap_or("");
    let cost = world.data.enchant_skill_groups.cost_for(sub % 1000);
    network::enter_world::ex_enchant_skill_info_detail(
        ty,
        skill_id,
        level,
        sub,
        cost.map(|c| {
            (
                c.sp.get(name).copied().unwrap_or(0),
                c.chance.get(name).copied().unwrap_or(100),
                c.items.get(name).map_or_default(Vec::as_slice),
            )
        }),
    )
}

fn read_enchant_request(ex_body: &[u8]) -> Option<(i32, i32, i32, i32)> {
    let mut r = PacketReader::new(ex_body);
    let ty = r.read_i32()?;
    let skill_id = r.read_i32()?;
    let level = r.read_i16()?;
    let sub = r.read_i16()?;
    let (level, sub) = (i32::from(level), i32::from(sub));
    if skill_id <= 0 || level <= 0 || sub < 0 || type_name(ty).is_none() {
        return None;
    }
    Some((ty, skill_id, level, sub))
}

pub(crate) fn handle_request_enchant_skill_info_detail(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((ty, skill_id, level, sub)) = read_enchant_request(ex_body) else {
        return;
    };
    if world.player_oid(client_id).is_none() {
        return;
    }
    let pkt = info_detail_packet(world, ty, skill_id, level, sub);
    send_to_client(world, client_id, pkt);
}

/// The player's known (level, sub-level) for the skill.
fn known_skill(world: &World, object_id: i32, skill_id: i32) -> Option<(i32, i32)> {
    let level = world
        .objects
        .get_component::<SkillBook>(&object_id)?
        .0
        .get(&skill_id)
        .copied()?;
    let sub = crate::game_loop::skills::enchant_sub_level(world, object_id, skill_id);
    Some((level, sub))
}

pub(crate) fn handle_request_enchant_skill(world: &mut World, client_id: u32, ex_body: &[u8]) {
    use server_packets::sm_ids;

    let Some((ty, skill_id, level, target_sub)) = read_enchant_request(ex_body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !may_enchant(world, object_id) || busy_for_enchant(world, object_id) {
        return;
    }
    let Some((known_level, cur_sub)) = known_skill(world, object_id, skill_id) else {
        return;
    };
    if known_level != level
        || world
            .data
            .skill_data
            .enchant_routes(skill_id, level)
            .is_empty()
    {
        return;
    }
    // `CHANGE` stays on the same step of another route; everything else
    // advances exactly one step, from +0 to a route's first.
    let valid_step = if ty == CHANGE {
        cur_sub > 0 && (target_sub % 1000) == (cur_sub % 1000)
    } else if cur_sub > 0 {
        cur_sub + 1 == target_sub
    } else {
        target_sub > 1000 && target_sub % 1000 == 1
    };
    if !valid_step {
        return;
    }
    if crate::game_loop::skills::skill_variant(world, skill_id, level, target_sub).is_none() {
        return;
    }
    let type_key = type_name(ty).expect("checked");
    let Some(cost) = world
        .data
        .enchant_skill_groups
        .cost_for(target_sub % 1000)
        .cloned()
    else {
        return;
    };
    let required: Vec<(i32, i64)> = cost.items.get(type_key).cloned().unwrap_or_default();

    for &(item_id, count) in &required {
        if count_of(world, object_id, item_id) < count {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_DO_NOT_HAVE_ALL_OF_THE_ITEMS_NEEDED_TO_ENCHANT_THAT_SKILL,
            );
            return;
        }
    }
    // SP is checked before anything is taken.
    let sp_cost = cost.sp.get(type_key).copied().unwrap_or(0);
    let enough_sp = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.sp >= sp_cost);
    if !enough_sp {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_ENCHANT_THAT_SKILL,
        );
        return;
    }
    for &(item_id, count) in &required {
        let taken = if item_id == ADENA_ID {
            reduce_adena(world, client_id, object_id, count)
        } else {
            destroy_item_by_item_id(world, object_id, item_id, count)
        };
        if !taken {
            return;
        }
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.sp -= sp_cost;
    }

    // `UNTRAIN` pays its cost row and rolls nothing.
    if ty != UNTRAIN {
        roll_and_apply(
            world, client_id, object_id, ty, skill_id, level, cur_sub, target_sub, &cost,
        );
    }

    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    refresh_skill_list(world, object_id);

    if let Some((level, sub_level)) = known_skill(world, object_id, skill_id) {
        let info = info_packet(world, skill_id, level, sub_level);
        send_to_client(world, client_id, info);
        let max_enchant = world.data.enchant_skill_groups.len().to_i32();
        let step = sub_level % 1000;
        let next_sub = sub_level - step + (step + 1).min(max_enchant);
        let detail = info_detail_packet(world, ty, skill_id, level, next_sub);
        send_to_client(world, client_id, detail);
        crate::game_loop::client::shortcuts::update_skill_shortcuts(
            world, object_id, skill_id, level, sub_level,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn roll_and_apply(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    ty: i32,
    skill_id: i32,
    level: i32,
    cur_sub: i32,
    target_sub: i32,
    cost: &EnchantSkillCost,
) {
    use server_packets::{SmParam, sm_ids};

    let type_key = type_name(ty).unwrap_or("");
    // A missing chance row (CHANGE, IMMORTAL) never fails.
    let chance = cost.chance.get(type_key).copied().unwrap_or(100);
    let success = world.roll(100) < chance;

    if world.cfg.general.log_skill_enchants {
        let char_name = world
            .objects
            .get_component::<Player>(&object_id)
            .map(|p| p.name.clone());
        commons::audit::record(
            commons::audit::Category::Enchant,
            serde_json::json!({
                "kind": "skill",
                "result": if success { "success" } else { "fail" },
                "char_name": char_name,
                "oid": object_id,
                "skill_id": skill_id,
                "skill_level": level,
                "sub_level_from": cur_sub,
                "sub_level_to": target_sub,
                "route": type_key,
                "chance": chance,
            }),
        );
    }

    let new_sub = if success {
        Some(target_sub)
    } else {
        match ty {
            // `NORMAL` and `CHANGE` failure drop to the route's fail step (0 =
            // unenchanted).
            NORMAL | CHANGE => Some(if cur_sub > 0 && cost.enchant_fail_level > 0 {
                cur_sub - (cur_sub % 1000) + cost.enchant_fail_level
            } else {
                0
            }),
            _ => None,
        }
    };
    if let Some(new_sub) = new_sub
        && let Some(ench) = world.objects.get_component_mut::<SkillEnchants>(&object_id)
    {
        if new_sub > 0 {
            ench.0.insert(skill_id, new_sub);
        } else {
            ench.0.remove(&skill_id);
        }
    }
    if new_sub.is_some() {
        let key = world
            .data
            .skill_data
            .get(skill_id, level)
            .map(data::model::skill::Skill::reuse_key);
        let now = world.tick;
        if let Some(key) = key
            && let Some(reuses) = world.objects.get_component_mut::<Reuses>(&object_id)
            && let Some(reuse) = reuses.0.get_mut(&key)
            && reuse.until_tick > now
        {
            reuse.total_ms = ((reuse.until_tick - now) * 100).to_i32();
        }
    }

    if success {
        let sm = if ty == CHANGE {
            sm_ids::ENCHANT_SKILL_ROUTE_CHANGE_WAS_SUCCESSFUL_LV_OF_ENCHANT_SKILL_S1_WILL_REMAIN
        } else {
            sm_ids::SKILL_ENCHANT_WAS_SUCCESSFUL_S1_HAS_BEEN_ENCHANTED
        };
        send_sm_to_client(
            world,
            client_id,
            sm,
            &[SmParam::SkillName {
                id: skill_id,
                level: 1,
                sub_level: 0,
            }],
        );
    } else if ty == BLESSED {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::SKILL_ENCHANT_FAILED_CURRENT_LEVEL_OF_ENCHANT_SKILL_S1_WILL_REMAIN_UNCHANGED,
            &[SmParam::SkillName {
                id: skill_id,
                level,
                sub_level: cur_sub,
            }],
        );
    } else if ty == NORMAL || ty == CHANGE {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::SKILL_ENCHANT_FAILED_THE_SKILL_WILL_BE_INITIALIZED,
        );
    }
    // An IMMORTAL failure has no message.
    send_to_client(
        world,
        client_id,
        network::enter_world::ex_enchant_skill_result(success),
    );
}
