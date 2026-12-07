//! Airships — the port of `AirShip`, `AirShipAI`, the `Vehicle` half they
//! use, `AirShipManager.getNewAirShip` and the `AirShipGludioGracia` script
//! (Salvation's Java; Essence has none).
//!
//! The regularly scheduled airship flies between the Wharf of Gludio Airships
//! and the Keucereus Alliance Base:
//! - it waits a minute at a dock, where the Flight Device (32609 at Gludio,
//!   32607 at Keucereus) lets players board;
//! - it flies to the warp gate and jumps (a path point with speed 0 is a
//!   teleport of the ship and everyone aboard), waits 5 s, and flies on;
//! - on arrival everyone aboard is set down at the dock, and the device
//!   announces the next departure.
//!
//! Riders carry the same `InVehicle` as boat passengers, so what Java refuses
//! with `isInBoat() || isInAirShip()` (bookmarks, logging out into an offline
//! shop, enchanting, …) refuses on an airship too. On board a player cannot
//! use skills or summon, and stands where the ship is; `MoveToLocationInAirShip`
//! moves them about the deck.
//!
//! Movement is the boats' model: the ship is told to fly to a point, arrives
//! after distance / speed, and is put there; riders go with it.
//!
//! Java bug fixed here (docs/PLAN_SALVATION.md):
//! - **F54** `AirShipGludioGracia` looks for a dock's Flight Device once and
//!   keeps the answer, even "none": a device not yet spawned at the first
//!   announcement silenced that dock for good. The device is looked up at
//!   each announcement.

use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::{maybe_position, set_position};
use crate::model::Player;
use crate::model::boat::InVehicle;
use crate::model::components::space::{Position, RegionCell};
use crate::network::server_packets::{self as sp, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::{World, region_of, regions_adjacent};
use bevy_ecs::component::Component;

/// `getNewAirShip`: `setMoveSpeed(280)`, `setRotationSpeed(2000)`.
const MOVE_SPEED: i32 = 280;
const ROTATION_SPEED: i32 = 2000;
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;

/// `VehiclePathPoint`: a point to fly to, or with `speed` 0 a point to jump
/// to, facing `heading`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PathPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub speed: i32,
    pub heading: i32,
}

const fn p(x: i32, y: i32, z: i32) -> PathPoint {
    PathPoint {
        x,
        y,
        z,
        speed: MOVE_SPEED,
        heading: 0,
    }
}

const fn jump(x: i32, y: i32, z: i32, heading: i32) -> PathPoint {
    PathPoint {
        x,
        y,
        z,
        speed: 0,
        heading,
    }
}

/// An airship (`AirShip`): where it is going and who drives it.
#[derive(Component, Debug, Clone)]
pub(crate) struct AirShip {
    /// `_dockId`; 0 in flight.
    pub dock_id: i32,
    /// `_oustLoc`: where riders are set down.
    pub oust: (i32, i32, i32),
    /// `_currentPath` and `_runState`.
    pub path: Option<&'static [PathPoint]>,
    pub run_state: usize,
    /// The point it is flying to, while it flies.
    pub moving_to: Option<(i32, i32, i32)>,
    /// `Vehicle.isTeleporting()`: mid-jump, when riders teleported with it
    /// stay aboard.
    pub teleporting: bool,
    /// The scheduled route's step (`AirShipGludioGracia._cycle`), for a ship
    /// that has one.
    pub cycle: Option<u8>,
}

// --- AirShipGludioGracia -----------------------------------------------------

/// Flight Devices: Keucereus, Gludio.
pub(crate) const CONTROLLERS: [i32; 2] = [32607, 32609];
const GLUDIO_DOCK_ID: i32 = 10;
const GRACIA_DOCK_ID: i32 = 11;
const OUST_GLUDIO: (i32, i32, i32) = (-149379, 255246, -80);
const OUST_GRACIA: (i32, i32, i32) = (-186563, 243590, 2608);
const GLUDIO_TO_WARPGATE: &[PathPoint] = &[
    p(-151202, 252556, 231),
    p(-160403, 256144, 222),
    jump(-167874, 256731, -509, 41035),
];
const WARPGATE_TO_GRACIA: &[PathPoint] = &[
    p(-169763, 254815, 282),
    p(-171822, 250061, 425),
    p(-172595, 247737, 398),
    p(-174538, 246185, 39),
    p(-179440, 243651, 1337),
    p(-182365, 245266, 2739),
    p(-185128, 245268, 2694),
    p(-186914, 244746, 2694),
];
const GRACIA_TO_WARPGATE: &[PathPoint] = &[
    p(-187801, 244997, 2672),
    p(-188520, 245932, 2465),
    p(-189932, 245243, 1682),
    p(-191192, 242969, 1523),
    p(-190408, 239088, 1706),
    p(-187475, 237113, 2768),
    p(-184673, 238433, 2802),
    p(-184524, 241119, 2816),
    p(-182129, 243385, 2733),
    p(-179440, 243651, 1337),
    p(-174538, 246185, 39),
    p(-172595, 247737, 398),
    p(-171822, 250061, 425),
    p(-169763, 254815, 282),
    p(-168067, 256626, 343),
    jump(-157261, 255664, 221, 64781),
];
const WARPGATE_TO_GLUDIO: &[PathPoint] = &[
    p(-153414, 255385, 221),
    p(-149548, 258172, 221),
    p(-146884, 257097, 221),
    p(-146672, 254239, 221),
    p(-147855, 252712, 206),
    p(-149378, 252552, 198),
];
const ARRIVED_FOR_ADEN: i32 = 1800220;
const DEPARTED_FOR_ADEN: i32 = 1800221;
const ARRIVED_FOR_GRACIA: i32 = 1800222;
const DEPARTED_FOR_GRACIA: i32 = 1800223;

/// `new AirShipGludioGracia()`: the ship at the Gludio dock, leaving in a
/// minute. Returns its object id.
pub(crate) fn spawn_gludio_gracia(world: &mut World) -> i32 {
    let ship = new_ship(world, (-149378, 252552, 198), 33837);
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.oust = OUST_GLUDIO;
        a.dock_id = GLUDIO_DOCK_ID;
        a.cycle = Some(0);
    }
    run_engine(world, ship, 60_000);
    ship
}

/// `AirShipGludioGracia.run`: the next step of the schedule.
pub(crate) fn run_schedule(world: &mut World, ship: i32) {
    let Some(cycle) = world
        .objects
        .get_component::<AirShip>(&ship)
        .and_then(|a| a.cycle)
    else {
        return;
    };
    let set = |world: &mut World, f: &dyn Fn(&mut AirShip)| {
        if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
            f(a);
        }
    };
    match cycle {
        0 => {
            shout_at_dock(world, ship, DEPARTED_FOR_GRACIA);
            set(world, &|a| a.dock_id = 0);
            execute_path(world, ship, GLUDIO_TO_WARPGATE);
        }
        1 => {
            set(world, &|a| a.oust = OUST_GRACIA);
            run_engine(world, ship, 5000);
        }
        2 => execute_path(world, ship, WARPGATE_TO_GRACIA),
        3 => {
            shout_at_dock(world, ship, ARRIVED_FOR_ADEN);
            set(world, &|a| a.dock_id = GRACIA_DOCK_ID);
            oust_players(world, ship);
            run_engine(world, ship, 60_000);
        }
        4 => {
            shout_at_dock(world, ship, DEPARTED_FOR_ADEN);
            set(world, &|a| a.dock_id = 0);
            execute_path(world, ship, GRACIA_TO_WARPGATE);
        }
        5 => {
            set(world, &|a| a.oust = OUST_GLUDIO);
            run_engine(world, ship, 5000);
        }
        6 => execute_path(world, ship, WARPGATE_TO_GLUDIO),
        _ => {
            shout_at_dock(world, ship, ARRIVED_FOR_GRACIA);
            set(world, &|a| a.dock_id = GLUDIO_DOCK_ID);
            oust_players(world, ship);
            run_engine(world, ship, 60_000);
        }
    }
    set(world, &|a| a.cycle = Some((cycle + 1) % 8));
}

/// `broadcastInGludio` / `broadcastInGracia`: the Flight Device within 600 of
/// the ship shouts (F54: looked up every time).
fn shout_at_dock(world: &World, ship: i32, npc_string: i32) {
    let Some(at) = maybe_position(world, ship) else {
        return;
    };
    let Some(device) = world
        .npcs_visible_from(region_of(at.x, at.y))
        .into_iter()
        .find(|&oid| {
            crate::game_loop::npc::npc_template(world, oid)
                .is_some_and(|t| CONTROLLERS.contains(&t.id))
                && maybe_position(world, oid).is_some_and(|d| {
                    crate::geo::distance::dist3d_xyz(d.x, d.y, d.z, at.x, at.y, at.z) <= 600.0
                })
        })
    else {
        return;
    };
    crate::game_loop::npc::say::npc_say_typed(world, device, NPC_SHOUT, npc_string);
}

/// `AirShipGludioGracia.onEvent`: any event from a Flight Device boards the
/// ship docked nearby, unless the player is in no state to.
pub(crate) fn board_from_device(world: &mut World, player: i32) {
    let refusal = boarding_refusal(world, player);
    if let Some(sm) = refusal {
        helpers::send_sm_bare_to_player(world, player, sm);
        return;
    }
    // `_ship.isInDock() && getVisibleObjects(player, AirShip.class).contains(_ship)`.
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, player) else {
        return;
    };
    let ship = visible_from(world, region).into_iter().find(|oid| {
        world
            .objects
            .get_component::<AirShip>(oid)
            .is_some_and(|a| a.cycle.is_some() && a.dock_id > 0)
    });
    if let Some(ship) = ship {
        add_passenger(world, player, ship);
    }
}

/// `onEvent`'s refusals, in Java's order.
fn boarding_refusal(world: &World, player: i32) -> Option<i16> {
    let p = world.objects.get_component::<Player>(&player)?;
    if p.transform_id != 0 {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_TRANSFORMED);
    }
    if crate::game_loop::abnormal::is_blocked_from_actions(world, player)
        && crate::game_loop::abnormal::has_abnormal_type(world, player, "PARALYZE")
    {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_PETRIFIED);
    }
    if helpers::is_dead(world, player) || helpers::is_fake_death(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_DEAD);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_FISHING);
    }
    if crate::game_loop::combat::has_attack_stance(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_IN_BATTLE);
    }
    if crate::game_loop::combat::duel::is_in_duel(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_IN_A_DUEL);
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_SITTING);
    }
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player)
    {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_CASTING);
    }
    if p.cursed_weapon_equipped_id != 0 {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHEN_A_CURSED_WEAPON_IS_EQUIPPED);
    }
    if crate::game_loop::npc::teleporter::has_combat_flag(world, player) {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_HOLDING_A_FLAG);
    }
    let summoned = crate::game_loop::servitor::pet::pet_of(world, player).is_some()
        || !crate::game_loop::servitor::servitors_of(world, player).is_empty();
    if summoned || p.is_mounted() {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_A_PET_OR_A_SERVITOR_IS_SUMMONED);
    }
    None
}

// --- The ship ----------------------------------------------------------------

/// `getNewAirShip(x, y, z, heading)`.
fn new_ship(world: &mut World, (x, y, z): (i32, i32, i32), heading: i32) -> i32 {
    let oid = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    world.objects.spawn(
        oid,
        (
            AirShip {
                dock_id: 0,
                oust: (0, 0, 0),
                path: None,
                run_state: 0,
                moving_to: None,
                teleporting: false,
                cycle: None,
            },
            Position { x, y, z, heading },
            RegionCell(region_of(x, y)),
        ),
    );
    world.air_ships.push(oid);
    broadcast::broadcast_near_region(world, region_of(x, y), &info(world, oid));
    oid
}

/// `Vehicle.isTeleporting()`.
pub(crate) fn is_teleporting(world: &World, ship: i32) -> bool {
    world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.teleporting)
}

/// Is this object an airship?
pub(crate) fn is_air_ship(world: &World, oid: i32) -> bool {
    world.objects.has_component::<AirShip>(&oid)
}

/// `Player.isInAirShip()`.
pub(crate) fn in_air_ship(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<InVehicle>(&player)
        .is_some_and(|v| is_air_ship(world, v.boat_object_id))
}

/// `ExAirShipInfo`. A scheduled ship has no captain, helm or fuel.
fn info(world: &World, ship: i32) -> Vec<u8> {
    let (x, y, z, heading) = world
        .objects
        .get_component::<Position>(&ship)
        .map_or((0, 0, 0, 0), |p| (p.x, p.y, p.z, p.heading));
    sp::ex_air_ship_info(
        ship,
        (x, y, z),
        heading,
        0,
        MOVE_SPEED,
        ROTATION_SPEED,
        0,
        (0, 0),
    )
}

/// `AirShip.sendInfo` + `AirShipAI.describeStateToPlayer`: the ship, and
/// where it is flying.
pub(crate) fn description(world: &World, ship: i32) -> Vec<Vec<u8>> {
    let mut out = vec![info(world, ship)];
    if let (Some(to), Some(from)) = (
        world
            .objects
            .get_component::<AirShip>(&ship)
            .and_then(|a| a.moving_to),
        maybe_position(world, ship),
    ) {
        out.push(sp::ex_move_to_location_air_ship(
            ship,
            to,
            (from.x, from.y, from.z),
        ));
    }
    out
}

/// `ExGetOnAirShip` for a rider, which `Player.sendInfo` follows `CharInfo`
/// with.
pub(crate) fn rider_packet(world: &World, player: i32) -> Option<Vec<u8>> {
    let v = world.objects.get_component::<InVehicle>(&player)?;
    is_air_ship(world, v.boat_object_id)
        .then(|| sp::ex_get_on_air_ship(player, v.boat_object_id, (v.seat_x, v.seat_y, v.seat_z)))
}

/// The airships a player in `region` sees.
pub(crate) fn visible_from(world: &World, region: (i32, i32)) -> Vec<i32> {
    world
        .air_ships
        .iter()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<RegionCell>(oid)
                .is_some_and(|c| regions_adjacent(c.0, region))
        })
        .collect()
}

/// `Vehicle.runEngine(delay)`.
fn run_engine(world: &mut World, ship: i32, ms: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(ms),
        ScheduledTask::AirShipEngine { ship },
    );
}

/// `Vehicle.executePath`.
fn execute_path(world: &mut World, ship: i32, path: &'static [PathPoint]) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.path = Some(path);
        a.run_state = 0;
    }
    if let Some(&first) = path.first() {
        fly_to(world, ship, first);
    }
}

/// `moveToLocation` + `ExMoveToLocationAirShip`, with the arrival scheduled.
fn fly_to(world: &mut World, ship: i32, to: PathPoint) {
    let Some(from) = maybe_position(world, ship) else {
        return;
    };
    let dist = crate::geo::distance::dist3d_xyz(from.x, from.y, from.z, to.x, to.y, to.z);
    if dist > 1.0
        && let Some(p) = world.objects.get_component_mut::<Position>(&ship)
    {
        p.heading = crate::game_loop::space::boats::heading_toward(from.x, from.y, to.x, to.y);
    }
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.moving_to = Some((to.x, to.y, to.z));
    }
    let pkt = sp::ex_move_to_location_air_ship(ship, (to.x, to.y, to.z), (from.x, from.y, from.z));
    broadcast::broadcast_near_region(world, region_of(from.x, from.y), &pkt);
    let travel_ms = (dist / f64::from(to.speed.max(1)) * 1000.0).max(100.0) as u64;
    world.scheduler.schedule(
        world.tick + ms_to_ticks(travel_ms),
        ScheduledTask::AirShipArrive { ship },
    );
}

/// The ship reaches the point it flew to: it and its riders are put there,
/// then `moveToNextRoutePoint`.
pub(crate) fn handle_arrive(world: &mut World, ship: i32) {
    let Some(to) = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .and_then(|a| a.moving_to.take())
    else {
        return;
    };
    place(world, ship, to);
    next_route_point(world, ship);
}

/// Put the ship at `to`, its region and riders with it. Players the ship
/// comes into view of are told about it; those it leaves forget it.
fn place(world: &mut World, ship: i32, to: (i32, i32, i32)) {
    set_position(world, ship, to);
    let new = region_of(to.0, to.1);
    let old = world
        .objects
        .get_component_mut::<RegionCell>(&ship)
        .map(|cell| std::mem::replace(&mut cell.0, new));
    if let Some(old) = old.filter(|&old| old != new) {
        let aboard = riders(world, ship);
        let seen_now: Vec<i32> = world
            .in_game_players_visible_from(new)
            .filter(|p| !aboard.contains(p))
            .collect();
        let seen_before: Vec<i32> = world.in_game_players_visible_from(old).collect();
        for &p in seen_now.iter().filter(|p| !seen_before.contains(p)) {
            for pkt in description(world, ship) {
                helpers::send_to_player(world, p, pkt);
            }
        }
        for p in seen_before
            .into_iter()
            .filter(|p| !seen_now.contains(p) && !aboard.contains(p))
        {
            helpers::send_to_player(world, p, sp::delete_object(ship));
        }
    }
    for rider in riders(world, ship) {
        set_position(world, rider, to);
        crate::game_loop::space::visibility::update_region(world, rider);
        crate::game_loop::space::zones::revalidate_zone(world, rider, false);
    }
}

/// `Vehicle.moveToNextRoutePoint`: fly on, or jump, or at the path's end hand
/// back to the schedule.
fn next_route_point(world: &mut World, ship: i32) {
    let Some((path, state)) = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .and_then(|a| {
            a.run_state += 1;
            a.path.map(|p| (p, a.run_state))
        })
    else {
        run_engine(world, ship, 10);
        return;
    };
    match path.get(state) {
        Some(&point) if point.speed > 0 => {
            fly_to(world, ship, point);
            return;
        }
        Some(&point) => teleport(world, ship, point),
        None => {}
    }
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.path = None;
    }
    run_engine(world, ship, 10);
}

/// `Vehicle.teleToLocation`: riders are teleported with the ship, which
/// vanishes from where it was and appears at the point.
fn teleport(world: &mut World, ship: i32, to: PathPoint) {
    let Some(from) = maybe_position(world, ship) else {
        return;
    };
    let riders = riders(world, ship);
    set_teleporting(world, ship, true);
    for &rider in &riders {
        crate::game_loop::death::teleport_player(world, rider, to.x, to.y, to.z);
    }
    set_teleporting(world, ship, false);
    broadcast::broadcast_near_region(world, region_of(from.x, from.y), &sp::delete_object(ship));
    place(world, ship, (to.x, to.y, to.z));
    if to.heading != 0
        && let Some(p) = world.objects.get_component_mut::<Position>(&ship)
    {
        p.heading = to.heading;
    }
    broadcast::broadcast_near_region(world, region_of(to.x, to.y), &info(world, ship));
    // `Player.onTeleported`: `getAirShip().sendInfo(this)`; and to the others
    // the rider is drawn aboard (`Player.sendInfo`).
    for rider in riders {
        let seat = seat_of(world, rider);
        broadcast::broadcast_including_self(
            world,
            rider,
            &sp::ex_get_on_air_ship(rider, ship, seat),
        );
    }
}

fn set_teleporting(world: &mut World, ship: i32, on: bool) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.teleporting = on;
    }
}

fn riders(world: &mut World, ship: i32) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&Player, &InVehicle)>(|(p, v)| {
            if v.boat_object_id == ship {
                out.push(p.object_id);
            }
        });
    out
}

fn seat_of(world: &World, player: i32) -> (i32, i32, i32) {
    world
        .objects
        .get_component::<InVehicle>(&player)
        .map_or((0, 0, 0), |v| (v.seat_x, v.seat_y, v.seat_z))
}

/// `AirShip.addPassenger`: aboard at the middle of the deck, where the ship
/// is.
fn add_passenger(world: &mut World, player: i32, ship: i32) {
    if world.objects.has_component::<InVehicle>(&player) {
        return;
    }
    let Some(at) = maybe_position(world, ship) else {
        return;
    };
    world.objects.add_components(
        &player,
        InVehicle {
            boat_object_id: ship,
            seat_x: 0,
            seat_y: 0,
            seat_z: 0,
        },
    );
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_get_on_air_ship(player, ship, (0, 0, 0)),
    );
    set_position(world, player, (at.x, at.y, at.z));
    crate::game_loop::space::zones::revalidate_zone(world, player, true);
    world
        .objects
        .remove_component::<crate::model::components::space::Movement>(&player);
}

/// `Vehicle.oustPlayers`: everyone aboard is set down at the oust point.
fn oust_players(world: &mut World, ship: i32) {
    let oust = world
        .objects
        .get_component::<AirShip>(&ship)
        .map_or((0, 0, 0), |a| a.oust);
    for rider in riders(world, ship) {
        world.objects.remove_component::<InVehicle>(&rider);
        broadcast::broadcast_including_self(
            world,
            rider,
            &sp::ex_get_off_air_ship(rider, ship, oust),
        );
        crate::game_loop::death::teleport_player(world, rider, oust.0, oust.1, oust.2);
    }
}

/// `Player.deleteMe` → `oustPlayer` for someone logging out aboard: they will
/// wake up at the oust point.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    let Some(ship) = world
        .objects
        .get_component::<InVehicle>(&player)
        .map(|v| v.boat_object_id)
        .filter(|&s| is_air_ship(world, s))
    else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&player);
    if let Some(oust) = world
        .objects
        .get_component::<AirShip>(&ship)
        .map(|a| a.oust)
    {
        set_position(world, player, oust);
    }
}

/// `MoveToLocationInAirShip` (ex 0x20): a rider walks about the deck.
pub(crate) fn handle_move_in_air_ship(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some([ship, tx, ty, tz, ox, oy, oz]) = r.read_i32_array::<7>() else {
        return;
    };
    let heading = world
        .objects
        .get_component::<Position>(&player)
        .map_or(0, |p| p.heading);
    if (tx, ty, tz) == (ox, oy, oz) {
        let seat = seat_of(world, player);
        helpers::send_to_player(
            world,
            player,
            sp::stop_move_in_vehicle(player, ship, seat.0, seat.1, seat.2, heading),
        );
        return;
    }
    let aboard = world
        .objects
        .get_component::<InVehicle>(&player)
        .is_some_and(|v| v.boat_object_id == ship && is_air_ship(world, ship));
    if crate::game_loop::character::sit_stand::is_sitting(world, player)
        || crate::game_loop::abnormal::is_blocked_from_actions(world, player)
        || !aboard
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if let Some(v) = world.objects.get_component_mut::<InVehicle>(&player) {
        v.seat_x = tx;
        v.seat_y = ty;
        v.seat_z = tz;
    }
    broadcast::broadcast_including_self(
        world,
        player,
        &sp::ex_move_to_location_in_air_ship(player, ship, (tx, ty, tz), heading),
    );
}
