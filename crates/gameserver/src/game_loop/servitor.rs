mod ai;
mod death;
pub(crate) mod evolve;
mod exp;
mod feeding;
mod lifetime;
pub(crate) mod pet;
mod pet_items;
pub(crate) mod pet_name;
mod restore;
mod shots;
mod stats;
pub(crate) mod tamed_beast;

use crate::game_loop::combat::pvp::flag_of;
use crate::game_loop::helpers::restore_hp_mp;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
pub(crate) use ai::{
    all_servitors_defend, avoid_attack, defend_owner, drop_orders, handle_pet_action,
    handle_servitor_action, on_owner_death, servitor_follow_tick, set_immobilized_follow,
    summon_attack, summon_avoid_run, summon_cast_intention, summon_cast_think, summon_follows,
    summon_idle, summon_stop, summon_use_magic,
};
#[cfg(test)]
pub(crate) use ai::{summon_attack_order, summon_toggle_follow, use_servitor_skill};
use commons::network::PacketWriter;
use commons::number::ToNumber;
use data::model::components::space::{Collision, Position};
use data::model::components::stats::{CombatStats, Speeds, Vitals};
use data::model::components::summons::ServitorOf;
pub(crate) use death::{
    hand_hate_to_owner, pet_decay, pet_do_die, pet_restore_exp, store_effects_on_death,
};
pub(crate) use exp::{
    add_pet_exp, admin_add_pet_level, admin_add_servitor_level, servitor_exp, set_pet_level,
    split_exp_with_pet, sync_collar_enchant, sync_pet_level_with_owner,
};
#[cfg(test)]
pub(crate) use feeding::apply_feed;
use feeding::npc_template_id;
pub(crate) use feeding::{
    handle_feed_tick, handle_get_item_from_pet, handle_give_item_to_pet, handle_pet_use_item,
    is_hungry, is_uncontrollable, send_pet_item_list, start_feed,
};
use lifetime::notify_owner;
pub(crate) use lifetime::{
    broadcast_summon_info, handle_life_tick, on_owner_leave_world, summon_info_packet,
};
use network::server_packets;
pub(crate) use pet::{
    active_pet_collar, equip_pet_item, handle_request_pet_get_item, pet_of, pet_pickup_think,
    summon_pet, sync_pet_row,
};
pub(crate) use restore::{restore_pet_on_login, restore_servitor_on_login, sync_summon_row};
pub(crate) use shots::{
    blessed_spiritshot_charged, charge_blessed_spiritshot, is_blessed_beast_spiritshot,
    recharge_shots, recharge_spiritshots, shots_per_hit, uncharge_soulshot, uncharge_spiritshot,
};
pub(crate) use stats::{ability_change_pump, recalculate_pet_stats, recompute_servitors};

const LIFE_TICK_SECS: u64 = 5;

/// Seconds between item payments; a siege weapon pays every 60.
const CONSUME_INTERVAL_SECS: u64 = 240;
const SIEGE_WEAPON_CONSUME_INTERVAL_SECS: u64 = 60;

fn consume_interval_secs(world: &World, npc_id: i32) -> u64 {
    let siege_weapon = world
        .data
        .npc_data
        .get(npc_id)
        .and_then(|t| t.race)
        .is_some_and(|r| r == data::enums::Race::SiegeWeapon as i32);
    if siege_weapon {
        SIEGE_WEAPON_CONSUME_INTERVAL_SECS
    } else {
        CONSUME_INTERVAL_SECS
    }
}

const SPAWN_OFFSET: i32 = 100;

const LEASH_DISTANCE: f64 = 2000.0;

/// The Sin Eater's display id: it alone is summoned at its owner's level, not
/// its template level.
const SIN_EATER_DISPLAY_ID: i32 = 12564;

pub(crate) fn broadcast_team_to_summons(world: &mut World, owner_oid: i32) {
    let mut summons: Vec<i32> = pet_of(world, owner_oid).into_iter().collect();
    summons.extend(servitors_of(world, owner_oid));
    for summon in summons {
        send_pet_info(world, owner_oid, summon, PetInfoKind::Default);
        broadcast_summon_info(world, summon, false);
    }
}

pub(crate) fn summons_of(world: &World, owner_oid: i32) -> Vec<i32> {
    let mut all = servitors_of(world, owner_oid);
    all.extend(pet_of(world, owner_oid));
    all
}

pub(crate) fn servitors_of(world: &World, owner_oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<data::model::components::summons::SummonRef>(&owner_oid)
        .map_or_default(|r| {
            r.servitors
                .iter()
                .copied()
                .filter(|oid| world.objects.has_component::<data::model::npc::Npc>(oid))
                .collect()
        })
}

pub(crate) fn first_servitor(world: &World, owner_oid: i32) -> Option<i32> {
    servitors_of(world, owner_oid).first().copied()
}

pub(crate) fn owner_of(world: &World, servitor_oid: i32) -> Option<i32> {
    let servitor = world.comp_opt::<ServitorOf>(servitor_oid);
    servitor.map(|s| s.owner_object_id)
}

/// Unsummons any servitors already out, so a re-cast swaps rather than stacks
/// (`summon_multi` does not).
#[allow(clippy::too_many_arguments)]
pub(crate) fn summon_servitor(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    reference_skill: i32,
    life_time: i32,
    consume_item_id: i32,
    consume_item_count: i64,
) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::Player>(&owner_oid)?;
    for servitor in servitors_of(world, owner_oid) {
        unsummon(world, servitor);
    }
    spawn_servitor(
        world,
        owner_oid,
        npc_id,
        reference_skill,
        life_time,
        (consume_item_id, consume_item_count),
        0,
    )
}

pub(crate) fn summon_multi(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    reference_skill: i32,
    life_time: i32,
    consume_item: (i32, i64),
    summon_points: i32,
) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::Player>(&owner_oid)?;
    if summon_points_used(world, owner_oid) + summon_points > max_summon_points(world, owner_oid) {
        return None;
    }
    spawn_servitor(
        world,
        owner_oid,
        npc_id,
        reference_skill,
        life_time,
        consume_item,
        summon_points,
    )
}

pub(crate) fn summon_points_used(world: &World, owner_oid: i32) -> i32 {
    servitors_of(world, owner_oid)
        .iter()
        .filter_map(|oid| world.objects.get_component::<ServitorOf>(oid))
        .map(|l| l.summon_points)
        .sum()
}

pub(crate) fn max_summon_points(world: &World, owner_oid: i32) -> i32 {
    crate::game_loop::helpers::stat_value(
        world,
        owner_oid,
        data::model::stats::Stat::MaxSummonPoints,
        0.0,
    )
    .to_i32()
}

fn spawn_servitor(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    reference_skill: i32,
    life_time: i32,
    (consume_item_id, consume_item_count): (i32, i64),
    summon_points: i32,
) -> Option<i32> {
    let pos = maybe_position(world, owner_oid)?;
    let (tx, ty) = (
        pos.x + world.roll(SPAWN_OFFSET * 2 + 1) - SPAWN_OFFSET,
        pos.y + world.roll(SPAWN_OFFSET * 2 + 1) - SPAWN_OFFSET,
    );
    let (x, y, z) = world
        .geo_of(owner_oid)
        .get_valid_location(pos.x, pos.y, pos.z, tx, ty, pos.z);
    let servitor_oid =
        crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, pos.heading)?;

    // A `life_time` of 0 or less never expires.
    let expires_at_tick = if life_time > 0 {
        world.tick + life_time.to_u64() * TICKS_PER_SECOND
    } else {
        u64::MAX
    };
    // Copied before the owner link goes on: the summon is in nobody's view yet,
    // so no info packet rides on each buff.
    copy_owner_buffs(world, owner_oid, servitor_oid);
    world.set_summon_owner(
        servitor_oid,
        ServitorOf {
            owner_object_id: owner_oid,
            reference_skill,
            expires_at_tick,
            life_time_secs: life_time,
            following: true,
            defending: false,
            consume_item_id,
            consume_item_count,
            // The first payment falls one life tick early (235 s, 55 s for a
            // siege weapon).
            next_consume_tick: if consume_item_id > 0 {
                world.tick
                    + (consume_interval_secs(world, npc_id) - LIFE_TICK_SECS) * TICKS_PER_SECOND
            } else {
                u64::MAX
            },
            summon_points,
        },
    );
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, servitor_oid);
    restore_hp_mp(world, servitor_oid);
    add_servitor_link(world, owner_oid, servitor_oid);
    restore::restore_effects(world, servitor_oid);
    if let Some(sp) = world.objects.get_component_mut::<Speeds>(&servitor_oid) {
        sp.running = true;
    }
    world.scheduler.schedule(
        world.tick,
        crate::game_loop::scheduler::ScheduledTask::ServitorLifeTick { servitor_oid },
    );
    send_pet_info(world, owner_oid, servitor_oid, PetInfoKind::Summoned);
    broadcast_summon_info(world, servitor_oid, true);
    send_spawn_relations(world, owner_oid, servitor_oid);
    crate::game_loop::quests::dispatch::notify_summon_spawn(world, owner_oid, servitor_oid, npc_id);
    Some(servitor_oid)
}

/// Toggles are skipped: their upkeep runs on the caster's own tick chain, which
/// a servitor does not run.
fn copy_owner_buffs(world: &mut World, owner_oid: i32, servitor_oid: i32) {
    use data::model::skill::target::OperateType;
    let buffs: Vec<(i32, i32, u64)> = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&owner_oid)
        .map_or_default(|b| {
            b.0.iter()
                .filter(|b| !b.passive)
                .map(|b| (b.skill_id, b.skill_level, b.expires_at_tick))
                .collect()
        });
    for (skill_id, skill_level, expires_at_tick) in buffs {
        let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, skill_level)
        else {
            continue;
        };
        if skill.is_bad()
            || skill.abnormal_type == "TRANSFORM"
            || skill.abnormal_type == "CHANGEBODY"
            || !skill.shared_with_summon
            || matches!(
                skill.operate_type,
                OperateType::Passive | OperateType::Toggle
            )
        {
            continue;
        }
        let remaining = crate::game_loop::net::buff_secs_left(expires_at_tick, world.tick);
        if remaining <= 0 {
            continue;
        }
        crate::game_loop::skills::effects::apply_continuous_effects(
            world,
            owner_oid,
            servitor_oid,
            &skill,
            Some(remaining),
        );
    }
}

pub(crate) fn send_spawn_relations(world: &World, owner_oid: i32, summon_oid: i32) {
    use data::model::components::space::RegionCell;
    let Some(owner) = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
    else {
        return;
    };
    let reputation = owner.reputation;
    let pvp_flag = flag_of(world, owner_oid);
    send_to_player(
        world,
        owner_oid,
        server_packets::relation_changed(
            summon_oid,
            crate::game_loop::character::player_info::relation_to(world, owner_oid, owner_oid),
            false,
            reputation,
            pvp_flag,
        ),
    );
    if let Some(region) = world
        .objects
        .get_component::<RegionCell>(&owner_oid)
        .map(|r| r.0)
    {
        let instance = crate::game_loop::helpers::instance_of(world, owner_oid);
        for cs in world.clients.values() {
            let crate::game_loop::session::ClientSession::InGame(session) = cs else {
                continue;
            };
            let viewer = session.player_object_id();
            if viewer == owner_oid
                || crate::game_loop::helpers::instance_of(world, viewer) != instance
                || !world
                    .objects
                    .get_component::<RegionCell>(&viewer)
                    .is_some_and(|vr| data::model::region::regions_adjacent(region, vr.0))
            {
                continue;
            }
            cs.send(server_packets::relation_changed(
                summon_oid,
                crate::game_loop::character::player_info::relation_to(world, owner_oid, viewer),
                crate::game_loop::combat::pvp::is_player_auto_attackable(world, viewer, owner_oid),
                reputation,
                pvp_flag,
            ));
        }
    }
    if let Some(party_id) = crate::game_loop::party::command_channel::party_id_of(world, owner_oid)
        && let Some(pkt) = party_pet_window(world, owner_oid, summon_oid, true)
    {
        crate::game_loop::party::broadcast_to_party(world, party_id, &pkt, Some(owner_oid));
    }
}

fn party_pet_window(world: &World, owner_oid: i32, summon_oid: i32, add: bool) -> Option<Vec<u8>> {
    let display_id = world
        .objects
        .get_component::<data::model::npc::Npc>(&summon_oid)?
        .template(&world.data)?
        .display_id;
    let v = world.objects.get_component::<Vitals>(&summon_oid)?;
    let summon_type = summon_type(world, summon_oid);
    Some(server_packets::ex_party_pet_window(
        add,
        summon_oid,
        display_id,
        summon_type,
        owner_oid,
        v,
    ))
}

/// Summon type on the wire: servitor 1, pet 2. `PartySpelled` alone uses the
/// reverse.
pub(crate) fn summon_type(world: &World, summon_oid: i32) -> u8 {
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid)
    {
        2
    } else {
        1
    }
}

pub(crate) fn unsummon(world: &mut World, summon_oid: i32) -> Option<i32> {
    let owner_oid = world
        .objects
        .get_component::<ServitorOf>(&summon_oid)?
        .owner_object_id;
    restore::store_effects(world, summon_oid, true);
    remove_summon_link(world, owner_oid, summon_oid);
    let summon_type = summon_type(world, summon_oid);
    send_to_player(
        world,
        owner_oid,
        server_packets::pet_delete(i32::from(summon_type), summon_oid),
    );
    if let Some(party_id) = crate::game_loop::party::command_channel::party_id_of(world, owner_oid)
    {
        crate::game_loop::party::broadcast_to_party(
            world,
            party_id,
            &server_packets::ex_party_pet_window_delete(summon_oid, summon_type, owner_oid),
            Some(owner_oid),
        );
    }
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid)
        && world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner_oid)
            .is_some_and(|inv| !inv.0.items().is_empty())
    {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            owner_oid,
            server_packets::sm_ids::THERE_ARE_ITEMS_IN_YOUR_PET_INVENTORY_RENDERING_YOU_UNABLE_TO_SELL_TRADE_DROP_PET_SUMMONING_ITEMS_PLEASE_EMPTY_YOUR_PET_INVENTORY,
        );
    }
    world
        .objects
        .remove_component::<data::model::components::summons::SummonCastOrder>(&summon_oid);
    let region = world
        .objects
        .get_component::<data::model::components::space::RegionCell>(&summon_oid)?
        .0;
    crate::game_loop::npc::death::despawn_npc(world, summon_oid, region);
    shots::disable_beast_auto_shots(world, owner_oid);
    Some(summon_oid)
}

pub(crate) fn on_owner_teleported(world: &mut World, owner_oid: i32) {
    let Some(pos) = maybe_position(world, owner_oid) else {
        return;
    };
    for summon in pet_of(world, owner_oid)
        .into_iter()
        .chain(servitors_of(world, owner_oid))
    {
        teleport_summon(world, owner_oid, summon, (pos.x, pos.y, pos.z), 0);
        ai::follow_after_teleport(world, summon);
        send_pet_info(world, owner_oid, summon, PetInfoKind::Teleported);
    }
}

pub(crate) fn on_owner_revived(world: &mut World, owner_oid: i32) {
    if !crate::game_loop::space::zones::in_zone(world, owner_oid, data::zone_data::ZoneKind::Peace)
    {
        return;
    }
    let Some(pos) = maybe_position(world, owner_oid) else {
        return;
    };
    let pet = pet_of(world, owner_oid);
    let servitors: Vec<i32> = servitors_of(world, owner_oid)
        .into_iter()
        .filter(|&s| crate::game_loop::combat::pvp::active_siege_residence(world, s).is_none())
        .collect();
    for summon in pet.into_iter().chain(servitors) {
        let spot = crate::game_loop::combat::death::restart::scattered_spot(
            world,
            summon,
            (pos.x, pos.y, pos.z),
            false,
        );
        teleport_summon(world, owner_oid, summon, spot, 0);
    }
}

pub(crate) fn teleport_summon_to(
    world: &mut World,
    summon_oid: i32,
    spot: (i32, i32, i32),
    heading: i32,
) {
    let Some(owner_oid) = owner_of(world, summon_oid) else {
        return;
    };
    send_to_player(world, owner_oid, server_packets::action_failed());
    send_to_player(world, owner_oid, server_packets::action_failed_bar(1));
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, summon_oid);
    crate::game_loop::combat::target::set_ref(world, summon_oid, None);
    ai::set_active(world, summon_oid);
    teleport_summon(world, owner_oid, summon_oid, spot, heading);
}

/// A `heading` of 0 keeps the summon's own.
fn teleport_summon(
    world: &mut World,
    owner_oid: i32,
    summon_oid: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) {
    let Some(own_heading) = world
        .objects
        .get_component::<Position>(&summon_oid)
        .map(|p| p.heading)
    else {
        return;
    };
    let heading = if heading != 0 { heading } else { own_heading };
    let instance = crate::game_loop::helpers::instance_of(world, owner_oid);
    if instance != crate::game_loop::helpers::instance_of(world, summon_oid) {
        if instance == 0 {
            world
                .objects
                .remove_component::<data::model::components::space::InstanceId>(&summon_oid);
        } else {
            world.objects.add_components(
                &summon_oid,
                data::model::components::space::InstanceId(instance),
            );
        }
    }
    crate::game_loop::npc::relocate_npc(world, summon_oid, x, y, z, heading);
    send_to_player(
        world,
        owner_oid,
        server_packets::teleport_to_location(summon_oid, x, y, z, heading),
    );
}

/// The `value` byte of `PetSummonInfo`: 0 = teleported, 1 = default, 2 =
/// summoned.
#[derive(Clone, Copy)]
pub(crate) enum PetInfoKind {
    Summoned,
    Default,
    Teleported,
}

pub(crate) fn send_info_to_owner(world: &World, owner_oid: i32, summon_oid: i32) {
    let kind = if crate::game_loop::helpers::is_dead(world, summon_oid) {
        PetInfoKind::Teleported
    } else {
        PetInfoKind::Default
    };
    let info = build_pet_info(world, owner_oid, summon_oid, kind);
    crate::game_loop::helpers::send_any_to_player(world, owner_oid, info);
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid)
    {
        send_pet_item_list(world, owner_oid);
    }
}

pub(crate) fn recalculate_summon_stats(world: &mut World, summon_oid: i32) {
    if world.has::<data::model::components::summons::PetOf>(summon_oid) {
        recalculate_pet_stats(world, summon_oid);
    } else {
        crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, summon_oid);
    }
}

pub(crate) fn show_summon(world: &mut World, owner_oid: i32, summon_oid: i32) {
    send_pet_info(world, owner_oid, summon_oid, PetInfoKind::Default);
    broadcast_summon_info(world, summon_oid, false);
}

pub(crate) fn send_pet_info(world: &World, owner_oid: i32, servitor_oid: i32, kind: PetInfoKind) {
    let Some(pkt) = build_pet_info(world, owner_oid, servitor_oid, kind) else {
        return;
    };
    send_to_player(world, owner_oid, pkt);
    if let Some(view) = pet_status_view(world, owner_oid, servitor_oid) {
        send_to_player(world, owner_oid, server_packets::pet_status_update(&view));
    }
    if let Some(party_id) = crate::game_loop::party::command_channel::party_id_of(world, owner_oid)
        && let Some(pkt) = party_pet_window(world, owner_oid, servitor_oid, false)
    {
        crate::game_loop::party::broadcast_to_party(world, party_id, &pkt, Some(owner_oid));
    }
}

/// Food bar for a pet; remaining and total lifetime in milliseconds for a
/// servitor, -1/-1 with no lifetime.
fn fed_pair(
    world: &World,
    servitor: &ServitorOf,
    pet: Option<data::model::components::summons::PetOf>,
) -> (i32, i32) {
    match pet {
        Some(p) => (p.fed, p.max_fed),
        None if servitor.life_time_secs > 0 => (
            remaining_life_ms(world, servitor),
            servitor.life_time_secs.saturating_mul(1000),
        ),
        None => (-1, -1),
    }
}

pub(super) fn remaining_life_ms(world: &World, servitor: &ServitorOf) -> i32 {
    let ticks = servitor.expires_at_tick.saturating_sub(world.tick);
    (ticks.saturating_mul(1000) / TICKS_PER_SECOND).to_i32()
}

/// Both are 0 at the top pet levels.
fn exp_bar_ends(world: &World, template_id: i32, is_pet: bool, level: i32) -> (i64, i64) {
    let max_pet_level = i32::from(world.data.experience.max_pet_level);
    let exp_for = |lvl: i32| {
        if is_pet {
            world
                .data
                .pet_data
                .get(template_id)
                .map_or(0, |t| t.exp_for_level(lvl))
        } else {
            world.data.experience.exp_for_level(lvl)
        }
    };
    let this_level = if level >= max_pet_level {
        0
    } else {
        exp_for(level)
    };
    let next_level = if level >= max_pet_level - 1 {
        0
    } else {
        exp_for(level + 1)
    };
    (this_level, next_level)
}

struct SummonParts<'a> {
    template: &'a data::npc_data::NpcTemplate,
    pos: &'a Position,
    vitals: &'a Vitals,
    servitor: &'a ServitorOf,
    pet: Option<data::model::components::summons::PetOf>,
}

fn summon_parts(world: &World, servitor_oid: i32) -> Option<SummonParts<'_>> {
    let npc: &data::model::npc::Npc = world.comp_opt(servitor_oid)?;
    Some(SummonParts {
        template: npc.template(&world.data)?,
        pos: world.comp_opt(servitor_oid)?,
        vitals: world.comp_opt(servitor_oid)?,
        servitor: world.comp_opt(servitor_oid)?,
        pet: world.comp_opt(servitor_oid).copied(),
    })
}

fn pet_status_view(
    world: &World,
    owner_oid: i32,
    servitor_oid: i32,
) -> Option<server_packets::PetStatusView> {
    let SummonParts {
        template,
        pos,
        vitals,
        servitor,
        pet,
    } = summon_parts(world, servitor_oid)?;
    let title = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| p.name.clone())?;
    let (cur_fed, max_fed) = fed_pair(world, servitor, pet);
    let (level, exp) = pet.map_or_else(
        || {
            (
                template.level,
                servitor_exp(world, servitor_oid, template.level),
            )
        },
        |p| (p.level, p.exp),
    );
    let (exp_this_level, exp_next_level) = exp_bar_ends(world, template.id, pet.is_some(), level);
    Some(server_packets::PetStatusView {
        summon_type: i32::from(summon_type(world, servitor_oid)),
        object_id: servitor_oid,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        title,
        cur_fed,
        max_fed,
        cur_hp: vitals.cur_hp.to_i32(),
        max_hp: vitals.max_hp,
        cur_mp: vitals.cur_mp.to_i32(),
        max_mp: vitals.max_mp,
        level,
        exp,
        exp_this_level,
        exp_next_level,
    })
}

fn build_pet_info(
    world: &World,
    owner_oid: i32,
    servitor_oid: i32,
    kind: PetInfoKind,
) -> Option<Vec<u8>> {
    let SummonParts {
        template,
        pos,
        vitals,
        servitor,
        pet,
    } = summon_parts(world, servitor_oid)?;
    let cs = world.objects.get_component::<CombatStats>(&servitor_oid)?;
    let speeds = world.objects.get_component::<Speeds>(&servitor_oid)?;
    let collision = world.objects.get_component::<Collision>(&servitor_oid)?;
    let (owner_name, owner_reputation, owner_team) = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| (p.name.clone(), p.reputation, p.team))?;

    // Wire speeds are divided by the move multiplier; the client multiplies
    // them back.
    let mult = speeds.client_move_multiplier();
    let [run, walk, swim_run, swim_walk] = speeds.client_speed_fields();

    let (cur_fed, max_fed) = fed_pair(world, servitor, pet);
    let (weapon, armor) = match pet {
        Some(_) => world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner_oid)
            .map_or((0, 0), |pi| {
                (
                    pi.0.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand),
                    pi.0.paperdoll_item_id(data::model::inventory::PaperdollSlot::Chest),
                )
            }),
        None => (0, 0),
    };

    let mut w = PacketWriter::new();
    w.write_u8(server_packets::opcodes::PET_INFO);
    w.write_u8(summon_type(world, servitor_oid));
    w.write_i32(servitor_oid);
    w.write_i32(template.display_id + 1_000_000);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(pos.heading);
    w.write_i32(cs.m_atk_spd);
    w.write_i32(cs.p_atk_spd);
    for v in [run, walk, swim_run, swim_walk, 0, 0, 0, 0] {
        w.write_i16(v); // run/walk, swim run/walk, fly-ground run/walk, fly run/walk
    }
    w.write_f64(mult);
    w.write_f64(attack_speed_multiplier(world, servitor_oid, template));
    w.write_f64(collision.radius);
    w.write_f64(collision.height);
    w.write_i32(weapon);
    w.write_i32(armor);
    w.write_i32(0); // left hand weapon
    w.write_u8(match kind {
        PetInfoKind::Summoned => 2,
        PetInfoKind::Default => 1,
        PetInfoKind::Teleported => 0,
    });
    w.write_i32(-1); // NPCString id
    // A pet sends its own name (empty until named); a servitor sends its
    // template's only when the template is server-side named.
    let pet_name = if pet.is_some() {
        crate::game_loop::servitor::pet::summon_pet_name(world, servitor_oid).unwrap_or_default()
    } else if template.server_side_name {
        template.name.clone()
    } else {
        String::new()
    };
    w.write_string(&pet_name);
    w.write_i32(-1); // NPCString id
    w.write_string(&owner_name); // the title slot carries the owner's name
    w.write_u8(flag_of(world, owner_oid));
    w.write_i32(owner_reputation);
    w.write_i32(cur_fed);
    w.write_i32(max_fed);
    w.write_i32(vitals.cur_hp.to_i32());
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_mp.to_i32());
    w.write_i32(vitals.max_mp);
    // The bar's start is the exp itself when that is below the level's. A
    // servitor's sp is 0.
    let (level, exp, sp) = pet.map_or_else(
        || {
            (
                template.level,
                servitor_exp(world, servitor_oid, template.level),
                0,
            )
        },
        |p| (p.level, p.exp, p.sp),
    );
    let (this_level, next_level) = exp_bar_ends(world, template.id, pet.is_some(), level);
    w.write_i64(sp);
    w.write_byte(level);
    w.write_i64(exp);
    w.write_i64(if this_level > exp { exp } else { this_level });
    w.write_i64(next_level);
    let (load, max_load) = match pet {
        Some(_) => (
            world
                .objects
                .get_component::<data::model::inventory::PetInventory>(&owner_oid)
                .map_or(0, |pi| {
                    data::model::inventory::total_load(&pi.0, &world.data)
                }),
            crate::game_loop::stats::weight::max_load(world, servitor_oid),
        ),
        None => (0, 0),
    };
    w.write_i32(load.to_i32());
    w.write_i32(max_load);
    w.write_i32(cs.p_atk.to_i32());
    w.write_i32(cs.p_def.to_i32());
    w.write_i32(cs.accuracy);
    w.write_i32(cs.evasion);
    w.write_i32(cs.crit_hit.to_i32());
    w.write_i32(cs.m_atk.to_i32());
    w.write_i32(cs.m_def.to_i32());
    w.write_i32(cs.magic_accuracy);
    w.write_i32(cs.magic_evasion);
    w.write_i32(cs.m_crit_hit.to_i32());
    w.write_i32(speeds.move_speed().to_i32());
    w.write_i32(cs.p_atk_spd);
    w.write_i32(cs.m_atk_spd);
    w.write_u8(0); // ride status
    w.write_u8(owner_team);
    w.write_byte(shots_per_hit(world, servitor_oid, true).to_i32());
    w.write_byte(shots_per_hit(world, servitor_oid, false).to_i32());
    w.write_i32(0);
    w.write_i32(0); // transformation id
    w.write_byte(summon_points_used(world, owner_oid));
    w.write_byte(max_summon_points(world, owner_oid));
    let aves = crate::game_loop::skills::abnormal::visual_effects(world, servitor_oid);
    w.write_i16(aves.len().to_i16());
    for id in aves {
        w.write_i16(id);
    }
    // Status mask: 0x01 betrayed (auto-attackable), 0x02 can be chatted with
    // (always), 0x04 running, 0x08 in attack stance, 0x10 dead, 0x20 mountable.
    let mut status = 0x02u8;
    if crate::game_loop::skills::abnormal::flags_of(world, servitor_oid)
        & data::model::skill::effect_flag::BETRAYED
        != 0
    {
        status |= 0x01;
    }
    if speeds.running {
        status |= 0x04;
    }
    if crate::game_loop::combat::has_attack_stance(world, servitor_oid) {
        status |= 0x08;
    }
    if vitals.dead {
        status |= 0x10;
    }
    if pet.is_some() && crate::game_loop::admin::mounts::mount_type_of(world, template.id).is_some()
    {
        status |= 0x20;
    }
    w.write_u8(status);
    Some(w.into_bytes())
}

fn attack_speed_multiplier(
    world: &World,
    summon_oid: i32,
    template: &data::npc_data::NpcTemplate,
) -> f64 {
    let buffs = stats::summon_buffs(world, summon_oid);
    data::model::npc_stats::npc_atk_spd_multiplier(&world.data, template, &buffs)
}

fn summon_ref_mut(
    world: &mut World,
    owner_oid: i32,
) -> Option<&mut data::model::components::summons::SummonRef> {
    if !world
        .objects
        .has_component::<data::model::components::summons::SummonRef>(&owner_oid)
    {
        world.objects.add_components(
            &owner_oid,
            data::model::components::summons::SummonRef::default(),
        );
    }
    world
        .objects
        .get_component_mut::<data::model::components::summons::SummonRef>(&owner_oid)
}

fn add_servitor_link(world: &mut World, owner_oid: i32, servitor_oid: i32) {
    let live = servitors_of(world, owner_oid);
    if let Some(r) = summon_ref_mut(world, owner_oid) {
        r.servitors = live;
        r.servitors.push(servitor_oid);
    }
}

pub(super) fn set_pet_link(world: &mut World, owner_oid: i32, pet: Option<i32>) {
    if let Some(r) = summon_ref_mut(world, owner_oid) {
        r.pet = pet;
    }
}

fn remove_summon_link(world: &mut World, owner_oid: i32, summon_oid: i32) {
    if let Some(r) = world
        .objects
        .get_component_mut::<data::model::components::summons::SummonRef>(&owner_oid)
    {
        r.servitors.retain(|&oid| oid != summon_oid);
        if r.pet == Some(summon_oid) {
            r.pet = None;
        }
    }
}
