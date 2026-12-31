use super::grant_and_notify;
use super::support::magic_succeeds;
use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::npc_template;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use network::server_packets;

pub(crate) fn apply_spoil(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use data::model::npc::Npc;
    use server_packets::sm_ids;

    // A failed roll comes before the target checks and says nothing at all.
    if !magic_succeeds(world, caster_oid, target_oid, skill) {
        return;
    }
    let is_monster = crate::game_loop::combat::is_npc_oid(target_oid)
        && npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_auto_attackable);
    let dead = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .is_none_or(|v| v.dead);
    if !is_monster || dead {
        send_sm(world, caster_oid, sm_ids::INVALID_TARGET);
        return;
    }
    if world
        .objects
        .get_component::<Npc>(&target_oid)
        .is_some_and(|n| n.spoiler_object_id != 0)
    {
        send_sm(world, caster_oid, sm_ids::IT_HAS_ALREADY_BEEN_SPOILED);
        return;
    }
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
        npc.spoiler_object_id = caster_oid;
    }
    send_sm(
        world,
        caster_oid,
        sm_ids::THE_SPOIL_CONDITION_HAS_BEEN_ACTIVATED,
    );
    crate::game_loop::combat::npc_wake_on_attacked(world, target_oid, caster_oid);
    crate::game_loop::npc::ai::faction::faction_call_on_attacked(
        world, target_oid, caster_oid, false,
    );
}

/// Short of slots or weight, the loot stays on the mob, and its death does not
/// roll another.
pub(crate) fn apply_plunder(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use data::model::npc::Npc;
    use server_packets::sm_ids;

    if !magic_succeeds(world, caster_oid, target_oid, skill)
        || !world
            .objects
            .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    let Some(t) = crate::game_loop::combat::is_npc_oid(target_oid)
        .then(|| npc_template(world, target_oid))
        .flatten()
        .filter(|t| t.is_auto_attackable())
        .cloned()
    else {
        send_sm(world, caster_oid, sm_ids::INVALID_TARGET);
        return;
    };
    if world
        .objects
        .get_component::<Npc>(&target_oid)
        .is_some_and(|n| n.spoiler_object_id != 0)
    {
        send_sm(
            world,
            caster_oid,
            sm_ids::PLUNDER_SKILL_HAS_BEEN_ALREADY_USED_ON_THIS_TARGET,
        );
        return;
    }
    let loot = crate::game_loop::death::roll_spoil_drops(world, &t, caster_oid);
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
        npc.plundered = true;
        npc.spoiler_object_id = caster_oid;
        npc.sweep_items = if loot.is_empty() {
            None
        } else {
            Some(loot.clone())
        };
    }
    if !sweep_fits(world, caster_oid, &loot) {
        return;
    }
    if let Some(items) = world
        .objects
        .get_component_mut::<Npc>(&target_oid)
        .and_then(|n| n.sweep_items.take())
    {
        let factor = if crate::game_loop::character::luck::try_luck(world, caster_oid) {
            2
        } else {
            1
        };
        let items = items
            .into_iter()
            .map(|(id, count)| (id, count * factor))
            .collect();
        hand_out_sweep(world, caster_oid, target_oid, items, false);
    }
    crate::game_loop::combat::npc_wake_on_attacked(world, target_oid, caster_oid);
    crate::game_loop::npc::ai::faction::faction_call_on_attacked(
        world, target_oid, caster_oid, false,
    );
}

/// Counts are ignored: each loot line needs at most one slot and adds one
/// unit's weight.
pub(crate) fn sweep_fits(world: &World, caster_oid: i32, pending: &[(i32, i64)]) -> bool {
    let mut slots = 0i64;
    let mut loot_weight = 0i64;
    let inventory = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&caster_oid);
    for &(item_id, _) in pending {
        let template = world.data.item_data.get(item_id);
        let stackable = template.is_some_and(|t| t.is_stackable);
        let held = inventory.map_or(0, |i| i.count_of(item_id));
        slots += i64::from(!stackable || held <= 0);
        loot_weight += template.map_or(0, |t| i64::from(t.weight));
    }
    crate::game_loop::stats::weight::validate_capacity(world, caster_oid, slots)
        && crate::game_loop::stats::weight::validate_weight(world, caster_oid, loot_weight)
}

pub(crate) fn is_spoil_owner(world: &World, sweeper: i32, spoiler: i32) -> bool {
    sweeper == spoiler
        || crate::game_loop::party::command_channel::is_in_looter_party(world, sweeper, spoiler)
}

use network::server_packets::sm_ids::C1_HAS_OBTAINED_S2_BY_USING_SWEEPER;
use network::server_packets::sm_ids::C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER;

fn hand_out_sweep(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    items: Vec<(i32, i64)>,
    solo_sweep: bool,
) {
    use data::model::components::space::Position;
    use server_packets::SmParam;
    let corpse = world
        .objects
        .get_component::<Position>(&target_oid)
        .map_or((0, 0), |p| (p.x, p.y));
    let party_id = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&caster_oid)
        .map(|r| r.0);
    for (item_id, count) in items {
        let Some(party_id) = party_id else {
            if solo_sweep {
                grant_sweep(world, caster_oid, item_id, count);
            } else {
                grant_and_notify(world, caster_oid, &[(item_id, count, 0)]);
            }
            continue;
        };
        if item_id == data::item_data::ADENA_ID {
            crate::game_loop::party::distribute_item(
                world, party_id, caster_oid, item_id, count, corpse,
            );
            continue;
        }
        let looter = crate::game_loop::party::item_looter(world, caster_oid, item_id, true, corpse);
        grant_sweep(world, looter, item_id, count);
        let looter_name = crate::game_loop::helpers::player_name_or_empty(world, looter);
        let sm = if count > 1 {
            server_packets::system_message_with(
                C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER,
                &[
                    SmParam::Text(looter_name),
                    SmParam::ItemName(item_id),
                    SmParam::Long(count),
                ],
            )
        } else {
            server_packets::system_message_with(
                C1_HAS_OBTAINED_S2_BY_USING_SWEEPER,
                &[SmParam::Text(looter_name), SmParam::ItemName(item_id)],
            )
        };
        crate::game_loop::party::broadcast_to_party(world, party_id, &sm, Some(looter));
    }
}

fn grant_sweep(world: &mut World, looter: i32, item_id: i32, count: i64) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, looter) else {
        grant_and_notify(world, looter, &[(item_id, count, 0)]);
        return;
    };
    let sm = crate::game_loop::character::inventory::earned_line(item_id, count);
    let src = data::model::inventory::ItemInstance::detached(0, item_id, count, 0);
    crate::game_loop::character::inventory::give_item_carrying(
        world, client_id, looter, item_id, count, &src, sm,
    );
}

/// The owner and room checks are silent here: the cast condition has already
/// said why a sweep cannot happen.
pub(crate) fn apply_sweeper(world: &mut World, caster_oid: i32, target_oid: i32) {
    use data::model::npc::Npc;

    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
        || !npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }
    let spoiler = world
        .objects
        .get_component::<Npc>(&target_oid)
        .map_or(0, |n| n.spoiler_object_id);
    if !is_spoil_owner(world, caster_oid, spoiler) {
        return;
    }
    let pending: Vec<(i32, i64)> = world
        .objects
        .get_component::<Npc>(&target_oid)
        .and_then(|n| n.sweep_items.clone())
        .unwrap_or_default();
    if !sweep_fits(world, caster_oid, &pending) {
        return;
    }
    // The loot is taken atomically, so a second sweep gets nothing.
    let Some(items) = world
        .objects
        .get_component_mut::<Npc>(&target_oid)
        .and_then(|n| n.sweep_items.take())
    else {
        return;
    };
    hand_out_sweep(world, caster_oid, target_oid, items, true);
}

fn farmer_level(world: &World, caster_oid: i32, target_oid: i32) -> Option<i32> {
    let player = crate::game_loop::helpers::player(world, caster_oid)?;
    crate::game_loop::combat::is_npc_oid(target_oid).then_some(player.level)
}

/// The seed is spent here, before the roll; nothing else consumes it.
pub(crate) fn apply_sow(world: &mut World, caster_oid: i32, target_oid: i32) {
    use data::model::npc::Npc;
    use server_packets::sm_ids;

    let Some(player_level) = farmer_level(world, caster_oid, target_oid) else {
        return;
    };
    let Some((seed_id, seeder, is_seeded, can_be_sown, target_level, skill_ids)) = world
        .objects
        .get_component::<Npc>(&target_oid)
        .and_then(|npc| {
            let state = (npc.seed_id, npc.seeder_object_id, npc.seeded);
            npc.template(&world.data).map(|t| {
                (
                    state.0,
                    state.1,
                    state.2,
                    t.can_be_sown,
                    t.level,
                    t.skill_list.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                )
            })
        })
    else {
        return;
    };
    let dead = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .is_none_or(|v| v.dead);
    if dead || !can_be_sown || is_seeded || seed_id == 0 || seeder != caster_oid {
        return;
    }
    let Some((crop_id, seed_level, alternative)) = world
        .data
        .manor
        .seed_by_id(seed_id)
        .map(|s| (s.crop_id, s.level, s.alternative))
    else {
        return;
    };
    let client_id = crate::game_loop::helpers::client_for_player(world, caster_oid).unwrap_or(0);
    if crate::game_loop::character::inventory::count_of(world, caster_oid, seed_id) < 1
        || !crate::game_loop::character::inventory::take_items(
            world, client_id, caster_oid, seed_id, 1,
        )
    {
        return;
    }

    let sown = calc_sow_success(
        seed_level,
        alternative,
        player_level,
        target_level,
        world.roll(99),
    );
    if sown {
        send_to_player(
            world,
            caster_oid,
            server_packets::play_sound(server_packets::quest_sounds::ITEMGET),
        );
        let mut count: i64 = 1;
        for id in &skill_ids {
            if (4303..=4310).contains(id) {
                count *= i64::from(*id - 4301);
            }
        }
        let diff = target_level - seed_level - 5;
        if diff > 0 {
            count += i64::from(diff);
        }
        let harvest_count = count * i64::from(world.cfg.rates.rate_drop_manor);
        if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
            npc.seeded = true;
            npc.harvest_item = Some((crop_id, harvest_count));
        }
    }

    let sm_id = if sown {
        sm_ids::THE_SEED_WAS_SUCCESSFULLY_SOWN
    } else {
        sm_ids::THE_SEED_WAS_NOT_SOWN
    };
    match world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&caster_oid)
        .map(|p| p.0)
    {
        Some(party_id) => {
            let sm = server_packets::system_message_with(sm_id, &[]);
            crate::game_loop::party::broadcast_to_party(world, party_id, &sm, None);
        }
        None => send_sm(world, caster_oid, sm_id),
    }

    crate::game_loop::npc::ai::set_active_intention(world, target_oid);
}

pub(crate) fn calc_sow_success(
    seed_level: i32,
    alternative: bool,
    player_level: i32,
    target_level: i32,
    roll: i32,
) -> bool {
    let min = seed_level - 5;
    let max = seed_level + 5;
    let mut basic = if alternative { 20 } else { 90 };
    if target_level < min {
        basic -= 5 * (min - target_level);
    }
    if target_level > max {
        basic -= 5 * (target_level - max);
    }
    let diff = (player_level - target_level).abs();
    if diff > 5 {
        basic -= 5 * (diff - 5);
    }
    roll < basic.max(1)
}

pub(crate) fn apply_harvesting(world: &mut World, caster_oid: i32, target_oid: i32) {
    use data::model::npc::Npc;
    use server_packets::sm_ids;

    let Some(player_level) = farmer_level(world, caster_oid, target_oid) else {
        return;
    };
    let dead = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .is_some_and(|v| v.dead);
    if !dead {
        return;
    }
    let Some((seeder, is_seeded, target_level)) = world
        .objects
        .get_component::<Npc>(&target_oid)
        .and_then(|npc| {
            let state = (npc.seeder_object_id, npc.seeded);
            npc.template(&world.data)
                .map(|t| (state.0, state.1, t.level))
        })
    else {
        return;
    };
    if caster_oid != seeder {
        send_sm(world, caster_oid, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_HARVEST);
        return;
    }
    if !is_seeded {
        send_sm(
            world,
            caster_oid,
            sm_ids::THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN,
        );
        return;
    }
    if !calc_harvest_success(player_level, target_level, world.roll(99)) {
        send_sm(world, caster_oid, sm_ids::THE_HARVEST_HAS_FAILED);
        return;
    }
    let Some((crop_id, count)) = world
        .objects
        .get_component_mut::<Npc>(&target_oid)
        .and_then(|npc| npc.harvest_item.take())
    else {
        return;
    };
    grant_and_notify(world, caster_oid, &[(crop_id, count, 0)]);
    let Some(party_id) = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&caster_oid)
        .map(|p| p.0)
    else {
        return;
    };
    let name = crate::game_loop::helpers::player_name_or_empty(world, caster_oid);
    let sm = if count > 1 {
        server_packets::system_message_with(
            sm_ids::C1_HARVESTED_S3_S2_S,
            &[
                server_packets::SmParam::Text(name),
                server_packets::SmParam::ItemName(crop_id),
                server_packets::SmParam::Long(count),
            ],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::C1_HARVESTED_S2,
            &[
                server_packets::SmParam::Text(name),
                server_packets::SmParam::ItemName(crop_id),
            ],
        )
    };
    crate::game_loop::party::broadcast_to_party(world, party_id, &sm, Some(caster_oid));
}

pub(crate) fn calc_harvest_success(player_level: i32, target_level: i32, roll: i32) -> bool {
    let diff = (player_level - target_level).abs();
    let mut basic = 100;
    if diff > 5 {
        basic -= (diff - 5) * 5;
    }
    if basic < 1 {
        basic = 1;
    }
    roll < basic
}

/// Consumes only the caster's selected corpse, never a summon's. An NPC caster
/// holds no target, so the target check applies to players only.
pub(crate) fn apply_consume_body(world: &mut World, caster_oid: i32, target_oid: i32) {
    if !crate::game_loop::combat::is_npc_oid(target_oid)
        || crate::game_loop::servitor::owner_of(world, target_oid).is_some()
    {
        return;
    }
    if world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
        && crate::game_loop::combat::target::current(world, caster_oid) != Some(target_oid)
    {
        return;
    }
    if world
        .objects
        .get_component::<Vitals>(&target_oid)
        .is_none_or(|v| !v.dead)
    {
        return;
    }
    crate::game_loop::npc::death::handle_npc_decay(world, target_oid);
}
