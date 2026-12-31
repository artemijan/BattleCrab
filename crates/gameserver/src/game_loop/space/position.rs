//! Movement/position handlers (`MoveToLocation`, `RequestStopMove`,
//! `ValidatePosition`) and the path-worker reply handler (`handle_path_result`).
//! This file holds the position primitives (read, set, stop, region cell,
//! obstacles) and the GM tele-mode latch; the client's movement packets are in
//! `requests`, how far they are believed in `reported`, moving toward a point and
//! the path-worker reply in `move_to`.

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

/// The GM click-to-move latch (`Player.getTeleMode()`) armed from the
/// "Additional Movement Options" window — `MoveToLocation`'s
/// `switch (teleMode)`. Returns `true` when the click was consumed by a mode
/// and must not start an ordinary walk.
///
/// The three armed modes differ in how the GM travels and in whether the latch
/// survives the click:
///
/// | mode | travel | latch after |
/// |---|---|---|
/// | `DEMONIC` | `teleToLocation` — full teleport, loading screen | cleared |
/// | `SAYUNE` | `ExFlyMove` jump + `setXYZ`, no loading screen | cleared |
/// | `CHARGE` | `setXYZ` + charge animation (skill 30012) | **kept** |
///
/// `CHARGE` keeping the latch is Java's, not an oversight here: its arm is the
/// only one of the three that never calls `setTeleMode(NORMAL)`, so charge mode
/// stays on until "Normal mode" (`//teleto end`) turns it off.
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
            // `ExFlyMove` to the GM, `setXYZ`, then `ExFlyMoveBroadcast` to
            // the known players. The broadcast is built after the move, so
            // its "current" location is already the destination, as in Java.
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
            // Java: `setXYZ` first, then MagicSkillUse(30012, lvl 10, 500ms) →
            // FlyToLocation(CHARGE) → MagicSkillLaunched, all to self and known
            // players, then ActionFailed. Because `setXYZ` runs first, Java's
            // `FlyToLocation` constructor reads the *destination* as its origin
            // — the client flies to `dest` regardless, so the port keeps that
            // ordering rather than "fixing" the origin.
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
            // The two skill packets bracket the fly in Java; the fly itself is
            // sent by `slide_to`, which also moves the server position.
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

/// Java `AdminTeleport`'s charge animation — "Rush Impact"-style flourish the
/// CHARGE tele mode plays on arrival (`new MagicSkillUse(player, 30012, 10,
/// 500, 0)`).
const CHARGE_SKILL_ID: i32 = 30012;
const CHARGE_SKILL_LEVEL: i32 = 10;

fn set_tele_mode(world: &mut World, object_id: i32, mode: data::enums::AdminTeleportType) {
    world.comp_edit(object_id, |p: &mut Player| p.tele_mode = mode);
}

/// The point `reach` away from `origin` along `Math.PI + heading + course` —
/// the one expression `SkillCaster.handleSkillFly` and the `Blink` effect both
/// place a flier with, each axis truncated toward zero by Java's `(int)` cast.
/// A `course` of π is straight ahead of `heading`, 0 straight behind it.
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

/// Java `Creature.setXYZ` + a `FlyToLocation` — move a creature without a
/// teleport (no fade, no decay/respawn round trip) and let the clients animate
/// the slide. `FlyToLocation`'s constructor arms `blinkActive` for a player,
/// which makes the next `ValidatePosition` skip its out-of-sync snap so the
/// slide survives the client's stale position report.
pub(crate) fn slide_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: data::enums::FlyType,
) {
    slide_to_timed(world, object_id, dest, fly_type, FlyTiming::default());
}

/// [`slide_to`] with `FlyToLocation`'s speed, delay and animation speed.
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
    // A slide leaves any in-flight walk behind: without dropping it the mover
    // keeps interpolating from the new point toward the old destination.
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

/// Java `Creature.setXYZ` — move the creature in place, carrying its world
/// region and zones along, with nothing sent.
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

/// The world coordinates of any object carrying a [`Position`], or `None` if
/// it has despawned.
///
/// Delegates to the geo layer's own accessor so there is exactly one
/// implementation; `geo` cannot depend on `game_loop`, so the
/// definition has to live down there.
pub(crate) fn pos_of(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    crate::game_loop::space::distance::position_of(world, object_id)
}

/// Java `Creature.setXYZ` — put an object at `(x, y, z)` by writing its
/// [`Position`] outright.
///
/// **Teleport semantics, not movement.** This changes where the object *is* and
/// nothing else: no region re-index, no knownlist update, no packet. Every
/// caller pairs it with the rest — `set_player_region` /
/// `visibility::update_npc_region`, a `TeleportToLocation` or `FlyToLocation`
/// broadcast, sometimes an instance change — and dropping one of those is how
/// an object ends up visible to the wrong people or invisible to everyone.
/// [`crate::game_loop::space::position`] is where movement the world watches happen
/// lives.
///
/// A no-op for an object that has left the world.
pub(crate) fn set_position(world: &mut World, object_id: i32, place: (i32, i32, i32)) {
    write_position(world, object_id, place);
    reported::placed_by_server(world, object_id, place);
}

/// The bare write of [`set_position`], for a player on the way out of an
/// instance or a stadium: where their client last reported them stays as it is.
pub(crate) fn write_position(world: &mut World, object_id: i32, (x, y, z): (i32, i32, i32)) {
    world.comp_edit(object_id, |p: &mut components::space::Position| {
        (p.x, p.y, p.z) = (x, y, z);
    });
}

/// [`set_position`] that also faces the object — Java's
/// `setXYZ` + `setHeading` pair, which the respawn and summon paths do
/// together because a creature placed without a heading faces due east.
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

/// `getMoveSpeed()`, `None` for what cannot move.
pub(crate) fn move_speed(world: &World, object_id: i32) -> Option<f64> {
    let speeds = world.comp_opt::<components::stats::Speeds>(object_id)?;
    Some(speeds.move_speed())
}

/// Halt a creature mid-path and tell everyone where it stopped — Java
/// `AbstractAI.clientStopMoving(null)`: `Creature.stopMove` (with its
/// `StopMove` broadcast) if it is moving, then `_clientMovingToPawnOffset =
/// 0` either way. A path search still out (`PathWait`) stands for a move
/// Java would already have started (its search is synchronous), so it counts
/// as moving: the request is dropped, and its reply lands stale in
/// [`handle_path_result`] instead of starting the chase after the stop.
///
/// Every intent that interrupts a walk (attack, cast, sit, target change)
/// opens with this.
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

/// Java `Creature.isMoving()` (`_move != null`). A path search still out
/// (`PathWait`) stands for a move Java would already have started, since its
/// search runs synchronously inside `moveToLocation`.
pub(crate) fn is_moving(world: &World, object_id: i32) -> bool {
    world.has::<components::space::Movement>(object_id) || world.has::<PathWait>(object_id)
}

/// `broadcastModifiedStats`: "If this creature was previously moving, but now
/// due to stat change can no longer move, broadcast `StopMove` packet."
pub(crate) fn stop_if_halted(world: &mut World, object_id: i32) {
    use components::{space::Movement, stats::Speeds};
    let is_still = |s: &Speeds| s.move_speed() <= 0.0;
    if world.has::<Movement>(object_id) && world.comp_is(object_id, is_still) {
        stop_move_at(world, object_id, None);
    }
}

/// Java `Creature.stopMove(loc)`: the walk ends, the keyboard flag with it,
/// the creature is put at `loc` if one is given, and everyone sees it stop.
/// Java also turns it to the heading of `loc`, which for a last server
/// position is always 0; here it keeps its own (F269).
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

/// `AbstractAI._clientMovingToPawnOffset = 0`, returning the offset it had:
/// an NPC's (or summon's) is `NpcAi.pawn_offset`, a player's
/// `MoveToPawnState.offset`.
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

/// `AbstractAI.clientStoppedMoving`, from `CreatureAI.onActionArrived` for
/// NPCs and players alike: a `moveToPawn` offset still set (the end of a
/// direct chase leg) is zeroed and `StopMove` broadcast — a player's
/// `broadcastPacket` includes itself.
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

/// The region cell an object is binned into, or `None` once it has left the
/// world.
///
/// The key for [`broadcast_near_region`] and the visibility grids — almost
/// every caller feeds the answer straight to one of those.
///
/// Distinct from [`data::model::region::region_of`], which derives a region from raw
/// coordinates; this reads the cell the object is actually registered in.
pub(crate) fn region_cell_of(world: &World, object_id: i32) -> Option<RegionKey> {
    world.comp_opt::<RegionCell>(object_id).map(|r| r.0)
}

/// The full [`Position`] component of an object — coordinates *and* heading —
/// or `None` once it has left the world.
///
/// [`pos_of`] is the same read narrowed to `(x, y, z)`; take this one where the
/// heading matters or the whole struct gets passed on.
pub(crate) fn maybe_position(world: &World, object_id: i32) -> Option<Position> {
    world.comp_opt::<Position>(object_id).copied()
}

/// Where both objects stand; `None` when either is gone.
pub(crate) fn positions_of(world: &World, a: i32, b: i32) -> Option<(Position, Position)> {
    Some((maybe_position(world, a)?, maybe_position(world, b)?))
}

/// Where an object is: its region, position and instance.
pub(crate) fn place_of(world: &World, object_id: i32) -> Option<(RegionKey, Position, i32)> {
    let region = region_cell_of(world, object_id)?;
    let position = maybe_position(world, object_id)?;
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    Some((region, position, instance))
}

/// Java `setHeading(heading)`; no client is told.
pub(crate) fn set_heading(world: &mut World, object_id: i32, heading: i32) {
    world.comp_edit::<Position>(object_id, |p| p.heading = heading);
}

/// Java `setHeading(calculateHeadingFrom(this, target))`, standing at `from`.
pub(crate) fn face(world: &mut World, object_id: i32, from: (i32, i32), to: (i32, i32)) {
    let heading = data::model::movement::calculate_heading(
        f64::from(to.0 - from.0),
        f64::from(to.1 - from.1),
    );
    set_heading(world, object_id, heading);
}

/// Turns the creature and shows it to everyone (`ExRotation`).
pub(crate) fn turn(world: &mut World, object_id: i32, heading: i32) {
    set_heading(world, object_id, heading);
    crate::game_loop::net::broadcast::broadcast_including_self(
        world,
        object_id,
        &network::server_packets::ex_rotation(object_id, heading),
    );
}

/// Java `GeoEngine.canSeeTarget(WorldObject, WorldObject)`, the viewer
/// standing at `from`: a door or a Holy Artifact is always seen, anything else
/// only from the same instance and along the geodata line there.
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

/// [`maybe_position`] for the call sites that hold something which cannot be
/// anywhere but in the world — panics rather than inventing an origin, because
/// a missing position there is a bug in the caller, not a despawn.
pub(crate) fn position(world: &World, object_id: i32) -> components::space::Position {
    maybe_position(world, object_id)
        .unwrap_or_else(|| panic!("object {object_id} must have position"))
}

/// How a walk ran into something, from [`stop_at_obstacles`].
enum Blocked {
    /// A wall ahead of a keyboard walk: back to the last server position.
    KeyboardWall((i32, i32, i32)),
    /// A wall ahead on a long walk: the intention ends, nothing else is said.
    FarWall,
    /// A wall ahead while walking up to attack: only the step stops.
    AttackWall,
    /// A closed door or fence ahead: the intention ends and the walk stops.
    DoorOrFence,
}

/// The player-only head of `Creature.updatePosition`: a walking player looks
/// `10 * speed / 100` units ahead along their heading every tick, and stops
/// short of what bars the way there. Clicks more than 3,000 units off check
/// the geodata, walks up to an attack target too, and every other walk
/// checks only doors and fences, which may have shut since the walk began.
/// A keyboard walk checks the geodata always, and one that runs into
/// anything is put back where the server last agreed it stood.
///
/// Java bug fixed here (**F268**): the wall stops
/// return "arrived" but keep `_move`, so the player counts as moving until
/// the next order, and the far stop tells no client. Here every stop ends the
/// move and sends `StopMove`.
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
