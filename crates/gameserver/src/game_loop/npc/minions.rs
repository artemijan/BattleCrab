//! An ordinary leader's minions outlive it; only a raid leader (or
//! `ForceDeleteMinions`) takes its escort with it.

use crate::game_loop;
use crate::game_loop::helpers::{is_alike_dead, is_dead};
use crate::game_loop::npc::ai::set_attack_intention;
use crate::game_loop::npc::is_raid_npc;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::npc::npc_template;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::Vitals;
use data::model::npc;
use data::model::ticks::ms_to_ticks;

const SPAWN_OFFSET: i32 = 200;

/// Only the default "Privates" group spawns here; named groups are chosen by
/// scripts. Returns how many were placed.
pub(crate) fn spawn_minions(world: &mut World, master_oid: i32) -> usize {
    if !npc_template(world, master_oid)
        .is_some_and(|t| t.is_monster() && !t.ai_params.contains_key("SummonPrivateRate"))
    {
        return 0;
    }
    spawn_minion_group(world, master_oid, "Privates")
}

pub(crate) fn spawn_minion_group(world: &mut World, master_oid: i32, group: &str) -> usize {
    if is_dead(world, master_oid) {
        return 0;
    }
    let Some(master_npc_id) = npc_id_of(world, master_oid) else {
        return 0;
    };
    let Some(entries) = world.data.npc_data.get(master_npc_id).map(|t| {
        t.minions
            .iter()
            .filter(|m| m.group == group)
            .cloned()
            .collect::<Vec<_>>()
    }) else {
        return 0;
    };
    if entries.is_empty() {
        return 0;
    }

    let wanted = entries.iter().map(|m| (m.npc_id, m.count));
    fill_escort(world, master_oid, wanted)
}

fn fill_escort(
    world: &mut World,
    master_oid: i32,
    wanted: impl Iterator<Item = (i32, i32)>,
) -> usize {
    let mut placed = 0;
    for (npc_id, count) in wanted {
        let alive = count_alive_minions(world, master_oid, npc_id);
        for _ in alive..count.max(0) {
            if spawn_one_minion(world, master_oid, npc_id) {
                placed += 1;
            }
        }
    }
    world.minions_placed += placed;
    placed
}

/// Ignores the `<minions>` count cap.
pub(crate) fn add_minion(world: &mut World, master_oid: i32, npc_id: i32) -> bool {
    if is_dead(world, master_oid) {
        return false;
    }
    let placed = spawn_one_minion(world, master_oid, npc_id);
    world.minions_placed += usize::from(placed);
    placed
}

pub(crate) fn count_spawned_minions(world: &World, master_oid: i32) -> usize {
    live_pack(world, master_oid).len()
}

pub(crate) fn minion_of_id_alive(world: &World, master_oid: i32, npc_id: i32) -> bool {
    count_alive_minions(world, master_oid, npc_id) > 0
}

/// Uses the leader's roster: a world scan per spawned minion made boot miss the
/// login-server registration window.
fn count_alive_minions(world: &World, master_oid: i32, npc_id: i32) -> i32 {
    let Some(roster) = world.objects.get_component::<Minions>(&master_oid) else {
        return 0;
    };
    roster
        .0
        .iter()
        .filter(|&&oid| {
            world
                .objects
                .get_component::<npc::Npc>(&oid)
                .is_some_and(|n| n.npc_id == npc_id)
                && world
                    .objects
                    .get_component::<Vitals>(&oid)
                    .is_some_and(|v| !v.dead)
        })
        .count()
        .to_i32()
}

pub(crate) fn readopt_escort(world: &mut World, master_oid: i32) {
    let mut pack: Vec<i32> = Vec::new();
    world.objects.for_each_mut::<(
        &npc::Npc,
        &MinionOf,
        &Vitals,
        &data::model::components::space::RegionCell,
    )>(|(n, leader, v, _)| {
        if leader.0 == master_oid && !v.dead {
            pack.push(n.object_id);
        }
    });
    if !pack.is_empty() {
        pack.sort_unstable();
        world.objects.add_components(&master_oid, Minions(pack));
    }
}

pub(crate) fn live_pack(world: &World, master_oid: i32) -> Vec<i32> {
    let Some(roster) = world.objects.get_component::<Minions>(&master_oid) else {
        return Vec::new();
    };
    roster
        .0
        .iter()
        .copied()
        .filter(|oid| !is_dead(world, *oid))
        .collect()
}

/// The `sqrt` shape deliberately biases minions into a band around the leader.
pub(crate) fn minion_spot(world: &World, master_oid: i32) -> Option<(i32, i32, i32)> {
    let master_pos = maybe_position(world, master_oid)?;
    let min_radius =
        npc_template(world, master_oid).map_or(30, |t| t.collision_radius.to_i32() + 30);

    let mut new_x = world.draw_range(min_radius * 2, (SPAWN_OFFSET * 2).max(min_radius * 2 + 1));
    let mut new_y = world.draw_range(new_x, (SPAWN_OFFSET * 2).max(new_x + 1));
    new_y = f64::from((new_y * new_y) - (new_x * new_x)).sqrt().to_i32();

    new_x = if new_x > (SPAWN_OFFSET + min_radius) {
        master_pos.x + new_x - SPAWN_OFFSET
    } else {
        master_pos.x - new_x + min_radius
    };
    new_y = if new_y > (SPAWN_OFFSET + min_radius) {
        master_pos.y + new_y - SPAWN_OFFSET
    } else {
        master_pos.y - new_y + min_radius
    };
    Some((new_x, new_y, master_pos.z))
}

fn minion_spot_and_heading(world: &World, master_oid: i32) -> Option<((i32, i32, i32), i32)> {
    let heading = maybe_position(world, master_oid)?.heading;
    Some((minion_spot(world, master_oid)?, heading))
}

fn spawn_one_minion(world: &mut World, master_oid: i32, minion_npc_id: i32) -> bool {
    let Some(((new_x, new_y, z), heading)) = minion_spot_and_heading(world, master_oid) else {
        return false;
    };

    match crate::game_loop::npc::spawn::spawn_minion_npc_at(
        world,
        minion_npc_id,
        new_x,
        new_y,
        z,
        heading,
        None,
    ) {
        Some(oid) => {
            world.objects.add_components(&oid, MinionOf(master_oid));
            let instance = crate::game_loop::helpers::instance_of(world, master_oid);
            if instance != 0 {
                world
                    .objects
                    .add_components(&oid, data::model::components::space::InstanceId(instance));
                world.instances.record_npc(instance, oid);
                crate::game_loop::npc::introduce_npc(world, oid);
            }
            clear_champion_for_raid_minion(world, master_oid, oid);
            match world.objects.get_component_mut::<Minions>(&master_oid) {
                Some(roster) => roster.0.push(oid),
                None => world
                    .objects
                    .add_components(&master_oid, Minions(vec![oid])),
            }
            true
        }
        None => false,
    }
}

/// A raid minion is never a champion, so the roll is undone right after the
/// spawn.
fn clear_champion_for_raid_minion(world: &mut World, master_oid: i32, minion_oid: i32) {
    let master_is_raid = is_raid_npc(world, master_oid);
    if !master_is_raid {
        return;
    }
    let Some(npc_id) = world
        .objects
        .get_component_mut::<npc::Npc>(&minion_oid)
        .map(|npc| {
            npc.champion = false;
            npc.npc_id
        })
    else {
        return;
    };
    // The spawn finalized the stats with champion multipliers, so they must be
    // recomputed too.
    let Some(t) = world.data.npc_data.get(npc_id).cloned() else {
        return;
    };
    // A raid minion keeps the raid stat multipliers although its template is
    // not a raid.
    let mods = data::model::npc_stats::NpcStatMods::of(&world.cfg, false, true);
    super::recompute_npc_stats(&mut world.objects, &world.data, minion_oid, &t, mods, None);
}

/// A `CustomMinionsRespawnTime` override wins (0 = gone for good, even on a
/// raid); otherwise only a raid leader's minion returns.
pub(crate) fn on_minion_die(world: &mut World, minion_oid: i32) {
    let Some(master_oid) = world
        .objects
        .get_component::<MinionOf>(&minion_oid)
        .map(|m| m.0)
    else {
        return;
    };
    let Some(minion_npc_id) = npc_id_of(world, minion_oid) else {
        return;
    };

    if is_dead(world, master_oid) {
        return;
    }
    let master_is_raid = npc_template(world, master_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"));

    let mut delay_ms = match world
        .cfg
        .npc
        .custom_minions_respawn_time
        .get(&minion_npc_id)
    {
        Some(&secs) => secs * 1000,
        None if master_is_raid => world.cfg.npc.raid_minion_respawn_time,
        None => 0,
    };
    if let Some(ms) = crate::game_loop::npc::bosses::queen_ant::minion_respawn_ms(
        world,
        master_oid,
        minion_npc_id,
    ) {
        delay_ms = if delay_ms > 0 { delay_ms.min(ms) } else { ms };
    }
    if delay_ms <= 0 {
        return;
    }

    match world
        .objects
        .get_component_mut::<MinionRespawnPending>(&minion_oid)
    {
        Some(p) => p.0 += 1,
        None => world
            .objects
            .add_components(&minion_oid, MinionRespawnPending(1)),
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms).max(1),
        ScheduledTask::MinionRespawn {
            master_object_id: master_oid,
            minion_object_id: minion_oid,
        },
    );
}

pub(crate) fn respawn_pending(world: &World, npc_oid: i32) -> bool {
    world.has::<MinionRespawnPending>(npc_oid)
}

/// A minion already decayed out of the world is dropped here, as nothing else
/// would reach it.
pub(crate) fn cancel_respawn(world: &mut World, npc_oid: i32) {
    if world
        .objects
        .remove_component::<MinionRespawnPending>(&npc_oid)
        .is_some()
        && region_cell_of(world, npc_oid).is_none()
    {
        world.objects.despawn(&npc_oid);
    }
}

/// Revives the same minion, only while the leader is alive and spawned and the
/// minion is not; a fighting leader hands it its aggro list.
pub(crate) fn handle_minion_respawn(world: &mut World, master_object_id: i32, minion_oid: i32) {
    let still_pending = match world
        .objects
        .get_component_mut::<MinionRespawnPending>(&minion_oid)
    {
        Some(p) if p.0 > 1 => {
            p.0 -= 1;
            true
        }
        Some(_) => {
            world
                .objects
                .remove_component::<MinionRespawnPending>(&minion_oid);
            false
        }
        None => return,
    };
    if region_cell_of(world, minion_oid).is_some() {
        return;
    }
    let master_ready = !is_alike_dead(world, master_object_id)
        && region_cell_of(world, master_object_id).is_some();
    if !master_ready {
        if !still_pending {
            world.objects.despawn(&minion_oid);
        }
        return;
    }
    if !revive_minion(world, master_object_id, minion_oid) {
        return;
    }
    let Some(master_aggro) = world
        .objects
        .get_component::<npc::AggroList>(&master_object_id)
        .filter(|a| !a.0.is_empty())
        .map(|a| a.0.clone())
    else {
        return;
    };
    if let Some(aggro) = world
        .objects
        .get_component_mut::<npc::AggroList>(&minion_oid)
    {
        aggro.0.extend(master_aggro.iter().map(|(&k, &v)| (k, v)));
    }
    set_attack_intention(world, minion_oid);
}

fn revive_minion(world: &mut World, master_oid: i32, minion_oid: i32) -> bool {
    let Some(((x, y, z), heading)) = minion_spot_and_heading(world, master_oid) else {
        return false;
    };
    let (x, y) = data::model::region::pull_inside_world(x, y);
    let Some(npc_id) = npc_id_of(world, minion_oid) else {
        return false;
    };
    crate::game_loop::skills::effects::expire_active_buffs(world, minion_oid);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&minion_oid) {
        v.dead = false;
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    if let Some(n) = world.objects.get_component_mut::<npc::Npc>(&minion_oid) {
        n.decay_at_tick = 0;
        n.spoiler_object_id = 0;
        n.sweep_items = None;
        n.harvest_item = None;
        n.plundered = false;
        n.seeded = false;
        n.seed_id = 0;
        n.seeder_object_id = 0;
    }
    if let Some(a) = world
        .objects
        .get_component_mut::<npc::AggroList>(&minion_oid)
    {
        a.0.clear();
    }
    world
        .objects
        .remove_component::<data::model::components::combat::Overhit>(&minion_oid);
    world
        .objects
        .add_components(&minion_oid, npc::NpcAi::default());
    if let Some(sp) = world
        .objects
        .get_component_mut::<data::model::components::stats::Speeds>(&minion_oid)
    {
        sp.running = false;
    }
    world
        .objects
        .add_components(&minion_oid, MinionOf(master_oid));
    let instance = crate::game_loop::helpers::instance_of(world, master_oid);
    if instance != 0 {
        world.objects.add_components(
            &minion_oid,
            data::model::components::space::InstanceId(instance),
        );
        world.instances.record_npc(instance, minion_oid);
    } else {
        world
            .objects
            .remove_component::<data::model::components::space::InstanceId>(&minion_oid);
    }
    let region = data::model::region::region_of(x, y, z);
    world.objects.add_components(
        &minion_oid,
        (
            data::model::components::space::Position { x, y, z, heading },
            data::model::components::space::RegionCell(region),
        ),
    );
    world.npc_regions.insert(region, minion_oid);
    world.npcs_by_id.entry(npc_id).or_default().push(minion_oid);
    crate::game_loop::quests::notify_spawn(world, minion_oid, npc_id);
    crate::game_loop::npc::introduce_npc(world, minion_oid);
    true
}

pub(crate) fn attach_spawn_line_minions(
    world: &mut World,
    master_oid: i32,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
) -> usize {
    let Some(list) = world
        .data
        .spawn_data
        .spawns
        .get(spawn_idx)
        .and_then(|s| s.groups.get(group_idx))
        .and_then(|g| g.npcs.get(npc_idx))
        .filter(|d| !d.minions.is_empty())
        .map(|d| d.minions.clone())
    else {
        return 0;
    };
    attach_minions(world, master_oid, list)
}

pub(crate) fn attach_minions(
    world: &mut World,
    master_oid: i32,
    list: Vec<data::spawn_data::SpawnMinion>,
) -> usize {
    if !npc_template(world, master_oid).is_some_and(data::npc_data::NpcTemplate::is_monster) {
        return 0;
    }
    world
        .objects
        .add_components(&master_oid, SpawnLineMinions(list));
    spawn_line_minions(world, master_oid)
}

/// Counts by id across the whole roster, so a second entry for an id already
/// filled spawns nothing.
fn spawn_line_minions(world: &mut World, master_oid: i32) -> usize {
    if is_dead(world, master_oid) {
        return 0;
    }
    let Some(list) = world
        .objects
        .get_component::<SpawnLineMinions>(&master_oid)
        .map(|l| l.0.clone())
    else {
        return 0;
    };
    let wanted = list.iter().map(|m| (m.npc_id, m.count));
    fill_escort(world, master_oid, wanted)
}

pub(crate) fn on_master_die(world: &mut World, master_oid: i32) {
    let is_raid = npc_template(world, master_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"));
    if !is_raid && !world.cfg.npc.force_delete_minions {
        return;
    }

    for oid in live_pack(world, master_oid) {
        game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
}

/// The leader takes 1 hate; the pack takes 10 when the leader was attacked (1
/// for a minion), x10 for a raid.
pub(crate) fn on_assist(world: &mut World, victim_oid: i32, attacker_oid: i32) {
    let (master_oid, caller_is_master) = match world.objects.get_component::<MinionOf>(&victim_oid)
    {
        Some(m) => (m.0, false),
        None => (victim_oid, true),
    };
    // Only packs participate: a lone monster gives itself no extra hate.
    if !world.objects.has_component::<Minions>(&master_oid)
        || (!caller_is_master && world.objects.get_component::<Vitals>(&master_oid).is_none())
    {
        return;
    }

    let master_is_raid = npc_template(world, master_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"));

    let master_alive = world
        .objects
        .get_component::<Vitals>(&master_oid)
        .is_some_and(|v| !v.dead);
    let master_engaged = game_loop::combat::has_attack_stance(world, master_oid);
    if master_alive && !master_engaged {
        add_hate(world, master_oid, attacker_oid, 1.0);
    }

    let aggro =
        (if caller_is_master { 10.0 } else { 1.0 }) * if master_is_raid { 10.0 } else { 1.0 };
    for oid in live_pack(world, master_oid) {
        let engaged = game_loop::combat::has_attack_stance(world, oid);
        if caller_is_master || !engaged {
            add_hate(world, oid, attacker_oid, aggro);
        }
    }
}

pub(crate) fn add_hate(world: &mut World, npc_oid: i32, attacker_oid: i32, hate: f64) {
    if npc_oid == attacker_oid
        || crate::game_loop::npc::fake_player::spares(world, npc_oid, attacker_oid)
    {
        return;
    }
    let hate = if crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid) {
        0.0
    } else {
        hate
    };
    let holder = super::ai::hate::hate_holder(world, attacker_oid);
    if let Some(aggro) = world.objects.get_component_mut::<npc::AggroList>(&npc_oid) {
        let entry = aggro.0.entry(holder).or_insert(npc::AggroInfo {
            hate: 0.0,
            damage: 0.0,
        });
        entry.hate += hate;
    }
    // The run flip must be done here or an assisting minion walks to the fight.
    if world
        .objects
        .get_component::<npc::NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention != npc::NpcIntention::Attack)
    {
        super::ai::set_running(world, npc_oid);
        set_attack_intention(world, npc_oid);
    }
}

#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct MinionOf(pub i32);

/// Dead entries are tolerated and filtered on read.
#[derive(Debug, Clone, bevy_ecs::component::Component)]
pub struct Minions(pub Vec<i32>);

#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct MinionRespawnPending(pub u32);

#[derive(Clone, bevy_ecs::component::Component)]
pub struct SpawnLineMinions(pub Vec<data::spawn_data::SpawnMinion>);

#[derive(Clone, Copy, bevy_ecs::component::Component)]
pub struct RaidMinion;

pub(crate) fn is_raid_minion(world: &World, npc_oid: i32) -> bool {
    if world.objects.has_component::<RaidMinion>(&npc_oid) {
        return true;
    }
    let Some(MinionOf(master)) = world.objects.get_component::<MinionOf>(&npc_oid).copied() else {
        return false;
    };
    is_raid_npc(world, master)
}
