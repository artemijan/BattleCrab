//! Instance lifecycle (G27) — create a private world from a template, move
//! players in and out, and tear it down once empty. Java `InstanceManager` +
//! `Instance` (create → spawn groups; addPlayer → enter location; on the last
//! player leaving, the `<time empty>` grace period, then destroy).

use crate::data::instance_data::{ExitType, InstanceRates, ReenterType};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::quests::dispatch::{InstanceEvent, notify_instance};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::position::region_cell_of;
use crate::model::components::space::{
    InstanceDoorOpen, InstanceId, InstanceSpawn, Position, RegionCell,
};
use crate::model::door::Door;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::{World, region_of};

/// `InstanceManager.createInstance` from a template: allocate the instance,
/// spawn its default groups into it and tell the template's scripts, naming
/// `creator` (0 for none). Returns the new instance id, or `None` if the
/// template is unknown.
pub(crate) fn create_from_template(
    world: &mut World,
    template_id: i32,
    creator: i32,
) -> Option<i32> {
    world.data.instance_templates.get(template_id)?;
    let instance_id = world.instances.create(template_id);
    populate(world, instance_id, template_id, creator);
    Some(instance_id)
}

/// `new Instance(templateId, template, null)`: a scripted instance numbered
/// by its template, as the shared hunting zones' managers build at load.
/// `None` if the template is unknown or the id is already live.
pub(crate) fn create_permanent(world: &mut World, template_id: i32) -> Option<i32> {
    world.data.instance_templates.get(template_id)?;
    if !world.instances.create_with_id(template_id, template_id) {
        return None;
    }
    populate(world, template_id, template_id, 0);
    Some(template_id)
}

/// The rest of `new Instance`: duration, then doors, then the default
/// spawns, then the created hook.
fn populate(world: &mut World, instance_id: i32, template_id: i32, creator: i32) {
    let Some(template) = world.data.instance_templates.get(template_id).cloned() else {
        return;
    };
    set_duration(world, instance_id, template.duration_min);
    spawn_instance_doors(world, instance_id, &template.doors);
    for (group_idx, group) in template.groups.iter().enumerate() {
        if !group.spawn_by_default {
            continue;
        }
        for (npc_idx, npc) in group.npcs.iter().enumerate() {
            for _ in 0..npc.count {
                spawn_template_npc(world, instance_id, (template_id, group_idx, npc_idx));
            }
        }
    }
    notify_instance(world, InstanceEvent::Created, instance_id, creator);
}

/// A template spawn line: the template, the group index into its `groups`
/// and the NPC index into that group.
pub(crate) type SpawnLine = (i32, usize, usize);

/// One template spawn line into a live instance, tagged with its line so a
/// `respawnTime` brings it back here. A no-op once the instance is gone.
pub(crate) fn spawn_template_npc(
    world: &mut World,
    instance_id: i32,
    line: SpawnLine,
) -> Option<i32> {
    world.instances.get(instance_id)?;
    let spawn_id = world.next_request_seq();
    world
        .instances
        .get_mut(instance_id)?
        .respawning
        .insert(spawn_id, (line.0, line.1));
    spawn_line(world, instance_id, line, spawn_id)
}

/// The scheduled respawn of one line, unless its `Spawn` was stopped since.
pub(crate) fn handle_respawn(world: &mut World, instance_id: i32, line: SpawnLine, spawn_id: u64) {
    if world
        .instances
        .get(instance_id)
        .is_some_and(|i| i.respawning.contains_key(&spawn_id))
    {
        spawn_line(world, instance_id, line, spawn_id);
    }
}

/// `npc.getSpawn().stopRespawn()` for an instance NPC.
pub(crate) fn stop_respawn(world: &mut World, npc_oid: i32) {
    let instance_id = instance_of(world, npc_oid);
    let Some(&InstanceSpawn { spawn_id, .. }) =
        world.objects.get_component::<InstanceSpawn>(&npc_oid)
    else {
        return;
    };
    if let Some(inst) = world.instances.get_mut(instance_id) {
        inst.respawning.remove(&spawn_id);
    }
}

fn spawn_line(
    world: &mut World,
    instance_id: i32,
    (template_id, group_idx, npc_idx): SpawnLine,
    spawn_id: u64,
) -> Option<i32> {
    world.instances.get(instance_id)?;
    let group = world
        .data
        .instance_templates
        .get(template_id)?
        .groups
        .get(group_idx)?;
    let spawn = group.npcs.get(npc_idx)?.clone();
    // `NpcSpawnTemplate.getSpawnLocation`: a line without a location takes a
    // random point of a random group territory, facing anywhere.
    let (x, y, z, heading) = if !spawn.located && !group.territories.is_empty() {
        let territories = group.territories.clone();
        let territory = &territories[commons::util::rnd::get(territories.len() as i32) as usize];
        let (x, y) =
            crate::game_loop::npc::random_point_2d(&mut world.rng.borrow_mut(), territory)?;
        (x, y, world.geo.get_height(x, y, territory.mid_z()), -1)
    } else {
        (spawn.x, spawn.y, spawn.z, spawn.heading)
    };
    let oid =
        crate::game_loop::npc::spawn_npc_at_in(world, spawn.npc_id, x, y, z, heading, instance_id)?;
    world.objects.add_components(
        &oid,
        InstanceSpawn {
            template_id,
            group_idx,
            npc_idx,
            spawn_id,
        },
    );
    // `Spawn.doSpawn` shows the NPC to whoever is already inside.
    crate::game_loop::npc::introduce_npc(world, oid);
    Some(oid)
}

/// `Spawn.decreaseCount` for an instance spawn line: schedule the respawn
/// back into the same instance when the line has a `respawnTime`.
pub(crate) fn schedule_respawn(world: &mut World, npc_oid: i32) {
    let instance_id = instance_of(world, npc_oid);
    let Some(&InstanceSpawn {
        template_id,
        group_idx,
        npc_idx,
        spawn_id,
    }) = world.objects.get_component::<InstanceSpawn>(&npc_oid)
    else {
        return;
    };
    let Some(respawn_secs) = world
        .instances
        .get(instance_id)
        .filter(|i| i.respawning.contains_key(&spawn_id))
        .and_then(|_| world.data.instance_templates.get(template_id))
        .and_then(|t| t.groups.get(group_idx))
        .and_then(|g| g.npcs.get(npc_idx))
        .map(|n| n.respawn_secs)
        .filter(|&s| s > 0)
    else {
        return;
    };
    world.scheduler.schedule(
        world.tick + respawn_secs as u64 * 10,
        ScheduledTask::InstanceNpcRespawn {
            instance_id,
            template_id,
            group_idx,
            npc_idx,
            spawn_id,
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
    let tick = world.tick;
    let Some(seq) = world.instances.get_mut(instance_id).map(|inst| {
        inst.cleanup_seq += 1;
        inst.end_tick = Some(tick + minutes as u64 * 600);
        inst.cleanup_seq
    }) else {
        return;
    };
    if minutes < 1 {
        destroy(world, instance_id);
        return;
    }
    send_world_destroy_message(world, instance_id, minutes);
    let lead = if minutes <= 5 { 1 } else { 5 };
    world.scheduler.schedule(
        tick + (minutes - lead) as u64 * 600,
        ScheduledTask::InstanceCleanUp { instance_id, seq },
    );
}

/// `Instance.getRemainingTime()` in milliseconds, -1 for an instance that
/// never ends.
pub(crate) fn remaining_ms(world: &World, instance_id: i32) -> i64 {
    match world.instances.get(instance_id).and_then(|i| i.end_tick) {
        Some(end) => (end as i64 - world.tick as i64) * 100,
        None => -1,
    }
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

/// `Instance.finishInstance(delay)`: stamp the `ON_FINISH` re-entry penalty,
/// then shorten the instance's life.
pub(crate) fn finish_instance(world: &mut World, instance_id: i32, delay_min: i32) {
    if reenter_of(world, instance_id).apply == ReenterType::OnFinish {
        set_reenter_time(world, instance_id);
    }
    set_duration(world, instance_id, delay_min);
}

/// The instance's template `<reenter>` block (empty when either is gone).
fn reenter_of(world: &World, instance_id: i32) -> crate::data::instance_data::Reenter {
    world
        .instances
        .get(instance_id)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        .map(|t| t.reenter.clone())
        .unwrap_or_default()
}

/// `InstanceManager.getInstanceTime(player, id)`: the penalty end, or -1 when
/// there is none. An expired one is deleted on the way.
pub(crate) fn instance_time(world: &mut World, player: i32, template_id: i32) -> i64 {
    let Some(time) = world.instances.reenter_penalty(player, template_id) else {
        return -1;
    };
    if time <= commons::util::now_millis() {
        delete_instance_time(world, player, template_id);
        return -1;
    }
    time
}

/// `InstanceManager.deleteInstanceTime(player, id)`.
pub(crate) fn delete_instance_time(world: &mut World, player: i32, template_id: i32) {
    let _ = world.db.send(crate::db::DbCommand::DeleteInstanceTime {
        char_id: player,
        template_id,
    });
    world.instances.remove_reenter_penalty(player, template_id);
}

/// `InstanceManager.getAllInstanceTimes(player)` without its delete of the
/// expired rows, for the `&World` packet builders: the live penalties in
/// Java's map order. The expired ones go at the next mutating read.
pub(crate) fn live_instance_times(world: &World, player: i32) -> Vec<(i32, i64)> {
    let now = commons::util::now_millis();
    world
        .instances
        .reenter_penalties(player)
        .into_iter()
        .filter(|&(_, time)| time > now)
        .collect()
}

/// `InstanceManager.getPlayerInstance(player, false).getTemplateId()`, as the
/// matching and inzone packets write it: the template of the instance that
/// lets `player` in, -1 for none or a template below 0.
pub(crate) fn allowed_instance_template(world: &World, player: i32) -> i32 {
    world
        .instances
        .allowed_instance_of(player)
        .and_then(|id| world.instances.get(id))
        .map(|i| i.template_id)
        .filter(|&id| id >= 0)
        .unwrap_or(-1)
}

/// `InstanceManager.getAllInstanceTimes(player)`: the live penalties, after
/// deleting the expired ones, in Java's map order.
pub(crate) fn all_instance_times(world: &mut World, player: i32) -> Vec<(i32, i64)> {
    let now = commons::util::now_millis();
    let all = world.instances.reenter_penalties(player);
    for &(id, time) in &all {
        if time <= now {
            delete_instance_time(world, player, id);
        }
    }
    all.into_iter().filter(|&(_, time)| time > now).collect()
}

/// `Instance.setReenterTime()`: the template's next re-entry time, stamped on
/// everyone the instance let in. A template whose reenter block has no resets
/// stamps -1, as Java's does.
pub(crate) fn set_reenter_time(world: &mut World, instance_id: i32) {
    let time = reenter_of(world, instance_id).calculate(commons::util::now_millis());
    let Some(inst) = world.instances.get(instance_id) else {
        return;
    };
    let template_id = inst.template_id;
    let mut allowed: Vec<i32> = inst.allowed.iter().copied().collect();
    allowed.sort_unstable();
    if template_id == -1 && time > 0 {
        return;
    }
    for &player in &allowed {
        let _ = world.db.send(crate::db::DbCommand::StoreInstanceTime {
            char_id: player,
            template_id,
            time,
        });
    }
    let param = if world
        .data
        .instance_templates
        .instance_name(template_id)
        .is_some()
    {
        server_packets::SmParam::InstanceName(template_id)
    } else {
        let name = world
            .data
            .instance_templates
            .get(template_id)
            .and_then(|t| t.name.clone())
            .unwrap_or_default();
        server_packets::SmParam::Text(name)
    };
    for player in allowed {
        world
            .instances
            .set_reenter_penalty(player, template_id, time);
        crate::game_loop::helpers::send_sm_to_player(
            world,
            player,
            server_packets::sm_ids::INSTANCE_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED_YOU_CAN_CHECK_THE_NEXT_POSSIBLE_ENTRY_TIME_WITH_INSTANCEZONE,
            std::slice::from_ref(&param),
        );
    }
}

/// Spawn this instance's private door copies from the template's doorlist (Java
/// the instance clones its own door instances). Each copy carries its own
/// [`InstanceDoorOpen`] state — starting at the door template's default — so
/// concurrent instances toggle independently of the shared collision grid.
fn spawn_instance_doors(
    world: &mut World,
    instance_id: i32,
    doors: &[crate::data::instance_data::TemplateDoor],
) {
    for door in doors {
        let door_id = door.id;
        let Some(t) = world.data.door_data.get(door_id) else {
            continue;
        };
        // The instance node's `<openStatus>` merges over the door template's.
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
        world
            .door_regions
            .entry(region)
            .or_default()
            .push(object_id);
        world.instances.record_door(instance_id, object_id);
    }
}

/// Open or close one of an instance's private doors (Java
/// `Instance.openCloseDoor`): flip the copy's own state and broadcast the new
/// look to the instance's players.
pub(crate) fn open_close_door(world: &mut World, instance_id: i32, door_id: i32, open: bool) {
    let Some(door_oid) = door_copy(world, instance_id, door_id) else {
        return;
    };
    if let Some(state) = world
        .objects
        .get_component_mut::<InstanceDoorOpen>(&door_oid)
    {
        state.0 = open;
    }
    broadcast_instance_door(world, instance_id, door_oid);
}

/// `Instance.getDoor(doorId).isOpen()`; a missing door reads closed.
pub(crate) fn is_door_open(world: &World, instance_id: i32, door_id: i32) -> bool {
    door_copy(world, instance_id, door_id)
        .is_some_and(|oid| crate::game_loop::npc::doors::door_open_state(world, oid, door_id))
}

/// The object id of an instance's copy of `door_id`.
fn door_copy(world: &World, instance_id: i32, door_id: i32) -> Option<i32> {
    world
        .instances
        .get(instance_id)?
        .doors
        .iter()
        .copied()
        .find(|oid| {
            world
                .objects
                .get_component::<Door>(oid)
                .is_some_and(|d| d.door_id == door_id)
        })
}

/// Push a door copy's `StaticObjectInfo` + `DoorStatusUpdate` to the instance.
fn broadcast_instance_door(world: &World, instance_id: i32, door_oid: i32) {
    let Some(door) = world.objects.get_component::<Door>(&door_oid) else {
        return;
    };
    let Some(t) = world.data.door_data.get(door.door_id) else {
        return;
    };
    let Some(region) = region_cell_of(world, door_oid) else {
        return;
    };
    let open = crate::game_loop::npc::doors::door_open_state(world, door_oid, door.door_id);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance_id,
        &server_packets::static_object_info_door(door, t, open, false),
    );
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance_id,
        &server_packets::door_status_update(door, t, open),
    );
}

/// Spawn a named (non-`spawnByDefault`) group into a live instance and return
/// the spawned NPC object ids (Java `Instance.spawnGroup`). Each NPC is tagged
/// into the instance and recorded for teardown.
pub(crate) fn spawn_group(world: &mut World, instance_id: i32, group_name: &str) -> Vec<i32> {
    let Some(template_id) = world.instances.get(instance_id).map(|i| i.template_id) else {
        return Vec::new();
    };
    spawn_group_of(world, instance_id, template_id, group_name)
}

/// `spawnGroup.spawnAll(instance)` for every group of that name in
/// `template_id`, which may be another template than the instance's own (the
/// Dream Dungeon's Cat Guild's Lair, 999999, spawned into the dungeons).
pub(crate) fn spawn_group_of(
    world: &mut World,
    instance_id: i32,
    template_id: i32,
    group_name: &str,
) -> Vec<i32> {
    let Some(template) = world.data.instance_templates.get(template_id).cloned() else {
        return Vec::new();
    };
    let mut spawned = Vec::new();
    for (group_idx, group) in template.groups.iter().enumerate() {
        // `SpawnTemplate.getGroupsByName` ignores case.
        if !group.name.eq_ignore_ascii_case(group_name) {
            continue;
        }
        // `NpcSpawnTemplate.spawn`: `count` spawns of each line.
        for (npc_idx, npc) in group.npcs.iter().enumerate() {
            for _ in 0..npc.count {
                spawned.extend(spawn_template_npc(
                    world,
                    instance_id,
                    (template_id, group_idx, npc_idx),
                ));
            }
        }
    }
    spawned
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
    let oid = crate::game_loop::npc::spawn_npc_at_in(world, npc_id, x, y, z, heading, instance_id)?;
    crate::game_loop::npc::introduce_npc(world, oid);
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
    let loc = world
        .data
        .instance_templates
        .get(template_id)
        .cloned()
        .and_then(|t| t.enter_location(|n| world.roll(n)));
    enter_at(world, player, instance_id, loc);
}

/// `player.teleToLocation(loc, instance)`: into `instance_id` at `loc`
/// (nowhere, for none). An enter hook that ejects the player keeps them out.
pub(crate) fn enter_at(
    world: &mut World,
    player: i32,
    instance_id: i32,
    loc: Option<(i32, i32, i32)>,
) {
    if world.instances.get(instance_id).is_none() {
        return;
    }
    // A player with no Position cannot have entered; the origin fallback is
    // unreachable in practice and only keeps the return location total.
    let ret = pos_of(world, player).unwrap_or((0, 0, 0));
    world.instances.add_member(instance_id, player, ret);
    world
        .objects
        .add_components(&player, InstanceId(instance_id));
    remove_player_buff(world, instance_id, player);
    notify_instance(world, InstanceEvent::Enter, instance_id, player);
    if instance_of(world, player) != instance_id {
        return;
    }
    if let Some(loc) = loc {
        crate::game_loop::death::teleport_player(world, player, loc.0, loc.1, loc.2);
    }
}

/// `InstanceTemplate.removePlayerBuff`, run by `onInstanceChange` as the
/// player enters: the player, their servitors and pet. `ALL` is
/// `stopAllEffectsExceptThoseThatLastThroughDeath`.
///
/// Port gap: the `WHITELIST`/`BLACKLIST` sweep needs `isIrreplaceableBuff`,
/// which the skill table folds into `stay_after_death`, so those two types
/// remove nothing. No Essence instance uses them.
fn remove_player_buff(world: &mut World, instance_id: i32, player: i32) {
    let Some(kind) = world
        .instances
        .get(instance_id)
        .and_then(|inst| world.data.instance_templates.get(inst.template_id))
        .map(|t| t.remove_buff.clone())
    else {
        return;
    };
    if kind != crate::data::instance_data::RemoveBuffType::All {
        return;
    }
    let mut affected = vec![player];
    affected.extend(crate::game_loop::servitor::all_servitors(world, player));
    affected.extend(crate::game_loop::servitor::pet::pet_of(world, player));
    for oid in affected {
        crate::game_loop::death::player_death::stop_all_effects_except_those_that_last_through_death(world, oid);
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

/// Send a player out of their instance (Java the exit location: `ORIGIN` sends
/// them back to where they entered, a fixed exit to that spot). Arms the
/// empty-destroy timer when the last member leaves.
pub(crate) fn exit(world: &mut World, player: i32) {
    if let Some((x, y, z)) = leave(world, player).flatten() {
        crate::game_loop::death::teleport_player(world, player, x, y, z);
    }
}

/// `player.teleToLocation(loc, null)`: out of whatever instance the player is
/// in (no exit-location move), then to `loc` in the open world.
pub(crate) fn exit_to(world: &mut World, player: i32, loc: (i32, i32, i32)) {
    leave(world, player);
    crate::game_loop::death::teleport_player(world, player, loc.0, loc.1, loc.2);
}

/// `Instance.removePlayer` for the player's current instance: drop them, run
/// the leave hook and arm the empty-destroy timer when they were the last.
/// `None` when they were in no instance, else where the template sends them.
pub(crate) fn leave(world: &mut World, player: i32) -> Option<Option<(i32, i32, i32)>> {
    let instance_id = instance_of(world, player);
    if instance_id == 0 {
        return None;
    }
    let (template_id, dest) = leave_instance(world, player, instance_id);
    notify_instance(world, InstanceEvent::Leave, instance_id, player);

    if world.instances.member_count(instance_id) == 0 {
        // `Instance.removePlayer`: a zero duration or zero empty time tears
        // down at once (next tick here), a positive empty time after that
        // grace, and -1 never. A bare instance has no template and goes at once.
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
            world.scheduler.schedule(
                world.tick + delay.max(1),
                ScheduledTask::InstanceEmptyCheck { instance_id },
            );
        }
    }
    Some(dest)
}

/// `InstanceEmptyCheck`: destroy the instance if it is still empty (a member may
/// have re-entered during the grace period).
pub(crate) fn handle_empty_check(world: &mut World, instance_id: i32) {
    if world.instances.member_count(instance_id) == 0 {
        destroy(world, instance_id);
    }
}

/// Tear an instance down: oust any members still inside, despawn its NPCs, and
/// drop its bookkeeping (Java `Instance.destroy` teleports players out first).
pub(crate) fn destroy(world: &mut World, instance_id: i32) {
    notify_instance(world, InstanceEvent::Destroy, instance_id, 0);
    let members: Vec<i32> = world
        .instances
        .get(instance_id)
        .map(|i| i.members.keys().copied().collect())
        .unwrap_or_default();
    // Java stamps before ousting anyone, so `_allowed` is still whole.
    if let Some(t) = world
        .instances
        .get(instance_id)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        && t.empty_destroy_min > 0
        && t.reenter.apply == ReenterType::OnFinish
    {
        set_reenter_time(world, instance_id);
    }
    for member in members {
        exit(world, member);
    }
    let npcs = world
        .instances
        .get(instance_id)
        .map(|i| i.npcs.clone())
        .unwrap_or_default();
    for npc_oid in npcs {
        crate::game_loop::npc::despawn_npc_by_oid(world, npc_oid);
    }
    let doors = world
        .instances
        .get(instance_id)
        .map(|i| i.doors.clone())
        .unwrap_or_default();
    for door_oid in doors {
        despawn_instance_door(world, instance_id, door_oid);
    }
    world.instances.destroy(instance_id);
}

/// `Instance.despawnGroup(name)`: delete the NPCs every group of that name
/// spawned and stop their lines respawning (`NpcSpawnTemplate.despawn`, which
/// reaches the dead ones too).
/// `Instance.getNpcsOfGroup(name)`: the NPCs the named group spawned that
/// are still in the world, dead or alive.
pub(crate) fn npcs_of_group(world: &World, instance_id: i32, group_name: &str) -> Vec<i32> {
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
            world.objects.has_component::<crate::model::npc::Npc>(oid)
                && world
                    .objects
                    .get_component::<InstanceSpawn>(oid)
                    .filter(|s| s.template_id == inst.template_id)
                    .and_then(|s| template.groups.get(s.group_idx))
                    .is_some_and(|g| g.name.eq_ignore_ascii_case(group_name))
        })
        .collect()
}

/// The name of the template group an instance NPC was spawned from
/// (`npc.getSpawn().getNpcSpawnTemplate().getGroup().getName()`).
pub(crate) fn group_name_of(world: &World, npc: i32) -> Option<String> {
    let &InstanceSpawn {
        template_id,
        group_idx,
        ..
    } = world.objects.get_component::<InstanceSpawn>(&npc)?;
    Some(
        world
            .data
            .instance_templates
            .get(template_id)?
            .groups
            .get(group_idx)?
            .name
            .clone(),
    )
}

pub(crate) fn despawn_group(world: &mut World, instance_id: i32, group_name: &str) {
    let Some(inst) = world.instances.get(instance_id) else {
        return;
    };
    let Some(template) = world.data.instance_templates.get(inst.template_id) else {
        return;
    };
    let in_group = |(t, g): (i32, usize)| {
        t == inst.template_id
            && template
                .groups
                .get(g)
                .is_some_and(|g| g.name.eq_ignore_ascii_case(group_name))
    };
    let stopped: Vec<u64> = inst
        .respawning
        .iter()
        .filter(|&(_, &line)| in_group(line))
        .map(|(&id, _)| id)
        .collect();
    let npcs: Vec<i32> = inst
        .npcs
        .iter()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<InstanceSpawn>(oid)
                .is_some_and(|s| in_group((s.template_id, s.group_idx)))
        })
        .collect();
    if let Some(inst) = world.instances.get_mut(instance_id) {
        for id in stopped {
            inst.respawning.remove(&id);
        }
    }
    for npc_oid in npcs {
        crate::game_loop::npc::despawn_npc_by_oid(world, npc_oid);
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
        crate::game_loop::npc::despawn_npc_by_oid(world, npc_oid);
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
    if let Some(ids) = world.door_regions.get_mut(&region) {
        ids.retain(|&id| id != door_oid);
    }
    world.objects.despawn(&door_oid);
}

/// `Instance.onDeath`: start the eject clock for a player who died inside an
/// instance.
///
/// Java warns first (`IF_YOU_ARE_NOT_RESURRECTED_WITHIN_S1_MINUTE_S…`) and
/// schedules a task that re-checks `isDead()` when it fires — so a resurrection
/// cancels the eject implicitly rather than by cancelling the task. The port
/// keeps that shape: the scheduled task re-reads the death state, which is also
/// why nothing has to be cancelled when the player is raised, teleported out,
/// or logs off.
///
/// The time is the template's `<time eject>` (Valakas' Temple's 5), else
/// `EjectDeadPlayerTime`. `0` disables the eject, as Java's `> 0` guard does,
/// and a player on an event is never armed.
pub(crate) fn arm_eject_on_death(world: &mut World, player: i32) {
    let instance_id = instance_of(world, player);
    if instance_id == 0 {
        return;
    }
    let default_min = world.cfg.general.eject_dead_player_time_min;
    let Some(minutes) = world
        .instances
        .get(instance_id)
        .and_then(|inst| world.data.instance_templates.get(inst.template_id))
        .map(|t| t.eject_time(default_min))
    else {
        return;
    };
    if crate::game_loop::events::arena::is_on_event(world, player) || minutes <= 0 {
        return;
    }
    crate::game_loop::helpers::send_sm_to_player(
        world,
        player,
        crate::network::server_packets::sm_ids::IF_YOU_ARE_NOT_RESURRECTED_WITHIN_S1_MINUTES_YOU_WILL_BE_EXPELLED,
        &[crate::network::server_packets::SmParam::Int(minutes)],
    );
    world.scheduler.schedule(
        world.tick + (minutes as u64) * 600,
        ScheduledTask::InstanceEjectDead {
            player_object_id: player,
        },
    );
}

/// `Instance.onDeath`'s scheduled body: expel the player **if still dead**.
///
/// The liveness re-check is the whole cancellation mechanism — Java never
/// cancels this task either, it just finds `isDead()` false and does nothing.
pub(crate) fn handle_eject_dead(world: &mut World, player: i32) {
    if !crate::game_loop::helpers::is_dead(world, player) {
        return;
    }
    if instance_of(world, player) == 0 {
        return;
    }
    exit(world, player);
}

/// Java `PlayerVariables.INSTANCE_RESTORE`.
const INSTANCE_RESTORE_VAR: &str = "INSTANCE_RESTORE";

/// `Instance.onPlayerLogout` — the half that decides where a player who logs
/// out inside an instance wakes up.
///
/// `RestorePlayerInstance` **on** (this dist): record the instance id in a
/// player variable and leave their position alone, so the next login can put
/// them back. **Off**: Java moves them to the instance's exit location, because
/// the instance will not be there when they return and the stored coordinates
/// would otherwise drop them into empty geometry.
///
/// Note this is *not* `exit()` — Java calls `removePlayer` and sets the
/// location directly, without the teleport packets or the empty-destroy arming
/// that a live exit does. The player is leaving the world in the same breath.
pub(crate) fn on_player_logout(world: &mut World, player: i32) {
    let instance_id = instance_of(world, player);
    if instance_id == 0 {
        return;
    }
    if world.cfg.general.restore_player_instance {
        if let Some(vars) = world
            .objects
            .get_component_mut::<crate::model::components::player::PlayerVariables>(&player)
        {
            vars.0
                .insert(INSTANCE_RESTORE_VAR.to_string(), instance_id.to_string());
        }
        return;
    }
    // Off: park them at the exit location so the stored position is somewhere
    // that still exists next time.
    let (_, dest) = leave_instance(world, player, instance_id);
    if let Some((x, y, z)) = dest
        && let Some(pos) = world
            .objects
            .get_component_mut::<crate::model::components::space::Position>(&player)
    {
        pos.x = x;
        pos.y = y;
        pos.z = z;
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
        .get_component::<crate::model::components::player::PlayerVariables>(&player)
        .and_then(|v| v.0.get(INSTANCE_RESTORE_VAR).cloned());
    let Some(raw) = stored else { return };
    // Consumed whatever happens, matching Java's unconditional `vars.remove`.
    if let Some(vars) = world
        .objects
        .get_component_mut::<crate::model::components::player::PlayerVariables>(&player)
    {
        vars.0.remove(INSTANCE_RESTORE_VAR);
    }
    if !world.cfg.general.restore_player_instance {
        return;
    }
    let Ok(instance_id) = raw.parse::<i32>() else {
        return;
    };
    if world.instances.get(instance_id).is_none() {
        return;
    }
    let ret = pos_of(world, player).unwrap_or((0, 0, 0));
    world.instances.add_member(instance_id, player, ret);
    world
        .objects
        .add_components(&player, InstanceId(instance_id));
    notify_instance(world, InstanceEvent::Enter, instance_id, player);
}

/// The `<rates>` of the instance `object_id` is in (Java
/// `getInstanceWorld()` and its template's rates), `None` outside any.
pub(crate) fn rates_of(world: &World, object_id: i32) -> Option<InstanceRates> {
    let instance = world.instances.get(instance_of(world, object_id))?;
    Some(
        world
            .data
            .instance_templates
            .get(instance.template_id)
            .map(|t| t.rates)
            .unwrap_or_default(),
    )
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
fn group_mask(template: &crate::data::instance_data::InstanceTemplate, party_size: i32) -> i32 {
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
    template: &crate::data::instance_data::InstanceTemplate,
    player: i32,
) -> Option<Vec<i32>> {
    let mask = group_mask(template, world.cfg.character.alt_party_max_members as i32);
    if mask == 0 {
        return None;
    }
    let party = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&player)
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

/// `InstanceTemplate.validateConditions`: every condition in order, each
/// testing the group's members (or only its first, for a leader-only one)
/// until one fails. The failure is told by [`condition_failed`].
///
/// Java forces leader-only on `GroupMin`, `GroupMax`, `Party`, `PartyLeader`,
/// `CommandChannel`, `CommandChannelLeader` and `NoParty`; `Level`,
/// `Reenter` and `Distance` take the template's `onlyLeader`. `Distance`
/// measures from `npc`, the NPC the entry came through. A type the
/// datapack doesn't use refuses entry.
fn validate_conditions(
    world: &mut World,
    template: &crate::data::instance_data::InstanceTemplate,
    group: &[i32],
    npc: i32,
    html: &mut Option<String>,
) -> bool {
    use crate::game_loop::party::command_channel as cc;
    use server_packets::sm_ids;
    let channel_of = |world: &World, p: i32| {
        cc::party_id_of(world, p).and_then(|party| cc::cc_id_of_party(world, party))
    };
    for c in &template.conditions {
        let leader_only = match c.kind.as_str() {
            "Level" | "Reenter" | "Distance" => c.only_leader,
            _ => true,
        };
        let members: &[i32] = if leader_only { &group[..1] } else { group };
        for &member in members {
            // The test, and its system message with whether it names `member`.
            let (passed, message, named) = match c.kind.as_str() {
                "Level" => {
                    let max_level = world.cfg.character.maximum_player_level;
                    let min = c.int_param("min").unwrap_or(1).min(max_level);
                    let max = c.int_param("max").unwrap_or(i32::MAX).min(max_level);
                    let level = crate::game_loop::helpers::level_of(world, member).unwrap_or(0);
                    (
                        level >= min && level <= max,
                        Some(sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY),
                        true,
                    )
                }
                "Reenter" => {
                    let instance_id = c.int_param("instanceId").unwrap_or(template.id);
                    (
                        commons::util::now_millis() > instance_time(world, member, instance_id),
                        Some(sm_ids::C1_CANNOT_ENTER_YET),
                        true,
                    )
                }
                "Distance" => {
                    let distance = c.int_param("distance").unwrap_or(1000);
                    (
                        crate::geo::distance::inside_radius_3d(
                            world,
                            member,
                            npc,
                            f64::from(distance),
                        ),
                        Some(sm_ids::C1_IS_TOO_FAR_FROM_THE_INSTANCE_ZONE_ENTRANCE),
                        true,
                    )
                }
                "GroupMin" => (
                    group.len() as i32 >= c.int_param("limit").unwrap_or(0),
                    Some(sm_ids::YOU_MUST_HAVE_A_MINIMUM_OF_S1_PEOPLE_TO_ENTER_THIS_INSTANCE_ZONE),
                    false,
                ),
                "GroupMax" => (
                    group.len() as i32 <= c.int_param("limit").unwrap_or(0),
                    Some(sm_ids::YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT),
                    false,
                ),
                "Party" => (
                    cc::party_id_of(world, member).is_some(),
                    Some(sm_ids::YOU_ARE_NOT_IN_A_PARTY_SO_YOU_CANNOT_ENTER),
                    false,
                ),
                "PartyLeader" => (
                    crate::game_loop::party::party_members(world, member)
                        .is_some_and(|m| m.first() == Some(&member)),
                    Some(sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER),
                    false,
                ),
                "CommandChannel" => (
                    channel_of(world, member).is_some(),
                    Some(sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_ARE_NOT_ASSOCIATED_WITH_THE_CURRENT_COMMAND_CHANNEL),
                    false,
                ),
                "CommandChannelLeader" => (
                    channel_of(world, member)
                        .and_then(|id| world.command_channels.get(&id))
                        .is_some_and(|c| c.leader == member),
                    Some(sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER),
                    false,
                ),
                // `ConditionNoParty` sets no message.
                "NoParty" => (
                    !world
                        .objects
                        .has_component::<crate::model::components::social::PartyRef>(&member),
                    None,
                    false,
                ),
                other => {
                    tracing::warn!(
                        "Instance {}: entry condition {other} is not ported; entry refused.",
                        template.id
                    );
                    return false;
                }
            };
            if !passed {
                let params = match c.kind.as_str() {
                    "GroupMin" => vec![server_packets::SmParam::Int(
                        c.int_param("limit").unwrap_or(0),
                    )],
                    _ if named => vec![server_packets::SmParam::Text(
                        crate::game_loop::helpers::player_name_or_empty(world, member),
                    )],
                    _ => Vec::new(),
                };
                condition_failed(world, c, group, member, leader_only, message, &params, html);
                return false;
            }
        }
    }
    true
}

/// `Condition.sendMessage`: the condition's `html` to the group's first
/// member (and nothing else unless `showMessageAndHtml`), else its `message`
/// text, else its system message, to `member` alone for a leader-only
/// condition and to the whole group otherwise.
#[allow(clippy::too_many_arguments)]
fn condition_failed(
    world: &mut World,
    c: &crate::data::instance_data::EnterCondition,
    group: &[i32],
    member: i32,
    leader_only: bool,
    message: Option<i16>,
    params: &[server_packets::SmParam],
    html: &mut Option<String>,
) {
    if let Some(file) = c.params.get("html") {
        *html = Some(file.clone());
        if !c.show_message_and_html {
            return;
        }
    }
    let to: &[i32] = if leader_only { &[member] } else { group };
    if let Some(text) = c.params.get("message") {
        for &p in to {
            crate::game_loop::helpers::send_message_to_player(world, p, text);
        }
        return;
    }
    if let Some(id) = message {
        for &p in to {
            crate::game_loop::helpers::send_sm_to_player(world, p, id, params);
        }
    }
}

/// `InstanceScript.enterInstance`: re-enter the instance that already lets the
/// player in, or create one from `template_id` for the player's enter group
/// and move them all in, stamping the `ON_ENTER` re-entry penalty. Returns the
/// instance entered. None of the ported conditions has a success effect to
/// apply.
pub(crate) fn enter_instance(
    world: &mut World,
    player: i32,
    npc: i32,
    template_id: i32,
    html: &mut Option<String>,
) -> Option<i32> {
    use server_packets::sm_ids;
    if let Some(instance_id) = world.instances.allowed_instance_of(player) {
        if world.instances.get(instance_id).map(|i| i.template_id) != Some(template_id) {
            let name = crate::game_loop::helpers::player_name_or_empty(world, player);
            crate::game_loop::helpers::send_sm_to_player(
                world,
                player,
                sm_ids::YOU_CANNOT_ENTER_AS_C1_IS_IN_ANOTHER_INSTANCE_ZONE,
                &[server_packets::SmParam::Text(name)],
            );
            return None;
        }
        teleport_in(world, player, instance_id);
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
        && !validate_conditions(world, &template, &group, npc, html)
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
    // Essence names the first member found inside another instance, or the
    // first still holding a re-entry penalty for this template.
    for &member in &group {
        let msg = if world.instances.allowed_instance_of(member).is_some() {
            sm_ids::YOU_CANNOT_ENTER_AS_C1_IS_IN_ANOTHER_INSTANCE_ZONE
        } else if instance_time(world, member, template_id) > 0 {
            sm_ids::C1_CANNOT_ENTER_YET
        } else {
            continue;
        };
        let name = crate::game_loop::helpers::player_name_or_empty(world, member);
        for &m in &group {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                m,
                msg,
                &[server_packets::SmParam::Text(name.clone())],
            );
        }
        return None;
    }
    let instance_id = create_from_template(world, template_id, player)?;
    for &member in &group {
        world.instances.add_allowed(instance_id, member);
        teleport_in(world, member, instance_id);
    }
    if template.reenter.apply == ReenterType::OnEnter {
        set_reenter_time(world, instance_id);
    }
    Some(instance_id)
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
    if let Some((x, y, z)) = loc {
        crate::game_loop::death::teleport_player(world, player, x, y, z);
    }
}
