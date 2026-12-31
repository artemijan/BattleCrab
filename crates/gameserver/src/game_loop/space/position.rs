use crate::game_loop::helpers;
use commons::number::ToNumber;
use data::model::components;
use data::model::components::space::{PathWait, Position, RegionCell};
use data::model::region::RegionKey;
use data::model::skill::effects::FlyTiming;

use data::model::Player;

use crate::game_loop::world::World;
use network::server_packets;

use crate::game_loop::net::broadcast;
use data::model;

pub(crate) mod move_to;
pub(crate) mod reported;
pub(crate) mod requests;

/// The GM click-to-move latch; `true` when the click was consumed. Charge mode
/// alone stays on after the click, until "Normal mode" turns it off.
fn take_admin_tele_mode(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    client_id: u32,
) -> bool {
    let mode = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(data::enums::AdminTeleportType::Normal, |p| p.tele_mode);
    let (x, y, z) = dest;
    match mode {
        data::enums::AdminTeleportType::Normal => return false,
        data::enums::AdminTeleportType::ZonePoint => {
            crate::game_loop::admin::zone_build::add_point(world, object_id, client_id, dest);
            helpers::send_action_failed(world, client_id);
            return true;
        }
        data::enums::AdminTeleportType::Demonic => {
            helpers::send_action_failed(world, client_id);
            crate::game_loop::death::teleport_player(world, object_id, x, y, z);
            set_tele_mode(world, object_id, data::enums::AdminTeleportType::Normal);
        }
        data::enums::AdminTeleportType::Sayune => {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::ex_fly_move(
                    object_id,
                    server_packets::SAYUNE_ONE_WAY_LOC,
                    -1,
                    &[(-1, x, y, z)],
                ),
            );
            set_xyz(world, object_id, dest);
            broadcast::broadcast_to_others(
                world,
                object_id,
                &server_packets::ex_fly_move_broadcast(
                    object_id,
                    server_packets::SAYUNE_ONE_WAY_LOC,
                    -1,
                    dest,
                    dest,
                ),
            );
            set_tele_mode(world, object_id, data::enums::AdminTeleportType::Normal);
        }
        data::enums::AdminTeleportType::Charge => {
            // The position is set before the packets on purpose, so the fly
            // packet carries the destination as its origin; the client flies
            // there anyway.
            let Some(pos) = maybe_position(world, object_id) else {
                return true;
            };
            let skill_use = world
                .objects
                .get_component::<Player>(&object_id)
                .map_or_default(|p| {
                    let mut at = pos;
                    at.x = x;
                    at.y = y;
                    at.z = z;
                    server_packets::magic_skill_use(
                        p,
                        &at,
                        (object_id, x, y, z),
                        world
                            .objects
                            .get_component::<data::model::components::space::GroundSkillTarget>(
                                &object_id,
                            )
                            .map(|g| (g.x, g.y, g.z)),
                        CHARGE_SKILL_ID,
                        CHARGE_SKILL_LEVEL,
                        500,
                        -1,
                        0,
                    )
                });
            slide_to(world, object_id, dest, data::enums::FlyType::Charge);
            broadcast::broadcast_including_self(world, object_id, &skill_use);
            let launched = server_packets::magic_skill_launched(
                object_id,
                CHARGE_SKILL_ID,
                CHARGE_SKILL_LEVEL,
                &[object_id],
            );
            broadcast::broadcast_including_self(world, object_id, &launched);
            helpers::send_action_failed(world, client_id);
        }
    }
    true
}

const CHARGE_SKILL_ID: i32 = 30012;
const CHARGE_SKILL_LEVEL: i32 = 10;

fn set_tele_mode(world: &mut World, object_id: i32, mode: data::enums::AdminTeleportType) {
    world.comp_edit(object_id, |p: &mut Player| p.tele_mode = mode);
}

/// The point `reach` from `origin` at angle π + heading + course: a course of π
/// is straight ahead, 0 straight behind.
pub(crate) fn heading_offset(
    origin: &components::space::Position,
    heading: i32,
    course: f64,
    reach: f64,
) -> (i32, i32, i32) {
    let radian = crate::game_loop::skills::affect::heading_to_degree(heading).to_radians();
    let angle = std::f64::consts::PI + radian + course;
    (
        origin.x + (angle.cos() * reach).to_i32(),
        origin.y + (angle.sin() * reach).to_i32(),
        origin.z,
    )
}

/// Moves a creature without a teleport and lets clients animate the slide; a
/// player's next position report is not snapped back.
pub(crate) fn slide_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: data::enums::FlyType,
) {
    slide_to_timed(world, object_id, dest, fly_type, FlyTiming::default());
}

pub(crate) fn slide_to_timed(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) {
    let Some(from) = maybe_position(world, object_id) else {
        return;
    };
    set_position(world, object_id, dest);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.blink_active = true;
    }
    // Drop any walk in flight, or the mover keeps interpolating from the new
    // point toward the old destination.
    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::fly_to_location_timed(
            object_id,
            (from.x, from.y, from.z),
            dest,
            fly_type,
            timing,
        ),
    );
    carry_region_and_zones(world, object_id);
}

pub(crate) fn set_xyz(world: &mut World, object_id: i32, dest: (i32, i32, i32)) {
    set_position(world, object_id, dest);
    carry_region_and_zones(world, object_id);
}

fn carry_region_and_zones(world: &mut World, object_id: i32) {
    if world.objects.has_component::<Player>(&object_id) {
        super::visibility::update_region(world, object_id);
    } else {
        super::visibility::update_npc_region(world, object_id);
    }
    super::zones::revalidate_zone(world, object_id, false);
}

pub(crate) fn pos_of(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    crate::game_loop::space::distance::position_of(world, object_id)
}

/// Teleport semantics: writes the position only, with no region re-index,
/// knownlist update or packet. The caller must do those, or the object shows to
/// the wrong people or to no one.
pub(crate) fn set_position(world: &mut World, object_id: i32, place: (i32, i32, i32)) {
    write_position(world, object_id, place);
    reported::placed_by_server(world, object_id, place);
}

pub(crate) fn write_position(world: &mut World, object_id: i32, (x, y, z): (i32, i32, i32)) {
    world.comp_edit(object_id, |p: &mut components::space::Position| {
        (p.x, p.y, p.z) = (x, y, z);
    });
}

pub(crate) fn set_position_heading(
    world: &mut World,
    object_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) {
    if let Some(p) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        p.x = x;
        p.y = y;
        p.z = z;
        p.heading = heading;
    }
    reported::placed_by_server(world, object_id, (x, y, z));
}

pub(crate) fn move_speed(world: &World, object_id: i32) -> Option<f64> {
    let speeds = world.comp_opt::<components::stats::Speeds>(object_id)?;
    Some(speeds.move_speed())
}

/// A path search still out counts as moving: its request is dropped, so the
/// late reply cannot start the walk after the stop.
pub(crate) fn stop_movement(world: &mut World, object_id: i32) {
    take_pawn_offset(world, object_id);
    let moving = is_moving(world, object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    if !moving {
        return;
    }
    stop_move_at(world, object_id, None);
}

pub(crate) fn is_moving(world: &World, object_id: i32) -> bool {
    world.has::<components::space::Movement>(object_id) || world.has::<PathWait>(object_id)
}

pub(crate) fn stop_if_halted(world: &mut World, object_id: i32) {
    use components::{space::Movement, stats::Speeds};
    let is_still = |s: &Speeds| s.move_speed() <= 0.0;
    if world.has::<Movement>(object_id) && world.comp_is(object_id, is_still) {
        stop_move_at(world, object_id, None);
    }
}

pub(crate) fn stop_move_at(world: &mut World, object_id: i32, loc: Option<(i32, i32, i32)>) {
    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursor_key_movement = false;
    }
    if let Some(loc) = loc {
        set_position(world, object_id, loc);
        carry_region_and_zones(world, object_id);
        super::zones::revalidate_zone(world, object_id, true);
    }
    if let Some(pos) = maybe_position(world, object_id) {
        broadcast::broadcast_including_self(
            world,
            object_id,
            &server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading),
        );
    }
}

fn take_pawn_offset(world: &mut World, object_id: i32) -> i32 {
    if let Some(ai) = world
        .objects
        .get_component_mut::<data::model::npc::NpcAi>(&object_id)
    {
        return std::mem::take(&mut ai.pawn_offset);
    }
    world
        .objects
        .get_component_mut::<components::space::MoveToPawnState>(&object_id)
        .map_or(0, |s| std::mem::take(&mut s.offset))
}

pub(crate) fn client_stopped_moving(world: &mut World, object_id: i32) {
    if take_pawn_offset(world, object_id) <= 0 {
        return;
    }
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let pkt = server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading);
    if world.objects.has_component::<Player>(&object_id) {
        broadcast::broadcast_including_self(world, object_id, &pkt);
    } else {
        broadcast::broadcast_from(world, object_id, &pkt);
    }
}

pub(crate) fn region_cell_of(world: &World, object_id: i32) -> Option<RegionKey> {
    world.comp_opt::<RegionCell>(object_id).map(|r| r.0)
}

pub(crate) fn maybe_position(world: &World, object_id: i32) -> Option<Position> {
    world.comp_opt::<Position>(object_id).copied()
}

pub(crate) fn positions_of(world: &World, a: i32, b: i32) -> Option<(Position, Position)> {
    Some((maybe_position(world, a)?, maybe_position(world, b)?))
}

pub(crate) fn place_of(world: &World, object_id: i32) -> Option<(RegionKey, Position, i32)> {
    let region = region_cell_of(world, object_id)?;
    let position = maybe_position(world, object_id)?;
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    Some((region, position, instance))
}

pub(crate) fn set_heading(world: &mut World, object_id: i32, heading: i32) {
    world.comp_edit::<Position>(object_id, |p| p.heading = heading);
}

pub(crate) fn face(world: &mut World, object_id: i32, from: (i32, i32), to: (i32, i32)) {
    let heading = data::model::movement::calculate_heading(
        f64::from(to.0 - from.0),
        f64::from(to.1 - from.1),
    );
    set_heading(world, object_id, heading);
}

pub(crate) fn turn(world: &mut World, object_id: i32, heading: i32) {
    set_heading(world, object_id, heading);
    crate::game_loop::net::broadcast::broadcast_including_self(
        world,
        object_id,
        &network::server_packets::ex_rotation(object_id, heading),
    );
}

/// A door or a Holy Artifact is always seen; anything else only within the same
/// instance and along geodata line of sight from `from`.
pub(crate) fn can_see_object(
    world: &World,
    viewer_oid: i32,
    from: &components::space::Position,
    target_oid: i32,
    to: &components::space::Position,
) -> bool {
    world
        .objects
        .has_component::<data::model::door::Door>(&target_oid)
        || crate::game_loop::skills::cast::is_artefact(world, target_oid)
        || (crate::game_loop::helpers::instance_of(world, viewer_oid)
            == crate::game_loop::helpers::instance_of(world, target_oid)
            && world
                .geo_of(viewer_oid)
                .can_see_target(from.x, from.y, from.z, to.x, to.y, to.z))
}

pub(crate) fn position(world: &World, object_id: i32) -> components::space::Position {
    maybe_position(world, object_id)
        .unwrap_or_else(|| panic!("object {object_id} must have position"))
}

enum Blocked {
    KeyboardWall((i32, i32, i32)),
    FarWall,
    AttackWall,
    DoorOrFence,
}

/// A walking player is stopped short of what bars the way ahead; every stop
/// here ends the move and sends `StopMove`.
pub(crate) fn stop_at_obstacles(world: &mut World) {
    use data::model::components::combat::Intent;
    use data::model::components::space::{InstanceId, Movement, Position};
    use data::model::components::stats::Speeds;
    let geo = world.geo.clone();
    let mut stops: Vec<(i32, Blocked)> = Vec::new();
    world.objects.for_each_mut::<(
        &Movement,
        &Position,
        &Player,
        Option<&Speeds>,
        Option<&InstanceId>,
        Option<&Intent>,
    )>(|(m, pos, player, speeds, instance, intent)| {
        if player.is_flying() {
            return;
        }
        let speed = speeds.map_or(0.0, Speeds::move_speed);
        let radian = (f64::from(pos.heading) / 182.044_444_444).to_radians();
        let front = 10.0 * (speed / 100.0);
        let x = pos.x + (radian.cos() * front).to_i32();
        let y = pos.y + (radian.sin() * front).to_i32();
        let instance = instance.map_or(0, |i| i.0);
        let view = geo.within(instance);
        let distance = f64::from(m.0.dest_x - pos.x).hypot(f64::from(m.0.dest_y - pos.y));
        let wall_ahead = || !view.can_move_to_target(pos.x, pos.y, pos.z, x, y, pos.z);
        let blocked = if player.cursor_key_movement {
            wall_ahead().then_some(Blocked::KeyboardWall(player.last_server_position))
        } else if distance > 3000.0 {
            wall_ahead().then_some(Blocked::FarWall)
        } else if matches!(intent, Some(Intent(model::PlayerIntent::Attack { .. }))) {
            wall_ahead().then_some(Blocked::AttackWall)
        } else {
            let (from, to) = ((pos.x, pos.y, pos.z), (x, y, pos.z));
            (geo.doors.check_doors_between(instance, from, to, false)
                || geo.fences.check_between(instance, from, to))
            .then_some(Blocked::DoorOrFence)
        };
        if let Some(blocked) = blocked {
            stops.push((player.object_id, blocked));
        }
    });
    for (object_id, blocked) in stops {
        if let Blocked::KeyboardWall(last) = blocked {
            stop_move_at(world, object_id, Some(last));
            continue;
        }
        if !matches!(blocked, Blocked::AttackWall) {
            crate::game_loop::combat::stop_follow(world, object_id);
            world.objects.remove_component::<Intent>(&object_id);
        }
        stop_movement(world, object_id);
    }
}
