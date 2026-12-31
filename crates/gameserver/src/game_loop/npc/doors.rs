use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::door_data::DoorOpenMethod;
use data::model::components::space::{Position, RegionCell};
use data::model::door::Door;
use data::model::region::region_of;
use network::server_packets;

use data::model::ticks::ms_to_ticks;

pub(crate) fn send_door_info(world: &World, session: &ClientSession, door_oid: i32) {
    let Some(door) = world.objects.get_component::<Door>(&door_oid) else {
        return;
    };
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

pub(crate) fn door_max_hp_of(world: &World, door_oid: i32) -> i32 {
    world
        .objects
        .get_component::<Door>(&door_oid)
        .map_or(1, |d| door_max_hp(world, d))
}

pub(crate) fn door_siege(world: &World, door_oid: i32, show_hp: bool) -> server_packets::DoorSiege {
    let residence = crate::game_loop::clans::in_siege_zone(world, door_oid);
    server_packets::DoorSiege {
        residence,
        enemy: residence
            && show_hp
            && crate::game_loop::combat::pvp::active_siege_residence(world, door_oid).is_some(),
    }
}

/// An instance door copy reads its own flag; every other door reads the shared
/// collision grid.
pub(crate) fn door_open_state(world: &World, door_object: i32, door_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::space::InstanceDoorOpen>(&door_object)
        .map_or_else(|| world.geo.doors.is_open(door_id), |s| s.0)
}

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

/// The shared-grid door with `door_id`; instance copies are skipped so a global
/// open or close cannot pick one up.
pub(crate) fn find_shared_door(world: &World, door_id: i32) -> Option<i32> {
    world.door_regions.values().flatten().copied().find(|&oid| {
        world
            .objects
            .get_component::<data::model::components::space::InstanceDoorOpen>(&oid)
            .is_none()
            && has_door_id(world, oid, door_id)
    })
}

pub(crate) fn has_door_id(world: &World, oid: i32, door_id: i32) -> bool {
    let door = world.objects.get_component::<Door>(&oid);
    door.is_some_and(|d| d.door_id == door_id)
}

/// The close is tied to the auto-close seq, so a newer open or close cancels
/// it.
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

pub(crate) fn set_door_by_id(world: &mut World, door_id: i32, open: bool) {
    if let Some(oid) = find_shared_door(world, door_id) {
        if open {
            open_door(world, oid);
        } else {
            close_door(world, oid);
        }
    }
}

fn set_open_state(world: &mut World, door_object: i32, door_id: i32, open: bool) {
    let instance = crate::game_loop::helpers::instance_of(world, door_object);
    if instance != 0 {
        crate::game_loop::space::instances::open_close_door(world, instance, door_id, open);
        return;
    }
    world.geo.doors.set_open(door_id, open);
    broadcast_status(world, door_object);
}

pub(crate) fn open_door(world: &mut World, door_object: i32) {
    let Some((door_id, seq)) = world
        .objects
        .get_component_mut::<Door>(&door_object)
        .map(|d| {
            d.auto_close_seq += 1;
            (d.door_id, d.auto_close_seq)
        })
    else {
        return;
    };
    if door_open_state(world, door_object, door_id) {
        return;
    }
    set_open_state(world, door_object, door_id, true);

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
                door_object_id: door_object,
                seq,
            },
        );
    }
}

pub(crate) fn close_door(world: &mut World, door_object: i32) {
    let Some(door_id) = world
        .objects
        .get_component_mut::<Door>(&door_object)
        .map(|d| {
            d.auto_close_seq += 1;
            d.door_id
        })
    else {
        return;
    };
    if !door_open_state(world, door_object, door_id) {
        return;
    }
    set_open_state(world, door_object, door_id, false);
}

pub(crate) fn handle_door_auto_close(world: &mut World, door_oid: i32, seq: u64) {
    if world
        .comp_opt::<Door>(door_oid)
        .is_none_or(|d| d.auto_close_seq != seq)
    {
        return;
    }
    close_door(world, door_oid);
}

pub(crate) fn start_time_cycles(world: &mut World) {
    let mut doors: Vec<(i32, i32)> = Vec::new();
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
        let delay = if open { open_time } else { close_time };
        arm_door_toggle(world, door_oid, delay, random_time);
    }
}

fn arm_door_toggle(world: &mut World, door_oid: i32, mut delay: i32, random_time: i32) {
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

/// The delays are inverted relative to the first arming in
/// [`start_time_cycles`]; keep as is.
pub(crate) fn handle_door_timer_toggle(world: &mut World, door_object: i32) {
    let Some(door_id) = world
        .objects
        .get_component::<Door>(&door_object)
        .map(|d| d.door_id)
    else {
        return;
    };
    let open = world.geo.doors.is_open(door_id);
    if open {
        close_door(world, door_object);
    } else {
        open_door(world, door_object);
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
    let delay = if open_now { close_time } else { open_time };
    arm_door_toggle(world, door_object, delay, random_time);
}

#[allow(dead_code)]
pub(crate) fn open_close_by_door_id(world: &mut World, door_id: i32, open: bool) {
    let mut doors = world
        .objects
        .filter_map::<&Door, _>(|d| (d.door_id == door_id).then_some(d.object_id));
    let Some(oid) = doors.pop() else { return };
    if open {
        open_door(world, oid);
    } else {
        close_door(world, oid);
    }
}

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

pub fn register_door_collision(geo: &mut geo::GeoEngine, template: &data::door_data::DoorTemplate) {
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

#[cfg(test)]
pub fn spawn_door_for_test(world: &mut World, template: data::door_data::DoorTemplate) -> i32 {
    if let Some(geo) = std::sync::Arc::get_mut(&mut world.geo) {
        register_door_collision(geo, &template);
    }
    world.data.door_data.insert_for_test(template);
    spawn_door_at(world, world.data.door_data.doors.len() - 1)
}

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
