//! Instance lifecycle (G27) — create a private world from a template, move
//! players in and out, and tear it down once empty. Java `InstanceManager` +
//! `Instance` (create → spawn groups; addPlayer → enter location; on the last
//! player leaving, the `<time empty>` grace period, then destroy).

use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::instance_data::{ExitType, ReenterType};
use data::model::components::space::{
    InstanceDoorOpen, InstanceId, InstanceSpawn, Position, RegionCell,
};
use data::model::door::Door;
use data::model::region::region_of;
use network::server_packets;

/// `InstanceManager.createInstance` from a template: allocate the instance and
/// spawn its default groups into it. Returns the new instance id, or `None` if
/// the template is unknown.
pub(crate) fn create_from_template(world: &mut World, template_id: i32) -> Option<i32> {
    let template = world.data.instance_templates.get(template_id)?.clone();
    let instance_id = world.instances.create(template_id);
    // `new Instance`: duration, then doors, then the default spawns.
    set_duration(world, instance_id, template.duration_min);
    spawn_instance_doors(world, instance_id, &template.doors);
    for (group_idx, group) in template.groups.iter().enumerate() {
        if !group.spawn_by_default {
            continue;
        }
        for (npc_idx, line) in group.npcs.iter().enumerate() {
            for _ in 0..line.count {
                spawn_template_npc(world, instance_id, group_idx, npc_idx, None);
            }
        }
    }
    Some(instance_id)
}

/// One NPC of a template spawn line into a live instance, tagged with its line so a
/// `respawnTime` brings it back here. A no-op once the instance is gone.
/// A respawn passes the decayed NPC's id as `reuse`: `Spawn.respawnNpc(oldNpc)`
/// re-initialises the same object, so it keeps its id (and its place in the
/// instance's NPC list), and a leader takes back its surviving escort.
pub(crate) fn spawn_template_npc(
    world: &mut World,
    instance_id: i32,
    group_idx: usize,
    npc_idx: usize,
    reuse: Option<i32>,
) -> Option<i32> {
    let template_id = world.instances.get(instance_id)?.template_id;
    let spawn = world
        .data
        .instance_templates
        .get(template_id)?
        .groups
        .get(group_idx)?
        .npcs
        .get(npc_idx)?
        .clone();
    let (x, y, z, heading) = if spawn.in_territory {
        let group = world
            .data
            .instance_templates
            .get(template_id)?
            .groups
            .get(group_idx)?;
        let (x, y, z) = crate::game_loop::npc::spawn::random_territory_point(
            &mut world.rng.borrow_mut(),
            &world.geo,
            &group.territories,
            &group.banned_territories,
        )?;
        (x, y, z, -1)
    } else {
        (spawn.x, spawn.y, spawn.z, spawn.heading)
    };
    let oid = crate::game_loop::npc::spawn::spawn_minion_npc_at(
        world,
        spawn.npc_id,
        x,
        y,
        z,
        heading,
        reuse,
    )?;
    let reused = reuse == Some(oid);
    world.objects.add_components(&oid, InstanceId(instance_id));
    world
        .objects
        .add_components(&oid, InstanceSpawn { group_idx, npc_idx });
    // The instance's list keeps a decayed NPC's id, so a reused one is in it.
    if !reused {
        world.instances.record_npc(instance_id, oid);
    }
    // `spawnAnimation` → `Spawn.doSpawn(true)`: shown as summoned. Java never
    // clears the flag, and a respawn reuses the same NPC, so it stays.
    if spawn.spawn_animation
        && let Some(npc) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&oid)
    {
        npc.show_summon_animation = true;
    }
    // `Spawn.doSpawn` shows the NPC to whoever is already inside.
    crate::game_loop::npc::introduce_npc(world, oid);
    crate::game_loop::npc::spawn::on_spawn_announce(world, oid);
    // `Monster.onSpawn`: a leader brings its escort, and the line's own.
    if reused {
        crate::game_loop::npc::minions::readopt_escort(world, oid);
    }
    crate::game_loop::npc::minions::spawn_minions(world, oid);
    if !spawn.minions.is_empty() {
        crate::game_loop::npc::minions::attach_minions(world, oid, spawn.minions);
    }
    Some(oid)
}

/// `Spawn.decreaseCount` for an instance spawn line: schedule the respawn
/// back into the same instance when the line has a `respawnTime`.
pub(crate) fn schedule_respawn(world: &mut World, npc_oid: i32) {
    let instance_id = instance_of(world, npc_oid);
    let Some(&InstanceSpawn { group_idx, npc_idx }) =
        world.objects.get_component::<InstanceSpawn>(&npc_oid)
    else {
        return;
    };
    let Some((respawn_secs, random_secs)) = world
        .instances
        .get(instance_id)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        .and_then(|t| t.groups.get(group_idx))
        .and_then(|g| g.npcs.get(npc_idx))
        .map(|n| (n.respawn_secs, n.respawn_random_secs))
        .filter(|&(secs, _)| secs > 0)
    else {
        return;
    };
    let delay = if random_secs > 0 {
        let earliest = (respawn_secs - random_secs).max(0);
        world.draw_range(earliest, respawn_secs + random_secs)
    } else {
        respawn_secs
    };
    world.scheduler.schedule(
        world.tick + delay as u64 * 10,
        ScheduledTask::InstanceNpcRespawn {
            instance_id,
            group_idx,
            npc_idx,
            object_id: npc_oid,
        },
    );
}

/// `Instance.setDuration`: a negative duration never ends; under a minute
/// destroys at once; otherwise the end is set, the warning sent when it is at
/// most five minutes off, and the clean-up armed one minute (≤ 5 min) or five
/// minutes before the end.
pub(crate) fn set_duration(world: &mut World, instance_id: i32, minutes: i32) {
    if minutes < 0 {
        if let Some(inst) = world.instances.get_mut(instance_id) {
            inst.end_tick = None;
        }
        return;
    }
    end_in(world, instance_id, minutes as u64 * 600);
}

/// `minutes` more than the time left: Java's
/// `setDuration(getRemainingTime() / 60000 + minutes)`, which lost the seconds.
pub(crate) fn add_time(world: &mut World, instance_id: i32, minutes: i32) {
    if let Some(end) = world.instances.get(instance_id).and_then(|i| i.end_tick) {
        let left = end.saturating_sub(world.tick);
        end_in(world, instance_id, left + minutes as u64 * 600);
    }
}

fn end_in(world: &mut World, instance_id: i32, ticks: u64) {
    let tick = world.tick;
    let Some(seq) = world.instances.get_mut(instance_id).map(|inst| {
        inst.cleanup_seq += 1;
        inst.end_tick = Some(tick + ticks);
        inst.cleanup_seq
    }) else {
        return;
    };
    if ticks < 600 {
        destroy(world, instance_id);
        return;
    }
    send_world_destroy_message(world, instance_id, ticks.div_ceil(600) as i32);
    let lead = if ticks <= 5 * 600 { 600 } else { 5 * 600 };
    world.scheduler.schedule(
        tick + ticks - lead,
        ScheduledTask::InstanceCleanUp { instance_id, seq },
    );
}

/// `Instance.cleanUp`.
pub(crate) fn handle_clean_up(world: &mut World, instance_id: i32, seq: u64) {
    let Some(end) = world
        .instances
        .get(instance_id)
        .filter(|i| i.cleanup_seq == seq)
        .and_then(|i| i.end_tick)
    else {
        return;
    };
    if end.saturating_sub(world.tick) <= 600 {
        send_world_destroy_message(world, instance_id, 1);
        world.scheduler.schedule(
            world.tick + 600,
            ScheduledTask::InstanceDestroy { instance_id, seq },
        );
    } else {
        send_world_destroy_message(world, instance_id, 5);
        world.scheduler.schedule(
            world.tick + 5 * 600,
            ScheduledTask::InstanceCleanUp { instance_id, seq },
        );
    }
}

/// The destroy `cleanUp` armed, unless a later `setDuration` replaced it.
pub(crate) fn handle_timed_destroy(world: &mut World, instance_id: i32, seq: u64) {
    if world
        .instances
        .get(instance_id)
        .is_some_and(|i| i.cleanup_seq == seq)
    {
        destroy(world, instance_id);
    }
}

/// `Instance.sendWorldDestroyMessage`: SM 2107, only at five minutes or less.
fn send_world_destroy_message(world: &World, instance_id: i32, minutes: i32) {
    if minutes > 5 {
        return;
    }
    let packet = server_packets::system_message_with(
        server_packets::sm_ids::THIS_INSTANT_ZONE_WILL_BE_TERMINATED_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES,
        &[server_packets::SmParam::Int(minutes)],
    );
    broadcast_to_instance(world, instance_id, &packet);
}

/// `Template.getReenterType()` of a live instance.
fn reenter_type(world: &World, instance_id: i32) -> ReenterType {
    world
        .instances
        .get(instance_id)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        .map_or(ReenterType::None, |t| t.reenter_type)
}

/// `Instance.finishInstance(delay)`: the `ON_FINISH` re-entry penalty, then
/// the new duration.
pub(crate) fn finish_instance(world: &mut World, instance_id: i32, delay_min: i32) {
    if reenter_type(world, instance_id) == ReenterType::OnFinish {
        set_finish_reenter_time(world, instance_id);
    }
    set_duration(world, instance_id, delay_min);
}

/// The `ON_FINISH` penalty, given once per instance. Java gives it in
/// `finishInstance` and again in `destroy`: the second call computes a new
/// end time over the first in memory, which the `INSERT IGNORE` row does not
/// follow, and tells every player twice. Fixed here: the first call stands.
fn set_finish_reenter_time(world: &mut World, instance_id: i32) {
    let Some(inst) = world.instances.get_mut(instance_id) else {
        return;
    };
    if inst.reenter_applied {
        return;
    }
    inst.reenter_applied = true;
    set_reenter_time(world, instance_id);
}

/// Spawn this instance's private door copies from the template's doorlist (Java
/// the instance clones its own door instances). Each copy carries its own
/// [`InstanceDoorOpen`] state — starting at the door template's default — so
/// concurrent instances toggle independently of the shared collision grid.
fn spawn_instance_doors(
    world: &mut World,
    instance_id: i32,
    doors: &[data::instance_data::TemplateDoor],
) {
    for door in doors {
        let door_id = door.id;
        let Some(t) = world.data.door_data.get(door_id) else {
            continue;
        };
        // The instance node's `<openStatus>` merges over the door template's.
        // J, fixed: Java's `DoorData.parseDoor` also writes `baseHpMax = 1`
        // into every instance `<doorlist>` node, and the merge puts it over
        // the template's HP, so each instance door has 1 HP; a guard meant
        // for templates with no HP at all. The copy keeps the template's HP.
        let default_open = door.open_by_default.unwrap_or(t.open_by_default);
        let (x, y, z, hp) = (t.x, t.y, t.z, t.hp_max);
        let object_id = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        let region = region_of(x, y, z);
        world.objects.spawn(
            object_id,
            (
                Door {
                    object_id,
                    door_id,
                    auto_close_seq: 0,
                    current_hp: hp,
                },
                Position {
                    x,
                    y,
                    z,
                    heading: 0,
                },
                RegionCell(region),
                InstanceId(instance_id),
                InstanceDoorOpen(default_open),
            ),
        );
        world.door_regions.insert(region, object_id);
        world.instances.record_door(instance_id, object_id);
        world
            .geo
            .doors
            .set_open_in(instance_id, door_id, default_open);
    }
}

/// `Instance.getDoor(doorId)`: the instance's own copy of the door.
pub(crate) fn find_door(world: &World, instance_id: i32, door_id: i32) -> Option<i32> {
    let mut doors = world.instances.get(instance_id)?.doors.iter().copied();
    doors.find(|&oid| crate::game_loop::npc::doors::has_door_id(world, oid, door_id))
}

/// Open or close one of an instance's private doors (Java
/// `Instance.openCloseDoor`): flip the copy's own state and broadcast the new
/// look to the instance's players.
pub(crate) fn open_close_door(world: &mut World, instance_id: i32, door_id: i32, open: bool) {
    let Some(door_oid) = find_door(world, instance_id, door_id) else {
        return;
    };
    // Java opens only a closed door and closes only an open one: a door
    // already so is left alone, with no status sent (round 15).
    match world
        .objects
        .get_component_mut::<InstanceDoorOpen>(&door_oid)
    {
        Some(state) if state.0 == open => return,
        Some(state) => state.0 = open,
        None => {}
    }
    world.geo.doors.set_open_in(instance_id, door_id, open);
    // The copy carries its `InstanceId`, so the shared broadcast scopes it to
    // the instance's players.
    crate::game_loop::npc::doors::broadcast_status(world, door_oid);
}

/// Spawn a named (non-`spawnByDefault`) group into a live instance and return
/// the spawned NPC object ids (Java `Instance.spawnGroup`). Each NPC is tagged
/// into the instance and recorded for teardown. Group names match with case
/// ignored, as `SpawnTemplate.getGroupsByName` does (round 15).
pub(crate) fn spawn_group(world: &mut World, instance_id: i32, group_name: &str) -> Vec<i32> {
    let Some(template_id) = world.instances.get(instance_id).map(|i| i.template_id) else {
        return Vec::new();
    };
    let Some(template) = world.data.instance_templates.get(template_id).cloned() else {
        return Vec::new();
    };
    for (group_idx, group) in template.groups.iter().enumerate() {
        if !group.name.eq_ignore_ascii_case(group_name) {
            continue;
        }
        for (npc_idx, line) in group.npcs.iter().enumerate() {
            for _ in 0..line.count {
                spawn_template_npc(world, instance_id, group_idx, npc_idx, None);
            }
        }
    }
    // `getSpawnedNpcs()`: every NPC the group's lines hold, an earlier call's
    // (corpses included) as well as this one's.
    group_npcs(world, instance_id, group_name)
}

/// The NPCs of the instance that groups named `group_name` spawned, in the
/// order they came.
fn group_npcs(world: &World, instance_id: i32, group_name: &str) -> Vec<i32> {
    let Some(inst) = world.instances.get(instance_id) else {
        return Vec::new();
    };
    let Some(template) = world.data.instance_templates.get(inst.template_id) else {
        return Vec::new();
    };
    inst.npcs
        .iter()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<InstanceSpawn>(oid)
                .and_then(|s| template.groups.get(s.group_idx))
                .is_some_and(|g| g.name.eq_ignore_ascii_case(group_name))
        })
        .collect()
}

/// Spawn a single NPC into a live instance (Java `addSpawn(..., instanceId)`),
/// returning its object id. Tagged into the instance and recorded for teardown.
pub(crate) fn spawn_npc(
    world: &mut World,
    instance_id: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Option<i32> {
    let oid =
        crate::game_loop::npc::spawn::spawn_minion_npc_at(world, npc_id, x, y, z, heading, None)?;
    world.objects.add_components(&oid, InstanceId(instance_id));
    world.instances.record_npc(instance_id, oid);
    crate::game_loop::npc::introduce_npc(world, oid);
    crate::game_loop::npc::spawn::on_spawn_announce(world, oid);
    // `Spawn.initializeNpc`: its escort comes with it.
    crate::game_loop::npc::minions::spawn_minions(world, oid);
    Some(oid)
}

/// Send a packet to every player currently inside an instance (Java
/// `broadcastPacket(Instance, packet)` — all members, not region-scoped).
pub(crate) fn broadcast_to_instance(world: &World, instance_id: i32, packet: &[u8]) {
    let Some(inst) = world.instances.get(instance_id) else {
        return;
    };
    for &member in inst.members.keys() {
        crate::game_loop::helpers::send_to_player(world, member, packet.to_vec());
    }
}

/// Move a player into `instance_id` (Java `Instance.addPlayer` + the enter
/// location), remembering where they came from for an `ORIGIN` exit.
pub(crate) fn enter(world: &mut World, player: i32, instance_id: i32) {
    let Some(template_id) = world.instances.get(instance_id).map(|i| i.template_id) else {
        return;
    };
    // A player with no Position cannot have entered; the origin fallback is
    // unreachable in practice and only keeps the return location total.
    let ret = pos_of(world, player).unwrap_or((0, 0, 0));
    world.instances.add_member(instance_id, player, ret);
    world
        .objects
        .add_components(&player, InstanceId(instance_id));
    if world
        .data
        .instance_templates
        .get(template_id)
        .is_some_and(|t| t.remove_buffs)
    {
        remove_player_buffs(world, player);
    }
    let loc = world
        .data
        .instance_templates
        .get(template_id)
        .cloned()
        .and_then(|t| t.enter_location(|n| world.roll(n)));
    // `teleToLocation(loc, instance)` carries the location's heading.
    if let Some((x, y, z, heading)) = loc {
        crate::game_loop::death::teleport_player_headed(world, player, x, y, z, heading);
    }
}

/// `InstanceTemplate.removePlayerBuff`, type `ALL`: the player, their
/// servitors and their pet lose every effect that does not outlast death.
fn remove_player_buffs(world: &mut World, player: i32) {
    let mut affected = vec![player];
    affected.extend(crate::game_loop::servitor::servitors_of(world, player));
    affected.extend(crate::game_loop::servitor::pet_of(world, player));
    for oid in affected {
        crate::game_loop::skills::effects::dispel_all(world, oid);
    }
}

/// Drop `player` out of `instance_id` and answer where they belong now:
/// a `Fixed` exit's spot, or — for `ORIGIN`, and for a bare instance with no
/// template — wherever they entered from. Returns the template id alongside it,
/// since the caller that arms the empty-destroy timer needs it too.
///
/// Both exit paths do exactly this; only what they do with the answer differs.
/// [`exit`] teleports, because there is a client to tell. The logout path just
/// rewrites the stored position, because there is not.
fn leave_instance(
    world: &mut World,
    player: i32,
    instance_id: i32,
) -> (i32, Option<(i32, i32, i32)>) {
    let template_id = world
        .instances
        .get(instance_id)
        .map_or(0, |i| i.template_id);
    let ret = world
        .instances
        .remove_member(instance_id, player, world.tick);
    world.objects.remove_component::<InstanceId>(&player);
    let dest = match world
        .data
        .instance_templates
        .get(template_id)
        .map(|t| t.exit)
    {
        Some(ExitType::Fixed(x, y, z)) => Some((x, y, z)),
        _ => ret,
    };
    (template_id, dest)
}

/// `Instance.getExitLocation(player)`: where the instance `player` stands in
/// sends them on leaving — a `Fixed` exit's spot, or wherever they entered
/// from. `None` in the overworld.
pub(crate) fn exit_location(world: &World, player: i32) -> Option<(i32, i32, i32)> {
    let inst = world.instances.get(instance_of(world, player))?;
    match world
        .data
        .instance_templates
        .get(inst.template_id)
        .map(|t| t.exit)
    {
        Some(ExitType::Fixed(x, y, z)) => Some((x, y, z)),
        _ => inst.members.get(&player).copied(),
    }
}

/// `Instance.onInstanceChange(player, false)`: the player is no member any
/// more, the instance's scripts hear of it, and the empty-destroy timer is
/// armed when they were the last one. Returns the exit location.
fn depart(world: &mut World, player: i32, instance_id: i32) -> Option<(i32, i32, i32)> {
    let (template_id, dest) = leave_instance(world, player, instance_id);
    // The eject task of a corpse belongs to the instance it died in.
    world.instances.cancel_eject_dead(player);
    crate::game_loop::quests::dispatch::notify_instance_leave(
        world,
        player,
        instance_id,
        template_id,
    );
    arm_empty_destroy(world, instance_id, template_id);
    dest
}

/// `Instance.removePlayer`'s tail, once the last player is gone: a zero
/// duration or zero empty time tears down at once (next tick here), a positive
/// empty time after that grace, and -1 never. A bare instance has no template
/// and goes at once.
fn arm_empty_destroy(world: &mut World, instance_id: i32, template_id: i32) {
    if world.instances.member_count(instance_id) != 0 {
        return;
    }
    let (duration_min, empty_min) = world
        .data
        .instance_templates
        .get(template_id)
        .map_or((0, 0), |t| (t.duration_min, t.empty_destroy_min));
    let delay = if duration_min == 0 || empty_min == 0 {
        Some(0)
    } else if empty_min > 0 {
        Some(empty_min as u64 * 600)
    } else {
        None
    };
    if let Some(delay) = delay {
        world.instances.empty_check_armed(instance_id);
        world.scheduler.schedule(
            world.tick + delay.max(1),
            ScheduledTask::InstanceEmptyCheck { instance_id },
        );
    }
}

/// `WorldObject.setInstance(null)` for a player: take them out of the instance
/// they are in, without moving them. This is what a teleport with a null
/// instance does in Java (`RequestRestartPoint`, the `Escape` and `Teleport`
/// effects, the community board, the admin teleports, the jail); a plain
/// `teleToLocation(loc)` keeps the instance, and so does
/// `death::teleport_player`.
pub(crate) fn leave(world: &mut World, player: i32) {
    let instance_id = instance_of(world, player);
    if instance_id == 0 {
        return;
    }
    let member = world
        .instances
        .get(instance_id)
        .is_some_and(|i| i.members.contains_key(&player));
    if !member {
        // A tag another system put there (an Olympiad arena, a duel): there
        // is no membership to settle, the player is just back in the overworld.
        world.objects.remove_component::<InstanceId>(&player);
        return;
    }
    depart(world, player, instance_id);
}

/// `teleToLocation(x, y, z, null)`: a teleport that takes the player out of
/// their instance. For the callers Java gives a null instance.
pub(crate) fn teleport_out(world: &mut World, player: i32, x: i32, y: i32, z: i32) {
    leave(world, player);
    crate::game_loop::death::teleport_player(world, player, x, y, z);
}

/// `teleToLocation(loc, true, null)`: [`teleport_out`] with the landing
/// scattered by `MaxOffsetOnTeleport`, as the `Teleport` and `Escape` effects
/// have it.
pub(crate) fn teleport_out_scattered(world: &mut World, player: i32, x: i32, y: i32, z: i32) {
    leave(world, player);
    crate::game_loop::death::teleport_player_scattered(world, player, x, y, z);
}

/// Send a player out of their instance (Java the exit location: `ORIGIN` sends
/// them back to where they entered, a fixed exit to that spot). Arms the
/// empty-destroy timer when the last member leaves.
pub(crate) fn exit(world: &mut World, player: i32) {
    let instance_id = instance_of(world, player);
    if instance_id == 0 {
        return;
    }
    if let Some((x, y, z)) = depart(world, player, instance_id) {
        crate::game_loop::death::teleport_player(world, player, x, y, z);
    }
}

/// `InstanceEmptyCheck`: destroy the instance if it is still empty. A check
/// armed before a member re-entered does nothing (Java `addPlayer` cancels
/// `_emptyDestroyTask`); the one armed when they left again decides.
pub(crate) fn handle_empty_check(world: &mut World, instance_id: i32) {
    if world.instances.empty_check_fired(instance_id) {
        destroy(world, instance_id);
    }
}

/// Tear an instance down: oust any members still inside, despawn its NPCs, and
/// drop its bookkeeping (Java `Instance.destroy` teleports players out first).
pub(crate) fn destroy(world: &mut World, instance_id: i32) {
    // `Instance.destroy`: an instance that may stand empty a while counts as
    // finished however it ends.
    let lingers = world
        .instances
        .get(instance_id)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        .is_some_and(|t| t.empty_destroy_min > 0);
    if lingers && reenter_type(world, instance_id) == ReenterType::OnFinish {
        set_finish_reenter_time(world, instance_id);
    }
    let members: Vec<i32> = world
        .instances
        .get(instance_id)
        .map(|i| i.members.keys().copied().collect())
        .unwrap_or_default();
    for member in members {
        exit(world, member);
    }
    let npcs = world
        .instances
        .get(instance_id)
        .map(|i| i.npcs.clone())
        .unwrap_or_default();
    for npc_oid in npcs {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
    }
    let doors = world
        .instances
        .get(instance_id)
        .map(|i| i.doors.clone())
        .unwrap_or_default();
    for door_oid in doors {
        despawn_instance_door(world, instance_id, door_oid);
    }
    crate::game_loop::items::ground_items::remove_of_instance(world, instance_id);
    world.geo.doors.forget_instance(instance_id);
    world.instances.destroy(instance_id);
}

/// `Instance.despawnGroup(name)`: delete the NPCs every group of that name
/// spawned (`SpawnTemplate.despawn`).
pub(crate) fn despawn_group(world: &mut World, instance_id: i32, group_name: &str) {
    for npc_oid in group_npcs(world, instance_id, group_name) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
    }
}

/// `Instance.removeNpcs`: despawn every NPC of the instance and forget them.
pub(crate) fn remove_npcs(world: &mut World, instance_id: i32) {
    let npcs = world
        .instances
        .get_mut(instance_id)
        .map(|i| std::mem::take(&mut i.npcs))
        .unwrap_or_default();
    for npc_oid in npcs {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
    }
}

/// Remove one instance door copy: DeleteObject to the instance, drop it from the
/// region index, and despawn the entity.
fn despawn_instance_door(world: &mut World, instance_id: i32, door_oid: i32) {
    let region = region_cell_of(world, door_oid).unwrap_or((0, 0, 0));
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance_id,
        &server_packets::delete_object(door_oid),
    );
    world.door_regions.remove(&region, door_oid);
    world.objects.despawn(&door_oid);
}

/// `Instance.onDeath`: start the eject clock for a player who died inside an
/// instance.
///
/// Java warns first (`IF_YOU_ARE_NOT_RESURRECTED_WITHIN_S1_MINUTE_S…`) and
/// keeps one task per player in `_ejectDeadTasks`: a new death replaces the
/// task of the former one, `Instance.doRevive` cancels it, and the task itself
/// re-checks `isDead()` when it fires. The scheduler has no cancel, so the
/// instance manager counts the tasks armed for the player and only the last
/// one acts ([`handle_eject_dead`]).
///
/// `EjectDeadPlayerTime` is the **default** for `InstanceTemplate.ejectTime`;
/// Java lets a template override it with `<ejectTime>`, and no instance on this
/// dist does, so the configured value is the only one in play. `0` disables the
/// eject, matching Java's `> 0` guard.
pub(crate) fn arm_eject_on_death(world: &mut World, player: i32) {
    let instance_id = instance_of(world, player);
    if instance_id == 0 || crate::game_loop::events::holds_fallen(world, player) {
        return;
    }
    let minutes = world.cfg.general.eject_dead_player_time_min;
    if minutes <= 0 {
        return;
    }
    crate::game_loop::helpers::send_sm_to_player(
        world,
        player,
        network::server_packets::sm_ids::IF_YOU_ARE_NOT_RESURRECTED_WITHIN_S1_MIN_YOU_WILL_BE_EXPELLED_FROM_THE_INSTANT_ZONE,
        &[network::server_packets::SmParam::Int(minutes)],
    );
    world.instances.arm_eject_dead(instance_id, player);
    world.scheduler.schedule(
        world.tick + (minutes as u64) * 600,
        ScheduledTask::InstanceEjectDead {
            player_object_id: player,
        },
    );
}

/// `Instance.doRevive(player)`: a revive cancels the player's eject task, so
/// the task of this death cannot expel them after a later one.
pub(crate) fn on_revive(world: &mut World, player: i32) {
    world.instances.cancel_eject_dead(player);
}

/// `Instance.onDeath`'s scheduled body: expel the player **if still dead**.
///
/// A task a later death replaced, or one a revive or leaving the instance
/// cancelled, does nothing; the live one re-reads `isDead()` as Java's does.
pub(crate) fn handle_eject_dead(world: &mut World, player: i32) {
    let Some(armed_in) = world.instances.eject_dead_fired(player) else {
        return;
    };
    if !crate::game_loop::helpers::is_dead(world, player) {
        return;
    }
    if instance_of(world, player) != armed_in {
        return;
    }
    exit(world, player);
}

/// Java `PlayerVariables.INSTANCE_RESTORE`.
const INSTANCE_RESTORE_VAR: &str = "INSTANCE_RESTORE";

/// Java `PlayerVariables.INSTANCE_ORIGIN`: where an `ORIGIN` exit returns the
/// player, as `x;y;z`. Java writes it on entering; the port keeps the origin
/// with the membership and writes the variable only to carry it over a logout.
const INSTANCE_ORIGIN_VAR: &str = "INSTANCE_ORIGIN";

/// `Instance.onPlayerLogout`: the player is removed from the instance — which
/// starts the empty-destroy timer when they were the last one inside — and
/// then it is decided where they wake up.
///
/// `RestorePlayerInstance` **on** (this dist): record the instance id in a
/// player variable and leave their position alone, so the next login can put
/// them back. **Off**: Java moves them to the instance's exit location, because
/// the instance will not be there when they return and the stored coordinates
/// would otherwise drop them into empty geometry.
///
/// Note this is *not* `exit()` — Java calls `removePlayer` and sets the
/// location directly, without the teleport packets. The player is leaving the
/// world in the same breath.
pub(crate) fn on_player_logout(world: &mut World, player: i32) {
    let instance_id = instance_of(world, player);
    if instance_id == 0 {
        return;
    }
    let member = world
        .instances
        .get(instance_id)
        .is_some_and(|i| i.members.contains_key(&player));
    if world.cfg.general.restore_player_instance {
        // `removePlayer`, keeping the origin for the login that restores them.
        let origin = world
            .instances
            .remove_member(instance_id, player, world.tick);
        if let Some(vars) = world
            .objects
            .get_component_mut::<data::model::components::player::PlayerVariables>(&player)
        {
            vars.0
                .insert(INSTANCE_RESTORE_VAR.to_string(), instance_id.to_string());
            if let Some((x, y, z)) = origin {
                vars.0
                    .insert(INSTANCE_ORIGIN_VAR.to_string(), format!("{x};{y};{z}"));
            }
        }
        if member {
            let template_id = world
                .instances
                .get(instance_id)
                .map_or(0, |i| i.template_id);
            world.instances.cancel_eject_dead(player);
            arm_empty_destroy(world, instance_id, template_id);
        }
        return;
    }
    // Off: park them at the exit location so the stored position is somewhere
    // that still exists next time.
    let (template_id, dest) = leave_instance(world, player, instance_id);
    if let Some((x, y, z)) = dest
        && let Some(pos) = world
            .objects
            .get_component_mut::<data::model::components::space::Position>(&player)
    {
        pos.x = x;
        pos.y = y;
        pos.z = z;
    }
    if member {
        world.instances.cancel_eject_dead(player);
        arm_empty_destroy(world, instance_id, template_id);
    }
}

/// `EnterWorld`'s restore half: put the player back into the instance they
/// logged out of, **if it is still running**.
///
/// Java guards on `instance.getId() == vars.getInt(INSTANCE_RESTORE, 0)` and
/// clears the variable either way — so a stale id from an instance that has
/// since been destroyed is consumed and discarded rather than retried forever.
pub(crate) fn restore_on_login(world: &mut World, player: i32) {
    let stored = world
        .objects
        .get_component::<data::model::components::player::PlayerVariables>(&player)
        .and_then(|v| v.0.get(INSTANCE_RESTORE_VAR).cloned());
    let Some(raw) = stored else { return };
    // Consumed whatever happens, matching Java's unconditional `vars.remove`.
    // The origin the logout stored goes with it.
    let origin = world
        .objects
        .get_component_mut::<data::model::components::player::PlayerVariables>(&player)
        .and_then(|vars| {
            vars.0.remove(INSTANCE_RESTORE_VAR);
            vars.0.remove(INSTANCE_ORIGIN_VAR)
        })
        .and_then(|raw| {
            let mut it = raw.split(';').map(|v| v.parse::<i32>().ok());
            Some((it.next()??, it.next()??, it.next()??))
        });
    if !world.cfg.general.restore_player_instance {
        return;
    }
    let Ok(instance_id) = raw.parse::<i32>() else {
        return;
    };
    if world.instances.get(instance_id).is_none() {
        return;
    }
    // `setInstance(instance)` → `addPlayer`, which also cancels a pending
    // empty-destroy.
    let ret = origin
        .or_else(|| pos_of(world, player))
        .unwrap_or((0, 0, 0));
    world.instances.add_member(instance_id, player, ret);
    world
        .objects
        .add_components(&player, InstanceId(instance_id));
}

/// [`instance_of`] for the config tests, which assert membership directly.
#[cfg(test)]
pub(crate) fn instance_of_for_test(world: &World, player: i32) -> i32 {
    instance_of(world, player)
}

/// Java `GroupType` masks.
const GROUP_NONE: i32 = 1;
const GROUP_PARTY: i32 = 2;
const GROUP_COMMAND_CHANNEL: i32 = 4;

/// `InstanceTemplate.setConditions`' group mask: who may enter together,
/// from the `GroupMin`/`GroupMax`/`CommandChannel` conditions (1 and 1 when
/// there are none — solo).
fn group_mask(template: &data::instance_data::InstanceTemplate, party_size: i32) -> i32 {
    let mut only_cc = false;
    let (mut min, mut max) = (1, 1);
    for c in &template.conditions {
        match c.kind.as_str() {
            "CommandChannel" => only_cc = true,
            "GroupMin" => min = c.int_param("limit").unwrap_or(min),
            "GroupMax" => max = c.int_param("limit").unwrap_or(max),
            _ => {}
        }
    }
    let mut mask = 0;
    if !only_cc {
        if min == 1 {
            mask |= GROUP_NONE;
        }
        if (max > 1 && max <= party_size) || (min <= party_size && max > party_size) {
            mask |= GROUP_PARTY;
        }
    }
    if only_cc || max > 7 {
        mask |= GROUP_COMMAND_CHANNEL;
    }
    mask
}

/// `InstanceTemplate.getEnterGroup`: the requester first, then the rest of
/// the party or command channel the mask lets in. `None` when no group type
/// fits.
fn enter_group(
    world: &World,
    template: &data::instance_data::InstanceTemplate,
    player: i32,
) -> Option<Vec<i32>> {
    let mask = group_mask(template, world.cfg.character.alt_party_max_members as i32);
    if mask == 0 {
        return None;
    }
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&player)
        .map(|r| r.0);
    let cc = party.and_then(|p| crate::game_loop::party::command_channel::cc_id_of_party(world, p));
    // `Player.getGroupType`.
    let own = match (party, cc) {
        (Some(_), Some(_)) => GROUP_COMMAND_CHANNEL,
        (Some(_), None) => GROUP_PARTY,
        _ => GROUP_NONE,
    };
    // `getEnterGroupType`: a GM enters alone; else the player's own group if
    // allowed, the mask's only group, or the nearest allowed one.
    let kind = if crate::game_loop::helpers::is_gm(world, player) {
        GROUP_NONE
    } else if mask & own != 0 {
        own
    } else if [GROUP_NONE, GROUP_PARTY, GROUP_COMMAND_CHANNEL].contains(&mask) {
        mask
    } else {
        [GROUP_NONE, GROUP_PARTY, GROUP_COMMAND_CHANNEL]
            .into_iter()
            .find(|&t| t != own && mask & t != 0)?
    };
    let mut group = vec![player];
    let others = match kind {
        GROUP_PARTY => party
            .and_then(|_| crate::game_loop::party::party_members(world, player))
            .unwrap_or_default(),
        GROUP_COMMAND_CHANNEL => cc
            .map(|cc| crate::game_loop::party::command_channel::cc_members(world, cc))
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    group.extend(others.into_iter().filter(|&m| m != player));
    Some(group)
}

/// The template half of `InstanceScript.enterInstance`'s gate for a player
/// not yet bound to an instance: `player.isGM() || template.validateConditions
/// (group, npc)`, refusals sent. For a script whose own `validateConditions`
/// must come after the template's (Java's order) and before
/// [`enter_instance`], which asks the template again — a pass sends nothing,
/// so the second ask is silent.
pub(crate) fn template_conditions_pass(
    world: &mut World,
    player: i32,
    npc: i32,
    template_id: i32,
) -> bool {
    if crate::game_loop::helpers::is_gm(world, player) {
        return true;
    }
    let Some(template) = world.data.instance_templates.get(template_id).cloned() else {
        return true; // `enter_instance` logs and refuses
    };
    let Some(group) = enter_group(world, &template, player) else {
        return true; // likewise
    };
    validate_conditions(world, &template, &group, npc)
}

/// `InstanceTemplate.validateConditions` for the condition types the ported
/// instances declare. The group types ask the requester alone and answer
/// them; the others ask each member and put the failing one's name in the SM
/// to the whole group (to that member alone for an `onlyLeader` one). Any
/// other type refuses entry: its Java test is not ported, and letting the
/// group through would skip it.
fn validate_conditions(
    world: &mut World,
    template: &data::instance_data::InstanceTemplate,
    group: &[i32],
    npc: i32,
) -> bool {
    use server_packets::{SmParam, sm_ids};
    for c in &template.conditions {
        // `ConditionNoParty` has a page and no message.
        if c.kind == "NoParty" {
            if crate::game_loop::party::command_channel::party_id_of(world, group[0]).is_none() {
                continue;
            }
            refuse_with_html(world, template.id, c, group[0], npc);
            return false;
        }
        // `ConditionHasResidence` too.
        if c.kind == "HasResidence" {
            let asked = if c.only_leader { &group[..1] } else { group };
            if asked.iter().all(|&m| holds_residence(world, c, m)) {
                continue;
            }
            refuse_with_html(world, template.id, c, group[0], npc);
            return false;
        }
        let group_failure = match c.kind.as_str() {
            "Party" => Some((sm_ids::YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER, None)),
            "CommandChannel" => Some((
                sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_ARE_NOT_ASSOCIATED_WITH_THE_CURRENT_COMMAND_CHANNEL,
                None,
            )),
            "CommandChannelLeader" | "PartyLeader" => {
                Some((sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER, None))
            }
            "GroupMin" => Some((
                sm_ids::YOU_MUST_HAVE_A_MINIMUM_OF_S1_PEOPLE_TO_ENTER_THIS_INSTANCE_ZONE,
                c.int_param("limit"),
            )),
            "GroupMax" => Some((
                sm_ids::YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT,
                None,
            )),
            _ => None,
        };
        if let Some((sm, limit)) = group_failure {
            if group_condition_holds(world, c, group) {
                continue;
            }
            if refuse_with_html(world, template.id, c, group[0], npc) {
                return false;
            }
            let params: Vec<SmParam> = limit.map(SmParam::Int).into_iter().collect();
            crate::game_loop::helpers::send_sm_to_player(world, group[0], sm, &params);
            return false;
        }
        let sm = match c.kind.as_str() {
            "Level" => sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY,
            "Quest" => sm_ids::C1_S_QUEST_REQUIREMENT_IS_NOT_SUFFICIENT_AND_CANNOT_BE_ENTERED,
            "Item" => sm_ids::C1_S_ITEM_REQUIREMENT_IS_NOT_SUFFICIENT_AND_CANNOT_BE_ENTERED,
            "Reenter" => sm_ids::C1_MAY_NOT_RE_ENTER_YET,
            "Distance" => {
                sm_ids::C1_IS_IN_A_LOCATION_WHICH_CANNOT_BE_ENTERED_THEREFORE_IT_CANNOT_BE_PROCESSED
            }
            other => {
                tracing::warn!(
                    "Instance {}: entry condition {other} is not ported; entry refused.",
                    template.id
                );
                return false;
            }
        };
        let members: Vec<i32> = if c.only_leader {
            group[..1].to_vec()
        } else {
            group.to_vec()
        };
        for member in members {
            if condition_holds(world, template, c, member, npc) {
                continue;
            }
            if refuse_with_html(world, template.id, c, group[0], npc) {
                return false;
            }
            let name = crate::game_loop::helpers::player_name(world, member).unwrap_or_default();
            let to: &[i32] = if c.only_leader { &[member] } else { group };
            for &p in to {
                crate::game_loop::helpers::send_sm_to_player(
                    world,
                    p,
                    sm,
                    &[server_packets::SmParam::Text(name.clone())],
                );
            }
            return false;
        }
    }
    true
}

/// The HTML half of `Condition.sendMessage`: the condition's page, from the
/// instance script's directory, to the player who asked. `true` when that is
/// all the answer there is.
fn refuse_with_html(
    world: &mut World,
    template_id: i32,
    c: &data::instance_data::EnterCondition,
    requester: i32,
    npc: i32,
) -> bool {
    let Some(html) = c.params.get("html") else {
        return false;
    };
    crate::game_loop::quests::dispatch::show_instance_html(
        world,
        requester,
        npc,
        template_id,
        html,
    );
    !c.show_message_and_html
}

/// `ConditionHasResidence`: the member's clan holds castle or fortress `id`.
/// No template asks for a clan hall.
fn holds_residence(world: &World, c: &data::instance_data::EnterCondition, member: i32) -> bool {
    let clan_id = crate::game_loop::clans::clan_of_or_zero(world, member);
    let Some(id) = c.int_param("id").filter(|_| clan_id != 0) else {
        return false;
    };
    match c.params.get("type").map(String::as_str) {
        Some("CASTLE") => crate::game_loop::manor::castle_owner_clan_id(world, id) == Some(clan_id),
        Some("FORTRESS") => crate::game_loop::fort::fort_of(world, clan_id) == id,
        _ => false,
    }
}

/// A group condition's test, `group[0]` being the requester.
fn group_condition_holds(
    world: &World,
    c: &data::instance_data::EnterCondition,
    group: &[i32],
) -> bool {
    use crate::game_loop::party::command_channel::{cc_id_of_party, party_id_of};
    let party = party_id_of(world, group[0]);
    let channel = || party.and_then(|p| cc_id_of_party(world, p));
    let size = group.len() as i32;
    match c.kind.as_str() {
        "Party" => party.is_some(),
        "CommandChannel" => channel().is_some(),
        "PartyLeader" => party
            .and_then(|p| world.parties.get(&p))
            .is_some_and(|p| p.leader() == group[0]),
        "CommandChannelLeader" => channel()
            .and_then(|cc| world.command_channels.get(&cc))
            .is_some_and(|cc| cc.leader == group[0]),
        "GroupMin" => c.int_param("limit").is_some_and(|limit| size >= limit),
        "GroupMax" => c.int_param("limit").is_some_and(|limit| size <= limit),
        _ => false,
    }
}

/// One condition's `test(player, npc)`.
fn condition_holds(
    world: &mut World,
    template: &data::instance_data::InstanceTemplate,
    c: &data::instance_data::EnterCondition,
    member: i32,
    npc: i32,
) -> bool {
    match c.kind.as_str() {
        "Level" => {
            let max_level = world.cfg.character.maximum_player_level;
            let min = c.int_param("min").unwrap_or(1).min(max_level);
            let max = c.int_param("max").unwrap_or(i32::MAX).min(max_level);
            let level = crate::game_loop::helpers::level_of(world, member).unwrap_or(0);
            level >= min && level <= max
        }
        // `ConditionQuest`: a state for quest `id`, at `cond` when given.
        "Quest" => {
            let Some(quest) = c.int_param("id").and_then(|id| world.quests.by_id(id)) else {
                return false;
            };
            let cond = c.int_param("cond").unwrap_or(-1);
            world
                .objects
                .get_component::<data::model::components::social::Quests>(&member)
                .and_then(|q| q.0.get(quest.name()))
                .is_some_and(|qs| cond == -1 || qs.is_cond(cond))
        }
        // `ConditionItem`: `count` of item `id`.
        "Item" => c.int_param("id").is_some_and(|id| {
            world
                .objects
                .get_component::<data::model::inventory::Inventory>(&member)
                .map_or(0, |i| i.count_of(id))
                >= i64::from(c.int_param("count").unwrap_or(1))
        }),
        // `ConditionReenter`: no running penalty for `instanceId` (this
        // template by default).
        "Reenter" => {
            let id = c.int_param("instanceId").unwrap_or(template.id);
            instance_time(world, member, id).is_none()
        }
        "Distance" => crate::game_loop::space::distance::within_3d(
            world,
            member,
            npc,
            f64::from(c.int_param("distance").unwrap_or(1000)),
        ),
        _ => false,
    }
}

/// `InstanceManager.getInstanceTime`: the penalty end, `None` without one.
/// A passed penalty is dropped, its row deleted.
pub(crate) fn instance_time(world: &mut World, player: i32, template_id: i32) -> Option<i64> {
    let now = world.now_millis();
    let (time, expired) = world.instances.instance_time(player, template_id, now);
    if expired {
        let _ = world.db.send(db::DbCommand::DeleteInstanceTime {
            char_id: player,
            instance_id: template_id,
        });
    }
    time
}

/// `InstanceManager.getAllInstanceTimes`: every running penalty as
/// `(template id, end)`, the passed ones dropped and their rows deleted.
pub(crate) fn all_instance_times(world: &mut World, player: i32) -> Vec<(i32, i64)> {
    let now = world.now_millis();
    let (live, expired) = world.instances.all_instance_times(player, now);
    for instance_id in expired {
        let _ = world.db.send(db::DbCommand::DeleteInstanceTime {
            char_id: player,
            instance_id,
        });
    }
    live
}

/// The same as `(template id, seconds left)`, the shape the client packets
/// carry (`ExInzoneWaiting`, the party-room lists).
pub(crate) fn instance_times_left(world: &mut World, player: i32) -> Vec<(i32, i32)> {
    let now = world.now_millis();
    all_instance_times(world, player)
        .into_iter()
        .map(|(id, end)| (id, ((end - now) / 1000) as i32))
        .collect()
}

/// The template of the instance that lets `player` in, `-1` when none does:
/// Java's `getPlayerInstance(player, false).getTemplateId()` with its
/// `>= 0` guard. `false` asks `isAllowed`, not `containsPlayer`, so a player
/// who stepped out of a live instance they are bound to still sees it (and a
/// GM visiting one they are not allowed in does not).
pub(crate) fn current_template_id(world: &World, player: i32) -> i32 {
    world
        .instances
        .allowed_instance_of(player)
        .and_then(|id| world.instances.get(id))
        .map(|i| i.template_id)
        .filter(|&id| id >= 0)
        .unwrap_or(-1)
}

/// `InstanceManager.deleteInstanceTime`.
pub(crate) fn delete_instance_time(world: &mut World, player: i32, template_id: i32) {
    world.instances.remove_reenter_penalty(player, template_id);
    let _ = world.db.send(db::DbCommand::DeleteInstanceTime {
        char_id: player,
        instance_id: template_id,
    });
}

/// `Instance.setReenterTime()`: every player the instance lets in gets its
/// template's penalty (`calculateReenterTime`), written `INSERT IGNORE` (a
/// row already there stays) and set in memory, and each online one is told
/// (SM 2720 with the instance's name). Nothing for a template without a
/// `<reset>` (-1).
pub(crate) fn set_reenter_time(world: &mut World, instance_id: i32) {
    let Some(inst) = world.instances.get(instance_id) else {
        return;
    };
    let template_id = inst.template_id;
    let mut allowed: Vec<i32> = inst.allowed.iter().copied().collect();
    allowed.sort_unstable();
    let Some(template) = world.data.instance_templates.get(template_id) else {
        return;
    };
    let time = template.calculate_reenter_time(world.now_millis());
    if time <= 0 {
        return;
    }
    let name_param = if world
        .data
        .instance_templates
        .instance_name(template_id)
        .is_some()
    {
        server_packets::SmParam::InstanceName(template_id)
    } else {
        server_packets::SmParam::Text(
            template
                .name
                .clone()
                .unwrap_or_else(|| "UnknownInstance".into()),
        )
    };
    for player in allowed {
        // Java leaves a passed penalty's row in place until somebody asks for
        // it, and the `INSERT IGNORE` below then keeps that old row: the new
        // penalty lives in memory only and is gone after a restart. Fixed
        // here: a passed penalty is dropped, row and all, before the insert.
        let _ = instance_time(world, player, template_id);
        let _ = world.db.send(db::DbCommand::InsertInstanceTime {
            char_id: player,
            instance_id: template_id,
            time,
        });
        world
            .instances
            .set_reenter_penalty(player, template_id, time);
        crate::game_loop::helpers::send_sm_to_player(
            world,
            player,
            server_packets::sm_ids::INSTANT_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED_YOU_CAN_CHECK_THE_NEXT_POSSIBLE_ENTRY_TIME_BY_USING_THE_COMMAND_INSTANCEZONE,
            std::slice::from_ref(&name_param),
        );
    }
}

/// `InstanceScript.enterInstance`: re-enter the instance that already lets the
/// player in, or create one from `template_id` for the player's enter group
/// and move them all in. Returns the instance entered.
pub(crate) fn enter_instance(
    world: &mut World,
    player: i32,
    npc: i32,
    template_id: i32,
) -> Option<i32> {
    use server_packets::sm_ids;
    if let Some(instance_id) = world.instances.allowed_instance_of(player) {
        if world.instances.get(instance_id).map(|i| i.template_id) != Some(template_id) {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                player,
                sm_ids::YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON,
                &[],
            );
            return None;
        }
        teleport_in(world, player, instance_id);
        crate::game_loop::quests::dispatch::notify_instance_enter(
            world,
            player,
            instance_id,
            false,
        );
        return Some(instance_id);
    }
    let Some(template) = world.data.instance_templates.get(template_id).cloned() else {
        tracing::warn!(
            "Player {player} wants to create instance with unknown template id {template_id}!"
        );
        return None;
    };
    let Some(group) = enter_group(world, &template, player) else {
        tracing::warn!("Instance {template_id} has invalid group size limits!");
        return None;
    };
    if !crate::game_loop::helpers::is_gm(world, player)
        && !validate_conditions(world, &template, &group, npc)
    {
        return None;
    }
    if template.max_worlds != -1
        && world.instances.world_count(template_id) >= template.max_worlds as usize
    {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            player,
            sm_ids::THE_NUMBER_OF_INSTANT_ZONES_THAT_CAN_BE_CREATED_HAS_BEEN_EXCEEDED_PLEASE_TRY_AGAIN_LATER,
            &[],
        );
        return None;
    }
    // Member by member, as Java does: an instance that still lets them in,
    // then a re-entry penalty for this template that has not passed.
    for &member in &group {
        if world.instances.allowed_instance_of(member).is_some() {
            for &m in &group {
                crate::game_loop::helpers::send_sm_to_player(
                    world,
                    m,
                    sm_ids::YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON,
                    &[],
                );
            }
            return None;
        }
        if instance_time(world, member, template_id).is_some() {
            let name = crate::game_loop::helpers::player_name(world, member).unwrap_or_default();
            for &m in &group {
                crate::game_loop::helpers::send_sm_to_player(
                    world,
                    m,
                    sm_ids::C1_MAY_NOT_RE_ENTER_YET,
                    &[server_packets::SmParam::Text(name.clone())],
                );
            }
            return None;
        }
    }
    let instance_id = create_from_template(world, template_id)?;
    for &member in &group {
        world.instances.add_allowed(instance_id, member);
        teleport_in(world, member, instance_id);
        crate::game_loop::quests::dispatch::notify_instance_enter(world, member, instance_id, true);
    }
    apply_condition_effects(world, &template, &group);
    if template.reenter_type == ReenterType::OnEnter {
        set_reenter_time(world, instance_id);
    }
    Some(instance_id)
}

/// `instance.addPlayer(member)` and `addAllowed(member)` for someone brought
/// in after the one who opened it; refused while another instance still lets
/// them in.
pub(crate) fn bring_in(world: &mut World, member: i32, instance_id: i32) {
    if world.instances.allowed_instance_of(member).is_some() {
        return;
    }
    world.instances.add_allowed(instance_id, member);
    teleport_in(world, member, instance_id);
    crate::game_loop::quests::dispatch::notify_instance_enter(world, member, instance_id, true);
}

/// `InstanceTemplate.applyConditionEffects`: an `Item` condition with `take`
/// costs each member the items, the only success effect there is.
fn apply_condition_effects(
    world: &mut World,
    template: &data::instance_data::InstanceTemplate,
    group: &[i32],
) {
    for c in &template.conditions {
        let (Some(id), "Item", Some("true")) = (
            c.int_param("id"),
            c.kind.as_str(),
            c.params.get("take").map(String::as_str),
        ) else {
            continue;
        };
        let count = i64::from(c.int_param("count").unwrap_or(1));
        for &member in if c.only_leader { &group[..1] } else { group } {
            let client_id =
                crate::game_loop::helpers::client_for_player(world, member).unwrap_or(0);
            crate::game_loop::character::inventory::take_items(world, client_id, member, id, count);
        }
    }
}

/// `InstanceScript.onEnter` → `teleportPlayerIn`. A player already inside
/// keeps the origin they came from; they are only moved to the entrance.
fn teleport_in(world: &mut World, player: i32, instance_id: i32) {
    if instance_of(world, player) != instance_id {
        enter(world, player, instance_id);
        return;
    }
    let template_id = world
        .instances
        .get(instance_id)
        .map_or(0, |i| i.template_id);
    let loc = world
        .data
        .instance_templates
        .get(template_id)
        .cloned()
        .and_then(|t| t.enter_location(|n| world.roll(n)));
    if let Some((x, y, z, heading)) = loc {
        crate::game_loop::death::teleport_player_headed(world, player, x, y, z, heading);
    }
}
