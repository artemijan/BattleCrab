use crate::game_loop::time::TICKS_PER_SECOND;
use commons::number::ToNumber;

use crate::game_loop::world::World;
use data::model::components::combat::Casting;
use data::model::components::space::Movement;
use data::model::components::stats::{Speeds, Vitals};
use data::model::npc::{NpcAi, NpcIntention};
use network::server_packets;

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::spawn_scripts;
use crate::game_loop::space::position::region_cell_of;

pub(crate) const NPC_THINK_PERIOD: u64 = 10;

const NPC_BOW_RANGE: i32 = 850;

/// A 1-in-30 chance each think.
const RANDOM_WALK_RATE: i32 = 30;

const SOCIAL_THROTTLE_TICKS: u64 = 60;

/// A player's own region wakes at once, its neighbours after
/// `GridNeighborTurnOnTime`, and a region stays awake `GridNeighborTurnOffTime`
/// after the last player leaves. Fx-hashed because the set's order drives NPC
/// think and rng order.
pub(crate) fn refresh_active_regions(
    world: &mut World,
) -> rustc_hash::FxHashSet<data::model::region::RegionKey> {
    let cfg = &world.cfg.general;
    if cfg.grids_always_on {
        return world.npc_regions.keys().collect();
    }
    let now = world.tick;
    let turn_on = cfg.grid_neighbor_turn_on_secs.to_u64() * 10;
    let turn_off = cfg.grid_neighbor_turn_off_secs.to_u64() * 10;

    let player_cells: Vec<data::model::region::RegionKey> = world.occupied_player_cells().collect();
    for cell in player_cells {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let z = cell.2 + dz;
                    if !(0..data::model::region::REGIONS_Z).contains(&z) {
                        continue;
                    }
                    let key = (cell.0 + dx, cell.1 + dy, z);
                    let own = dx == 0 && dy == 0 && dz == 0;
                    let entry = world.region_activation.entry(key).or_insert(
                        crate::game_loop::world::RegionActivation {
                            activate_at: now + turn_on,
                            active_until: now,
                        },
                    );
                    if own {
                        entry.activate_at = entry.activate_at.min(now);
                    }
                    entry.active_until = now + turn_off;
                }
            }
        }
    }
    let gone_dark: Vec<data::model::region::RegionKey> = world
        .region_activation
        .iter()
        .filter(|(_, a)| a.active_until < now && a.activate_at <= a.active_until)
        .map(|(k, _)| *k)
        .collect();
    world.region_activation.retain(|_, a| a.active_until >= now);
    for cell in gone_dark {
        switch_ai_off(world, cell);
    }
    world
        .region_activation
        .iter()
        .filter(|(_, a)| now >= a.activate_at)
        .map(|(k, _)| *k)
        .collect()
}

fn switch_ai_off(world: &mut World, cell: data::model::region::RegionKey) {
    let npcs: Vec<i32> = world.npc_regions.get(&cell).cloned().unwrap_or_default();
    let drift = f64::from(world.cfg.npc.max_drift_range);
    for npc_oid in npcs {
        let Some((spawn, attackable)) = world
            .objects
            .get_component::<data::model::npc::Npc>(&npc_oid)
            .map(|n| (n.spawn_loc, n.attackable_ai(&world.data)))
        else {
            continue;
        };
        if !attackable
            || world
                .objects
                .get_component::<Vitals>(&npc_oid)
                .is_none_or(|v| v.dead)
        {
            continue;
        }
        hate::clear_target(world, npc_oid);
        crate::game_loop::combat::npc_client_stop_auto_attack(world, npc_oid);
        world.objects.remove_component::<Movement>(&npc_oid);
        crate::game_loop::skills::effects::expire_active_buffs(world, npc_oid);
        hate::clear_aggro(world, npc_oid);
        if let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc_oid)
            && f64::from(pos.x - spawn.0).hypot(f64::from(pos.y - spawn.1)) > drift
        {
            crate::game_loop::npc::relocate_npc(
                world,
                npc_oid,
                spawn.0,
                spawn.1,
                spawn.2,
                pos.heading,
            );
        }
        crate::game_loop::combat::abort_attack(world, npc_oid);
    }
}

pub(crate) fn npc_ai_tick(world: &mut World) {
    let active = refresh_active_regions(world);
    if active.is_empty() {
        return;
    }

    let candidates: Vec<i32> = active
        .iter()
        .filter_map(|region| world.npc_regions.get(region))
        .flatten()
        .copied()
        .collect();
    for npc_oid in candidates {
        let done = crate::game_loop::panic_guard::contain(
            world,
            || format!("npc_ai of npc {npc_oid}"),
            |world| {
                think(world, npc_oid);
                // The hate write-backs of this think must land before the next
                // NPC reads the lists.
                hate::settle_hate_write_backs(world);
                random_animation_think(world, npc_oid);
            },
        );
        if !done {
            // A think that panicked never took its own flag down.
            think::set_thinking(world, npc_oid, false);
        }
    }
}

pub(crate) fn on_random_animation(world: &mut World, npc_oid: i32, action_id: i32) {
    let now = world.tick;
    let throttled = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_none_or(|ai| now.saturating_sub(ai.last_social_tick) <= SOCIAL_THROTTLE_TICKS);
    if throttled {
        return;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.last_social_tick = now;
    }
    if let Some(region) = region_cell_of(world, npc_oid) {
        broadcast_near_region_in(
            world,
            region,
            instance_of(world, npc_oid),
            &server_packets::social_action(npc_oid, action_id),
        );
    }
}

pub(crate) fn animate_on_talk(world: &mut World, npc_oid: i32) {
    let Some(flag) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|npc| npc.random_animation(&world.data))
    else {
        return;
    };
    if world.cfg.npc.max_npc_animation > 0
        && spawn_scripts::random_animation_enabled(world, npc_oid, flag)
    {
        on_random_animation(world, npc_oid, world.draw(8));
    }
}

/// Draws from `world.rng`, not `world.roll`, so it does not disturb the
/// forced-roll queue of combat tests.
fn random_animation_think(world: &mut World, npc_oid: i32) {
    let Some(me) = world.objects.object(&npc_oid) else {
        return;
    };
    let Some(npc) = me.get::<data::model::npc::Npc>() else {
        return;
    };
    let attackable = npc.attackable(&world.data);
    let enabled = me
        .get::<spawn_scripts::SpawnActivity>()
        .map_or(npc.random_animation(&world.data), |a| a.random_animation);
    let (min_s, max_s) = if attackable {
        (
            world.cfg.npc.min_monster_animation,
            world.cfg.npc.max_monster_animation,
        )
    } else {
        (
            world.cfg.npc.min_npc_animation,
            world.cfg.npc.max_npc_animation,
        )
    };
    if !enabled || max_s <= 0 {
        return;
    }

    let now = world.tick;
    let Some(next) = me.get::<NpcAi>().and_then(|ai| ai.next_animation_tick) else {
        let delay = animation_delay_ticks(world, min_s, max_s);
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.next_animation_tick = Some(now + delay);
        }
        return;
    };
    if now <= next {
        return;
    }

    let idle = world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead)
        && !crate::game_loop::combat::has_attack_stance(world, npc_oid)
        && !world.objects.has_component::<Movement>(&npc_oid)
        && !crate::game_loop::skills::abnormal::is_blocked_from_actions(world, npc_oid);
    if idle {
        on_random_animation(world, npc_oid, world.draw_range(2, 3));
    }
    let delay = animation_delay_ticks(world, min_s, max_s);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.next_animation_tick = Some(now + delay);
    }
}

fn animation_delay_ticks(world: &mut World, min_s: i32, max_s: i32) -> u64 {
    let secs = world.draw_range(min_s.max(0), max_s.max(min_s).max(0));
    secs.to_u64() * TICKS_PER_SECOND
}

pub(crate) fn on_npc_attack_ready(world: &mut World, npc_oid: i32) {
    think(world, npc_oid);
}

pub(crate) fn on_npc_attacked_think(world: &mut World, npc_oid: i32) {
    if !region_active(world, npc_oid) {
        return;
    }
    think(world, npc_oid);
}

pub(crate) fn on_npc_arrived_revalidate(world: &mut World, npc_oid: i32) {
    if !world.objects.has_component::<Movement>(&npc_oid) || !region_active(world, npc_oid) {
        return;
    }
    think(world, npc_oid);
}

/// Nothing happens while casting, and a route with a point left just goes on.
/// `true` when the arrival ran to its end: the caller then sends
/// `ON_NPC_MOVE_FINISHED`.
pub(crate) fn on_npc_action_arrived(world: &mut World, npc_oid: i32) -> bool {
    if world.objects.has_component::<Casting>(&npc_oid) {
        return false;
    }
    crate::game_loop::space::zones::revalidate_npc_zone(world, npc_oid, true);
    if move_to_next_route_point(world, npc_oid) {
        return false;
    }
    crate::game_loop::space::position::client_stopped_moving(world, npc_oid);
    let thinking = match world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        Some(ai) => {
            if ai.intention == NpcIntention::MoveTo {
                ai.intention = NpcIntention::Active;
            }
            ai.thinking
        }
        None => return true,
    };
    if !thinking && region_active(world, npc_oid) {
        think(world, npc_oid);
    }
    true
}

/// `ON_NPC_MOVE_FINISHED` is queued, as the move may have been issued from
/// inside a script handler.
pub(crate) fn on_npc_arrived_in_place(world: &mut World, npc_oid: i32) {
    if on_npc_action_arrived(world, npc_oid) {
        world.scheduler.schedule(
            world.tick,
            crate::game_loop::scheduler::ScheduledTask::NpcMoveFinished { object_id: npc_oid },
        );
    }
}

fn move_to_next_route_point(world: &mut World, npc_oid: i32) -> bool {
    let on_route = world
        .objects
        .get_component::<Movement>(&npc_oid)
        .map(Movement::has_next_point);
    let Some(on_route) = on_route else {
        return false;
    };
    let speed = world
        .objects
        .get_component::<Speeds>(&npc_oid)
        .map_or(0.0, Speeds::move_speed);
    let now = world.tick;
    let advanced = on_route
        && !crate::game_loop::skills::abnormal::is_movement_disabled(world, npc_oid)
        && world
            .objects
            .get_many_mut::<(&mut Movement, &mut data::model::components::space::Position)>(
                &npc_oid,
            )
            .is_some_and(|(mut m, mut pos)| {
                data::model::movement::advance_route(&mut m.0, &mut pos, speed, now)
            });
    if !advanced {
        world.objects.remove_component::<Movement>(&npc_oid);
        return false;
    }
    crate::game_loop::space::visibility::announce_route_point(world, npc_oid);
    true
}

pub(crate) fn region_active(world: &World, npc_oid: i32) -> bool {
    let Some(region) = region_cell_of(world, npc_oid) else {
        return false;
    };
    world.in_game_players_visible_from(region).next().is_some()
}

pub(crate) mod faction;
pub(crate) mod follow;
pub(crate) mod friendly;
pub(crate) mod hate;
mod intentions;
pub(crate) mod movement;
pub(crate) mod perception;
pub(super) mod tactics;
mod think;

use crate::game_loop::net::broadcast::broadcast_near_region_in;
pub(crate) use faction::faction_call_on_kill;
#[cfg(test)]
pub(crate) use faction::on_faction_call_script;
use hate::{check_hate, get_hating};
pub(crate) use hate::{clear_aggro, go_calm, on_forget_object, stop_npc};
pub(crate) use intentions::{
    force_attack_target, set_active_intention, set_attack_intention, set_move_to_intention,
};
pub(crate) use movement::move_npc_to;
use movement::{chase, npc_leash_return_home};
pub(crate) use perception::notices_target;
use perception::{
    check_target, guard_aggro_scan, players_in_range_los, set_hate_for, summons_in_range_los,
    target_reconsider, target_reconsider_random,
};
use tactics::{
    ai_type_of, archer_backs_off, movement_disabled, raid_target_chaos, shuffle_off_a_stacked_mob,
};
pub(crate) use think::seed_attack;
use think::think;

/// Faction calls and minion assists set the intention directly, so they must
/// call this or the recruit chases at walk speed.
pub(crate) fn set_running(world: &mut World, npc_oid: i32) {
    set_gait(world, npc_oid, true);
}

fn set_gait(world: &mut World, npc_oid: i32, running: bool) {
    let run_spd = match world.objects.get_component_mut::<Speeds>(&npc_oid) {
        Some(speeds) if speeds.running != running => {
            speeds.running = running;
            speeds.run_spd
        }
        _ => return,
    };
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    if run_spd != 0.0 {
        broadcast_near_region_in(
            world,
            region,
            instance_of(world, npc_oid),
            &server_packets::change_move_type(npc_oid, running),
        );
    }
    if crate::game_loop::servitor::owner_of(world, npc_oid).is_none() {
        crate::game_loop::npc::introduce_npc(world, npc_oid);
    }
}

pub(crate) fn set_active(world: &mut World, npc_oid: i32) {
    if stand_down(world, npc_oid) {
        set_walking(world, npc_oid);
    }
}

/// [`set_active`], but a fake player keeps running.
pub(crate) fn set_active_unless_fake(world: &mut World, npc_oid: i32) {
    if stand_down(world, npc_oid) && !crate::game_loop::npc::fake_player::is_fake(world, npc_oid) {
        set_walking(world, npc_oid);
    }
}

fn stand_down(world: &mut World, npc_oid: i32) -> bool {
    follow::stop_follow(world, npc_oid);
    let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) else {
        return false;
    };
    ai.intention = NpcIntention::Active;
    crate::game_loop::combat::npc_client_stop_auto_attack(world, npc_oid);
    true
}

pub(crate) fn set_walking(world: &mut World, npc_oid: i32) {
    set_gait(world, npc_oid, false);
}
