//! Door state changes — the port of `Door.openMe`/`closeMe`/
//! `broadcastStatusUpdate` plus the BY_TIME cycle (`startTimerOpen` /
//! `TimerOpen`) and the auto-close task. Open state lives in
//! `world.geo.doors` (the collision grid the geo queries — and the path
//! worker — read); this module flips it and broadcasts the client packets.
//! Group/child cascades are not ported (this dist declares none).

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::door_data::DoorOpenMethod;
use data::model::components::space::{Position, RegionCell};
use data::model::door::Door;
use data::model::region::region_of;
use network::server_packets;

use data::model::ticks::ms_to_ticks;

/// `Door.sendInfo(player)`: `StaticObjectInfo` + `DoorStatusUpdate` for one
/// door to one session (enter-world burst, region-cross deltas).
pub(crate) fn send_door_info(world: &World, session: &ClientSession, door_oid: i32) {
    let Some(door) = world.objects.get_component::<Door>(&door_oid) else {
        return;
    };
    // `if (isVisibleFor(player))`: a door `//setinvis` hid reaches GMs only.
    if let ClientSession::InGame(s) = session
        && crate::game_loop::space::visibility::hidden_from(world, door_oid, s.player_object_id())
    {
        return;
    }
    let Some(t) = world.data.door_data.get(door.door_id) else {
        return;
    };
    let open = door_open_state(world, door_oid, door.door_id);
    let siege = door_siege(world, door_oid, t.show_hp);
    let max_hp = door_max_hp(world, door);
    // `new StaticObjectInfo(this, player.isGM())`: a GM gets the targetable
    // form (unlike `broadcastStatusUpdate`, the residence does not count here).
    let gm = match session {
        ClientSession::InGame(s) => world
            .objects
            .get_component::<data::model::Player>(&s.player_object_id())
            .is_some_and(|p| p.is_gm(&world.data)),
        _ => false,
    };
    session.send(server_packets::static_object_info_door(
        door, t, max_hp, open, gm, siege,
    ));
    session.send(server_packets::door_status_update(
        door, max_hp, open, siege,
    ));
}

/// Java `Door.getMaxHp()` (`DoorStat.getMaxHp`): the template's `baseHpMax`
/// times the door's upgrade ratio, which `Castle.setDoorUpgrade` sets on the
/// castle's own (world) door. An instance copy is a door object of its own
/// and keeps ratio 1.
pub(crate) fn door_max_hp(world: &World, door: &Door) -> i32 {
    let base = world
        .data
        .door_data
        .get(door.door_id)
        .map_or(1, |t| t.hp_max);
    if world
        .objects
        .has_component::<data::model::components::space::InstanceDoorOpen>(&door.object_id)
    {
        return base;
    }
    base * crate::game_loop::siege::treasury::door_upgrade_ratio(world, door.door_id)
}

/// [`door_max_hp`] by object id; 1 for an object that is not a door.
pub(crate) fn door_max_hp_of(world: &World, door_oid: i32) -> i32 {
    world
        .objects
        .get_component::<Door>(&door_oid)
        .map_or(1, |d| door_max_hp(world, d))
}

/// Java `Door.getCastle()`/`getFort()` (the residence whose siege zone holds
/// the door) and `isEnemy()` (that zone active, and the door shows HP).
pub(crate) fn door_siege(world: &World, door_oid: i32, show_hp: bool) -> server_packets::DoorSiege {
    let residence = world
        .objects
        .get_component::<data::model::components::space::Position>(&door_oid)
        .is_some_and(|p| {
            world
                .data
                .zone_data
                .siege_residences_at(p.x, p.y, p.z)
                .next()
                .is_some()
        });
    server_packets::DoorSiege {
        residence,
        enemy: residence
            && show_hp
            && crate::game_loop::combat::pvp::active_siege_residence(world, door_oid).is_some(),
    }
}

/// An instance door copy reads its own [`InstanceDoorOpen`] flag; every other
/// door reads the shared collision grid (Java's single global door state).
pub(crate) fn door_open_state(world: &World, door_oid: i32, door_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::space::InstanceDoorOpen>(&door_oid)
        .map(|s| s.0)
        .unwrap_or_else(|| world.geo.doors.is_open(door_id))
}

/// `Door.broadcastStatusUpdate()`: push the new state to everyone whose
/// region block contains the door — the targetable `StaticObjectInfo` to a GM
/// and for any residence door, the plain one otherwise.
pub(crate) fn broadcast_status(world: &World, door_oid: i32) {
    let Some(door) = world.objects.get_component::<Door>(&door_oid) else {
        return;
    };
    let Some(t) = world.data.door_data.get(door.door_id) else {
        return;
    };
    let Some(region) = world.objects.get_component::<RegionCell>(&door_oid) else {
        return;
    };
    let open = door_open_state(world, door_oid, door.door_id);
    let instance = crate::game_loop::helpers::instance_of(world, door_oid);
    let siege = door_siege(world, door_oid, t.show_hp);
    let max_hp = door_max_hp(world, door);
    let plain = bytes::Bytes::from(server_packets::static_object_info_door(
        door, t, max_hp, open, false, siege,
    ));
    let targetable = bytes::Bytes::from(server_packets::static_object_info_door(
        door, t, max_hp, open, true, siege,
    ));
    let status = bytes::Bytes::from(server_packets::door_status_update(
        door, max_hp, open, siege,
    ));
    for viewer in world.players_visible_from(region.0) {
        if crate::game_loop::helpers::instance_of(world, viewer) != instance
            || crate::game_loop::space::visibility::hidden_from(world, door_oid, viewer)
        {
            continue;
        }
        let Some(cs) = world.clients.session_of_player(viewer) else {
            continue;
        };
        let gm = world
            .objects
            .get_component::<data::model::Player>(&viewer)
            .is_some_and(|p| p.is_gm(&world.data));
        cs.send(if gm || siege.residence {
            targetable.clone()
        } else {
            plain.clone()
        });
        cs.send(status.clone());
    }
}

/// `Door.openMe()`: no-op when already open; otherwise flip, broadcast, and
/// arm the auto-close (script-triggered doors with a `closeTime` shut
/// themselves — BY_TIME doors are driven by their cycle task instead).
/// The object id of the **shared-grid** door carrying `door_id`.
///
/// Door object ids are allocated dynamically, so this scans the door regions.
/// Instance door copies are skipped: they carry their own
/// [`InstanceDoorOpen`](data::model::components::space::InstanceDoorOpen) state and
/// are driven through [`crate::game_loop::space::instances::open_close_door`], so a
/// global open/close must not pick one up.
pub(crate) fn find_shared_door(world: &World, door_id: i32) -> Option<i32> {
    world.door_regions.values().flatten().copied().find(|&oid| {
        world
            .objects
            .get_component::<data::model::components::space::InstanceDoorOpen>(&oid)
            .is_none()
            && has_door_id(world, oid, door_id)
    })
}

/// Whether the object is a door carrying `door_id`, shared or an instance's.
pub(crate) fn has_door_id(world: &World, oid: i32, door_id: i32) -> bool {
    let door = world.objects.get_component::<Door>(&oid);
    door.is_some_and(|d| d.door_id == door_id)
}

/// Open the door with a given **door id** (Java `DoorData.getDoor(id).openMe()`).
pub(crate) fn open_door_by_id(world: &mut World, door_id: i32) {
    if let Some(oid) = find_shared_door(world, door_id) {
        open_door(world, oid);
    }
}

/// Open a door by id and arm a scripted close `close_ticks` later — the
/// `openDoor(id); startQuestTimer("Close_Door", …)` pattern (Pagan Temple's
/// mark-gated doors). Rides the auto-close seq, so a newer open or close
/// before the timer fires turns this close into a no-op.
pub(crate) fn open_door_timed(world: &mut World, door_id: i32, close_ticks: u64) {
    let Some(oid) = find_shared_door(world, door_id) else {
        return;
    };
    open_door(world, oid);
    if let Some(seq) = world
        .objects
        .get_component::<Door>(&oid)
        .map(|d| d.auto_close_seq)
    {
        world.scheduler.schedule(
            world.tick + close_ticks,
            ScheduledTask::DoorAutoClose {
                door_object_id: oid,
                seq,
            },
        );
    }
}

/// Open or close the door with a given **door id** (Java
/// `ClanHall.openCloseDoors` → `door.openMe()` / `closeMe()`).
pub(crate) fn set_door_by_id(world: &mut World, door_id: i32, open: bool) {
    if let Some(oid) = find_shared_door(world, door_id) {
        if open {
            open_door(world, oid);
        } else {
            close_door(world, oid);
        }
    }
}

/// Flips this very door, the shared one or an instance's own copy, and shows
/// it.
fn set_open_state(world: &mut World, door_oid: i32, door_id: i32, open: bool) {
    let instance = crate::game_loop::helpers::instance_of(world, door_oid);
    if instance != 0 {
        crate::game_loop::space::instances::open_close_door(world, instance, door_id, open);
        return;
    }
    world.geo.doors.set_open(door_id, open);
    broadcast_status(world, door_oid);
}

pub(crate) fn open_door(world: &mut World, door_oid: i32) {
    let Some((door_id, seq)) = world.objects.get_component_mut::<Door>(&door_oid).map(|d| {
        d.auto_close_seq += 1;
        (d.door_id, d.auto_close_seq)
    }) else {
        return;
    };
    if door_open_state(world, door_oid, door_id) {
        return;
    }
    set_open_state(world, door_oid, door_id, true);

    let Some((close_time, method)) = world
        .data
        .door_data
        .get(door_id)
        .map(|t| (t.close_time, t.open_method))
    else {
        return;
    };
    if close_time >= 0 && method != DoorOpenMethod::ByTime {
        let delay = ms_to_ticks(close_time * 1000);
        world.scheduler.schedule(
            world.tick + delay,
            ScheduledTask::DoorAutoClose {
                door_object_id: door_oid,
                seq,
            },
        );
    }
}

/// `Door.closeMe()`: cancels the pending auto-close (seq bump), flips,
/// broadcasts.
pub(crate) fn close_door(world: &mut World, door_oid: i32) {
    let Some(door_id) = world.objects.get_component_mut::<Door>(&door_oid).map(|d| {
        d.auto_close_seq += 1;
        d.door_id
    }) else {
        return;
    };
    if !door_open_state(world, door_oid, door_id) {
        return;
    }
    set_open_state(world, door_oid, door_id, false);
}

/// The `AutoClose` task: shut the door unless a newer open/close superseded
/// this schedule.
pub(crate) fn handle_door_auto_close(world: &mut World, door_oid: i32, seq: u64) {
    if world
        .objects
        .get_component::<Door>(&door_oid)
        .is_none_or(|d| d.auto_close_seq != seq)
    {
        return;
    }
    close_door(world, door_oid);
}

/// `Door()` constructor → `startTimerOpen()` for every BY_TIME door: arm the
/// first toggle. Initial delay is `openTime` while open / `closeTime` while
/// closed (+ a 0..randomTime spread), exactly Java's (asymmetric vs the
/// running cycle) choice.
pub(crate) fn start_time_cycles(world: &mut World) {
    let mut doors: Vec<(i32, i32)> = Vec::new(); // (door_oid, door_id)
    world
        .objects
        .for_each_mut::<&Door>(|d| doors.push((d.object_id, d.door_id)));
    for (door_oid, door_id) in doors {
        let Some((method, open_time, close_time, random_time)) = world
            .data
            .door_data
            .get(door_id)
            .map(|t| (t.open_method, t.open_time, t.close_time, t.random_time))
        else {
            continue;
        };
        if method != DoorOpenMethod::ByTime {
            continue;
        }
        let open = world.geo.doors.is_open(door_id);
        let mut delay = if open { open_time } else { close_time };
        if random_time > 0 {
            delay += world.roll(random_time);
        }
        let ticks = ms_to_ticks(delay.max(0) * 1000);
        world.scheduler.schedule(
            world.tick + ticks,
            ScheduledTask::DoorTimerToggle {
                door_object_id: door_oid,
            },
        );
    }
}

/// The `TimerOpen` task: toggle and re-arm. Post-toggle delay is
/// `closeTime` while open / `openTime` while closed (Java's `TimerOpen.run`
/// — note the inversion against `startTimerOpen`, kept as-is).
pub(crate) fn handle_door_timer_toggle(world: &mut World, door_oid: i32) {
    let Some(door_id) = world
        .objects
        .get_component::<Door>(&door_oid)
        .map(|d| d.door_id)
    else {
        return;
    };
    let open = world.geo.doors.is_open(door_id);
    if open {
        close_door(world, door_oid);
    } else {
        open_door(world, door_oid);
    }
    let Some((random_time, close_time, open_time)) = world
        .data
        .door_data
        .get(door_id)
        .map(|t| (t.random_time, t.close_time, t.open_time))
    else {
        return;
    };
    let open_now = world.geo.doors.is_open(door_id);
    let mut delay = if open_now { close_time } else { open_time };
    if random_time > 0 {
        delay += world.roll(random_time);
    }
    let ticks = ms_to_ticks(delay.max(0) * 1000);
    world.scheduler.schedule(
        world.tick + ticks,
        ScheduledTask::DoorTimerToggle {
            door_object_id: door_oid,
        },
    );
}

/// Convenience for scripts/systems: open or close a door by its template id
/// (Java `DoorData.getDoor(id).openMe()` call sites).
#[allow(dead_code)]
pub(crate) fn open_close_by_door_id(world: &mut World, door_id: i32, open: bool) {
    let mut door_oid = None;
    world.objects.for_each_mut::<&Door>(|d| {
        if d.door_id == door_id {
            door_oid = Some(d.object_id);
        }
    });
    let Some(oid) = door_oid else { return };
    if open {
        open_door(world, oid);
    } else {
        close_door(world, oid);
    }
}

/// Spawn every loaded door template as a world entity (Java `DoorData`'s
/// `spawnDoor` pass at boot) and index them by region for visibility. The
/// collision grid (`world.geo.doors`) was populated at boot in `main.rs`;
/// tests that skip that just get non-blocking doors.
pub fn spawn_doors(world: &mut World) -> usize {
    let mut placed = 0;
    for i in 0..world.data.door_data.doors.len() {
        spawn_door_at(world, i);
        placed += 1;
    }
    if placed > 0 {
        tracing::info!("DoorData: Spawned {placed} doors.");
    }
    placed
}

/// Test hook: spawn one synthetic door (template + entity + collision shape).
#[cfg(test)]
pub fn spawn_door_for_test(world: &mut World, template: data::door_data::DoorTemplate) -> i32 {
    // Collision registration needs a uniquely-held engine (tests only).
    if let Some(geo) = std::sync::Arc::get_mut(&mut world.geo) {
        geo.doors.register(
            template.id,
            template.node_x,
            template.node_y,
            template.z_min(),
            template.z_max(),
            template.open_by_default,
        );
        if !template.check_collision {
            geo.doors.ignore_collision(template.id);
        }
    }
    world.data.door_data.insert_for_test(template);
    spawn_door_at(world, world.data.door_data.doors.len() - 1)
}

/// Spawn the loaded template at `index` as a world entity and index it by
/// region — the body [`spawn_doors`] runs per template, and the one
/// [`spawn_door_for_test`] runs for the template it just appended. Returns the
/// new object id.
///
/// Takes an index rather than a `&DoorTemplate` because the spawn needs `world`
/// mutably while the template lives inside `world.data`.
fn spawn_door_at(world: &mut World, index: usize) -> i32 {
    let t = &world.data.door_data.doors[index];
    let (door_id, x, y, z, hp) = (t.id, t.x, t.y, t.z, t.hp_max);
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
        ),
    );
    world.door_regions.insert(region, object_id);
    object_id
}
