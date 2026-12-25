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
//! after distance / speed, and is put there; riders go with it. Between the
//! two its position is read off the line, so a captain can turn or stop it
//! mid-flight. Clan airships are `clan_airships`.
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
use crate::model::region::{region_of, regions_adjacent};
use crate::model::ticks::ms_to_ticks;
use crate::network::server_packets::{self as sp, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;
use bevy_ecs::component::Component;

/// `getNewAirShip`: `setMoveSpeed(280)`, `setRotationSpeed(2000)`.
const MOVE_SPEED: i32 = 280;
const ROTATION_SPEED: i32 = 2000;
/// `new VehiclePathPoint(x, y, z)`: `_moveSpeed = 350`, `_rotationSpeed =
/// 4000`.
const PATH_MOVE_SPEED: i32 = 350;
const PATH_ROTATION_SPEED: i32 = 4000;
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;

/// `VehiclePathPoint`: a point to fly to, or with `speed` 0 a point to jump
/// to, facing `heading`. On a point flown to, `heading` is the point's
/// `rotationSpeed` (Java keeps both in the one field).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PathPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub speed: i32,
    pub heading: i32,
}

/// `new VehiclePathPoint(x, y, z)`: 350 and 4000, which the scheduled ship
/// takes up on its first point (it was spawned at 280 / 2000).
const fn p(x: i32, y: i32, z: i32) -> PathPoint {
    PathPoint {
        x,
        y,
        z,
        speed: PATH_MOVE_SPEED,
        heading: PATH_ROTATION_SPEED,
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

/// An airship (`AirShip`, or `ControllableAirShip` when `owner_id` is set):
/// where it is going and who drives it.
#[derive(Component, Debug, Clone, Default)]
pub(crate) struct AirShip {
    /// `_dockId`; 0 in flight.
    pub dock_id: i32,
    /// `_oustLoc`: where riders are set down.
    pub oust: (i32, i32, i32),
    /// `_currentPath` and `_runState`.
    pub path: Option<&'static [PathPoint]>,
    pub run_state: usize,
    /// `getStat().getMoveSpeed()` before the empty-tank penalty.
    pub speed: i32,
    /// `getStat().getRotationSpeed()`, what `ExAirShipInfo` reports.
    pub rotation: i32,
    /// The flight in progress: from where, since when, for how long, to
    /// where. `move_seq` names it, so a retargeted ship ignores the old
    /// arrival.
    pub moving_to: Option<(i32, i32, i32)>,
    pub from: (i32, i32, i32),
    pub start_tick: u64,
    pub travel_ticks: u64,
    pub move_seq: u32,
    /// `Vehicle.isTeleporting()`: mid-jump, when riders teleported with it
    /// stay aboard.
    pub teleporting: bool,
    /// The scheduled route's step (`AirShipGludioGracia._cycle`), for a ship
    /// that has one.
    pub cycle: Option<u8>,
    /// `ControllableAirShip`: the clan (or player) that owns it; 0 for the
    /// scheduled ship.
    pub owner_id: i32,
    /// `_helmId`, `_captain`, `_fuel`, `_maxFuel`.
    pub helm_id: i32,
    pub captain: i32,
    pub fuel: i32,
    pub max_fuel: i32,
    /// The docks (`clan_airships::DOCKS` bits) whose zone the ship is in.
    pub zones: u8,
}

impl AirShip {
    /// `ControllableAirShip`?
    pub(crate) fn is_controllable(&self) -> bool {
        self.owner_id != 0
    }

    /// `ControllableAirShipStat.getMoveSpeed`: an empty tank away from a dock
    /// crawls at 5%.
    pub(crate) fn move_speed(&self) -> f64 {
        let speed = f64::from(self.speed);
        if self.is_controllable() && self.dock_id == 0 && self.fuel <= 0 {
            speed * 0.05
        } else {
            speed
        }
    }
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
    show(world, ship);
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
        .npcs_visible_from(region_of(at.x, at.y, at.z))
        .into_iter()
        .find(|&oid| {
            crate::game_loop::npc::npc_template(world, oid)
                .is_some_and(|t| CONTROLLERS.contains(&t.id))
                && maybe_position(world, oid).is_some_and(|d| {
                    crate::game_loop::space::distance::dist3d_xyz(d.x, d.y, d.z, at.x, at.y, at.z)
                        <= 600.0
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
    if refuse_boarding(world, player) {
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

/// The boarding refusals of `AirShipGludioGracia.onEvent` and
/// `AirShipController`'s "board", in Java's order; sends the one that applies.
pub(crate) fn refuse_boarding(world: &World, player: i32) -> bool {
    let Some(sm) = boarding_refusal(world, player) else {
        return false;
    };
    helpers::send_sm_bare_to_player(world, player, sm);
    true
}

fn boarding_refusal(world: &World, player: i32) -> Option<i16> {
    let p = world.objects.get_component::<Player>(&player)?;
    if p.transform_id != 0 {
        return Some(sm_ids::YOU_CANNOT_BOARD_AN_AIRSHIP_WHILE_TRANSFORMED);
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player)
        && crate::game_loop::skills::abnormal::has_abnormal_type(world, player, "PARALYZE")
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
pub(crate) fn new_ship(world: &mut World, (x, y, z): (i32, i32, i32), heading: i32) -> i32 {
    let oid = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    world.objects.spawn(
        oid,
        (
            AirShip {
                speed: MOVE_SPEED,
                rotation: ROTATION_SPEED,
                ..Default::default()
            },
            Position { x, y, z, heading },
            RegionCell(region_of(x, y, z)),
        ),
    );
    world.air_ships.push(oid);
    oid
}

/// `spawnMe`: everyone near learns of the ship, and it takes up the dock
/// zone it appeared in.
pub(crate) fn show(world: &mut World, ship: i32) {
    let Some(at) = maybe_position(world, ship) else {
        return;
    };
    broadcast::broadcast_near_region(world, region_of(at.x, at.y, at.z), &info(world, ship));
    apply_zones(world, ship);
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
    ship_of(world, player).is_some()
}

/// `Player.getAirShip()`.
pub(crate) fn ship_of(world: &World, player: i32) -> Option<i32> {
    world
        .objects
        .get_component::<InVehicle>(&player)
        .map(|v| v.boat_object_id)
        .filter(|&s| is_air_ship(world, s))
}

/// The airship `player` rides, when `oid` is its helm (`Action`'s
/// `getAirShip().getHelmObjectId() == _objectId`).
pub(crate) fn helm_ship(world: &World, player: i32, oid: i32) -> Option<i32> {
    let ship = ship_of(world, player)?;
    world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.helm_id != 0 && a.helm_id == oid)
        .then_some(ship)
}

/// `ControllableAirShip._captain`: who steers the ship, if anyone.
pub(crate) fn captain_of(world: &World, ship: i32) -> Option<i32> {
    let captain = world.objects.get_component::<AirShip>(&ship)?.captain;
    (captain != 0).then_some(captain)
}

/// `ExAirShipInfo`: a clan airship adds its captain, helm and fuel.
pub(crate) fn info(world: &World, ship: i32) -> Vec<u8> {
    let (x, y, z, heading) = world
        .objects
        .get_component::<Position>(&ship)
        .map_or((0, 0, 0, 0), |p| (p.x, p.y, p.z, p.heading));
    let a = world.objects.get_component::<AirShip>(&ship);
    sp::ex_air_ship_info(
        ship,
        (x, y, z),
        heading,
        a.map_or(0, |a| a.captain),
        a.map_or(f64::from(MOVE_SPEED), AirShip::move_speed) as i32,
        a.map_or(ROTATION_SPEED, |a| a.rotation),
        a.map_or(0, |a| a.helm_id),
        a.map_or((0, 0), |a| (a.fuel, a.max_fuel)),
    )
}

/// `updateAbnormalVisualEffects`: `ExAirShipInfo` to everyone near.
pub(crate) fn broadcast_info(world: &World, ship: i32) {
    if let Some(at) = maybe_position(world, ship) {
        broadcast::broadcast_near_region(world, region_of(at.x, at.y, at.z), &info(world, ship));
    }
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
        current_position(world, ship),
    ) {
        out.push(sp::ex_move_to_location_air_ship(ship, to, from));
    }
    out
}

/// What `Player.sendInfo` follows a rider's `CharInfo` with: `ExGetOnAirShip`
/// on an airship, `GetOnVehicle` on a ferry. On a lift it is the `CharInfo`
/// alone that says so.
pub(crate) fn rider_packet(world: &World, player: i32) -> Option<Vec<u8>> {
    let v = world.objects.get_component::<InVehicle>(&player)?;
    if crate::game_loop::space::shuttles::is_shuttle(world, v.boat_object_id) {
        return None;
    }
    Some(if is_air_ship(world, v.boat_object_id) {
        sp::ex_get_on_air_ship(player, v.boat_object_id, (v.seat_x, v.seat_y, v.seat_z))
    } else {
        sp::get_on_vehicle(player, v.boat_object_id, v.seat_x, v.seat_y, v.seat_z)
    })
}

/// The airships a player in `region` sees.
pub(crate) fn visible_from(world: &World, region: crate::model::region::RegionKey) -> Vec<i32> {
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

/// `Vehicle.runEngine(delay)`: only the scheduled ship has an engine.
fn run_engine(world: &mut World, ship: i32, ms: u64) {
    if world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.cycle.is_some())
    {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(ms),
            ScheduledTask::AirShipEngine { ship },
        );
    }
}

/// `Vehicle.executePath`: fly to the first point (whatever its speed), taking
/// its speed and rotation speed where they are set.
pub(crate) fn execute_path(world: &mut World, ship: i32, path: &'static [PathPoint]) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.path = Some(path);
        a.run_state = 0;
        if let Some(first) = path.first() {
            take_point_speeds(a, first);
        }
    }
    if let Some(&first) = path.first() {
        fly_to(world, ship, (first.x, first.y, first.z));
    }
}

/// `if (point.getMoveSpeed() > 0) setMoveSpeed(…)`, `if
/// (point.getRotationSpeed() > 0) setRotationSpeed(…)`. A jump point's
/// `rotationSpeed` is its heading and is not taken up (Java's
/// `moveToNextRoutePoint` turns it into the heading before it gets here; on a
/// path's first point Java would take it, but no path starts with a jump).
fn take_point_speeds(a: &mut AirShip, point: &PathPoint) {
    if point.speed > 0 {
        a.speed = point.speed;
        if point.heading > 0 {
            a.rotation = point.heading;
        }
    }
}

/// `isMoving()`.
pub(crate) fn is_moving(world: &World, ship: i32) -> bool {
    world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.moving_to.is_some())
}

/// Where the ship is right now: along its flight, or where it stands.
pub(crate) fn current_position(world: &World, ship: i32) -> Option<(i32, i32, i32)> {
    let pos = maybe_position(world, ship)?;
    let Some(a) = world.objects.get_component::<AirShip>(&ship) else {
        return Some((pos.x, pos.y, pos.z));
    };
    Some(match a.moving_to {
        Some(to) => along(a, to, world.tick),
        None => (pos.x, pos.y, pos.z),
    })
}

/// The flight's point at `tick`.
fn along(a: &AirShip, to: (i32, i32, i32), tick: u64) -> (i32, i32, i32) {
    let t = if a.travel_ticks == 0 {
        1.0
    } else {
        (tick.saturating_sub(a.start_tick) as f64 / a.travel_ticks as f64).min(1.0)
    };
    let lerp = |from: i32, to: i32| from + (f64::from(to - from) * t).round() as i32;
    (
        lerp(a.from.0, to.0),
        lerp(a.from.1, to.1),
        lerp(a.from.2, to.2),
    )
}

/// `moveToLocation` + `ExMoveToLocationAirShip`, from wherever the ship is
/// now, with the arrival scheduled.
pub(crate) fn fly_to(world: &mut World, ship: i32, to: (i32, i32, i32)) {
    let Some(from) = current_position(world, ship) else {
        return;
    };
    place(world, ship, from);
    let dist =
        crate::game_loop::space::distance::dist3d_xyz(from.0, from.1, from.2, to.0, to.1, to.2);
    if crate::game_loop::space::distance::distance_2d_xy(from.0, from.1, to.0, to.1) > 1.0
        && let Some(p) = world.objects.get_component_mut::<Position>(&ship)
    {
        p.heading = crate::model::movement::calculate_heading(
            f64::from(to.0 - from.0),
            f64::from(to.1 - from.1),
        );
    }
    let tick = world.tick;
    let Some(seq) = world.objects.get_component_mut::<AirShip>(&ship).map(|a| {
        a.from = from;
        a.moving_to = Some(to);
        a.start_tick = tick;
        a.travel_ticks = travel_ticks(a, dist);
        a.move_seq += 1;
        a.move_seq
    }) else {
        return;
    };
    let travel = world
        .objects
        .get_component::<AirShip>(&ship)
        .map_or(1, |a| a.travel_ticks);
    let pkt = sp::ex_move_to_location_air_ship(ship, to, from);
    broadcast::broadcast_near_region(world, region_of(from.0, from.1, from.2), &pkt);
    world
        .scheduler
        .schedule(tick + travel, ScheduledTask::AirShipArrive { ship, seq });
    schedule_zone_edge(world, ship);
}

/// How many ticks `dist` takes at the ship's speed now.
fn travel_ticks(a: &AirShip, dist: f64) -> u64 {
    let travel_ms = dist / a.move_speed().max(0.01) * 1000.0;
    ms_to_ticks(travel_ms.max(100.0) as u64).max(1)
}

/// Java reads `getMoveSpeed()` on every movement update, so a ship whose
/// speed changes mid-flight (its tank runs dry or is refilled, it enters or
/// leaves a dock) flies the rest of the way at the new speed. Sends nothing:
/// neither does Java (the fuel changes broadcast `ExAirShipInfo` themselves).
pub(crate) fn retime(world: &mut World, ship: i32) {
    if !is_moving(world, ship) {
        return;
    }
    let Some(from) = current_position(world, ship) else {
        return;
    };
    place(world, ship, from);
    let tick = world.tick;
    let Some((seq, travel)) = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .and_then(|a| {
            let to = a.moving_to?;
            let dist = crate::game_loop::space::distance::dist3d_xyz(
                from.0, from.1, from.2, to.0, to.1, to.2,
            );
            a.from = from;
            a.start_tick = tick;
            a.travel_ticks = travel_ticks(a, dist);
            a.move_seq += 1;
            Some((a.move_seq, a.travel_ticks))
        })
    else {
        return;
    };
    world
        .scheduler
        .schedule(tick + travel, ScheduledTask::AirShipArrive { ship, seq });
    schedule_zone_edge(world, ship);
}

/// `stopMove` + `ExStopMoveAirShip`: the ship halts where it is.
pub(crate) fn stop(world: &mut World, ship: i32) {
    let Some(at) = current_position(world, ship) else {
        return;
    };
    let was_moving = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .is_some_and(|a| {
            a.move_seq += 1;
            a.moving_to.take().is_some()
        });
    place(world, ship, at);
    if was_moving {
        let heading = world
            .objects
            .get_component::<Position>(&ship)
            .map_or(0, |p| p.heading);
        broadcast::broadcast_near_region(
            world,
            region_of(at.0, at.1, at.2),
            &sp::ex_stop_move_air_ship(ship, at, heading),
        );
    }
    apply_zones(world, ship);
}

/// The ship reaches the point it flew to: it and its riders are put there,
/// then `moveToNextRoutePoint`.
pub(crate) fn handle_arrive(world: &mut World, ship: i32, seq: u32) {
    let Some(to) = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .filter(|a| a.move_seq == seq)
        .and_then(|a| a.moving_to.take())
    else {
        return;
    };
    place(world, ship, to);
    apply_zones(world, ship);
    next_route_point(world, ship);
}

/// Put the ship at `to`, its region and riders with it. Players the ship
/// comes into view of are told about it; those it leaves forget it.
fn place(world: &mut World, ship: i32, to: (i32, i32, i32)) {
    set_position(world, ship, to);
    let new = region_of(to.0, to.1, to.2);
    let old = world
        .objects
        .get_component_mut::<RegionCell>(&ship)
        .map(|cell| std::mem::replace(&mut cell.0, new));
    if let Some(old) = old.filter(|&old| old != new) {
        let aboard = riders(world, ship);
        let packets = description(world, ship);
        crate::game_loop::space::visibility::vehicle_changed_region(
            world,
            ship,
            (old, new),
            &aboard,
            &packets,
        );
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
    let next = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .and_then(|a| {
            let path = a.path?;
            a.run_state += 1;
            let point = path.get(a.run_state).copied();
            if point.is_none_or(|p| p.speed == 0) {
                a.path = None;
            }
            if let Some(p) = point.filter(|p| p.speed > 0) {
                take_point_speeds(a, &p);
            }
            point
        });
    match next {
        Some(point) if point.speed > 0 => {
            fly_to(world, ship, (point.x, point.y, point.z));
            return;
        }
        Some(point) => teleport(world, ship, point),
        None => {}
    }
    run_engine(world, ship, 10);
}

/// `Vehicle.teleToLocation`: riders are teleported with the ship, which
/// vanishes from where it was and appears at the point, facing its heading.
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
    broadcast::broadcast_near_region(
        world,
        region_of(from.x, from.y, from.z),
        &sp::delete_object(ship),
    );
    place(world, ship, (to.x, to.y, to.z));
    if let Some(p) = world.objects.get_component_mut::<Position>(&ship) {
        p.heading = to.heading;
    }
    broadcast::broadcast_near_region(world, region_of(to.x, to.y, to.z), &info(world, ship));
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
    apply_zones(world, ship);
}

fn set_teleporting(world: &mut World, ship: i32, on: bool) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.teleporting = on;
    }
}

/// `getPassengers()`.
pub(crate) fn riders(world: &mut World, ship: i32) -> Vec<i32> {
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

pub(super) fn seat_of(world: &World, player: i32) -> (i32, i32, i32) {
    world
        .objects
        .get_component::<InVehicle>(&player)
        .map_or((0, 0, 0), |v| (v.seat_x, v.seat_y, v.seat_z))
}

/// `AirShip.addPassenger`: aboard at the middle of the deck, where the ship
/// is.
pub(crate) fn add_passenger(world: &mut World, player: i32, ship: i32) {
    if world.objects.has_component::<InVehicle>(&player) {
        return;
    }
    let Some(at) = current_position(world, ship) else {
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
    set_position(world, player, at);
    crate::game_loop::space::zones::revalidate_zone(world, player, true);
    world
        .objects
        .remove_component::<crate::model::components::space::Movement>(&player);
}

/// `AirShip.oustPlayer` (and `ControllableAirShip`'s, which first relieves a
/// captain): `ExGetOffAirShip`, then off to the oust point.
pub(crate) fn oust_player(world: &mut World, ship: i32, rider: i32) {
    let oust = world.objects.get_component_mut::<AirShip>(&ship).map(|a| {
        if a.captain == rider {
            a.captain = 0;
        }
        a.oust
    });
    let Some(oust) = oust else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&rider);
    broadcast::broadcast_including_self(world, rider, &sp::ex_get_off_air_ship(rider, ship, oust));
    crate::game_loop::death::teleport_player(world, rider, oust.0, oust.1, oust.2);
}

/// `Vehicle.oustPlayers`: everyone aboard is set down at the oust point.
fn oust_players(world: &mut World, ship: i32) {
    for rider in riders(world, ship) {
        oust_player(world, ship, rider);
    }
}

/// `Player.deleteMe` → `oustPlayer` for someone logging out aboard: they will
/// wake up at the oust point, and a captain lets go of the helm.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    let Some(ship) = ship_of(world, player) else {
        return;
    };
    world.objects.remove_component::<InVehicle>(&player);
    let oust = world.objects.get_component_mut::<AirShip>(&ship).map(|a| {
        if a.captain == player {
            a.captain = 0;
        }
        a.oust
    });
    if let Some(oust) = oust {
        set_position(world, player, oust);
    }
}

/// `AirShip.deleteMe`: the ship stops where it is (`stopMove`, with its
/// `ExStopMoveAirShip`), sets everyone down, leaves its dock zone and is gone;
/// a clan airship's fuel is kept with its licence.
pub(crate) fn delete_ship(world: &mut World, ship: i32) {
    if !is_air_ship(world, ship) {
        return;
    }
    let at = current_position(world, ship);
    let was_moving = world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .is_some_and(|a| {
            a.move_seq += 1;
            a.path = None;
            a.moving_to.take().is_some()
        });
    if let Some(at) = at.filter(|_| was_moving) {
        place(world, ship, at);
        let heading = world
            .objects
            .get_component::<Position>(&ship)
            .map_or(0, |p| p.heading);
        broadcast::broadcast_near_region(
            world,
            region_of(at.0, at.1, at.2),
            &sp::ex_stop_move_air_ship(ship, at, heading),
        );
    }
    oust_players(world, ship);
    if let Some(at) = maybe_position(world, ship) {
        let region = region_of(at.x, at.y, at.z);
        if let Some(helm) = world
            .objects
            .get_component::<AirShip>(&ship)
            .map(|a| a.helm_id)
            .filter(|&h| h != 0)
        {
            broadcast::broadcast_near_region(world, region, &sp::delete_object(helm));
        }
        broadcast::broadcast_near_region(world, region, &sp::delete_object(ship));
    }
    leave_zones(world, ship);
    let a = world.objects.get_component::<AirShip>(&ship).cloned();
    world.air_ships.retain(|&s| s != ship);
    world.objects.despawn(&ship);
    if let Some(a) = a.filter(AirShip::is_controllable) {
        crate::game_loop::space::clan_airships::store(world, a.owner_id, a.fuel);
    }
}

// --- Dock zones ----------------------------------------------------------------

/// Which docks' zones `(x, y, z)` is in, as a bit per dock.
fn zones_at(zones: &[Option<&crate::data::zone_data::Zone>], (x, y, z): (i32, i32, i32)) -> u8 {
    zones
        .iter()
        .enumerate()
        .filter(|(_, zone)| zone.is_some_and(|zone| zone.contains(x, y, z)))
        .fold(0, |mask, (i, _)| mask | (1 << i))
}

fn dock_zones(world: &World) -> Vec<Option<&crate::data::zone_data::Zone>> {
    crate::game_loop::space::clan_airships::DOCKS
        .iter()
        .map(|d| world.data.zone_data.by_id(d.zone_id))
        .collect()
}

/// `ZoneRegion.revalidateZones` for a clan airship: the dock zones it has
/// left and entered since the last look (`onExitZone`, then `onEnterZone`).
fn apply_zones(world: &mut World, ship: i32) {
    let Some(a) = world.objects.get_component::<AirShip>(&ship) else {
        return;
    };
    if !a.is_controllable() {
        return;
    }
    let old = a.zones;
    let Some(at) = current_position(world, ship) else {
        return;
    };
    let new = zones_at(&dock_zones(world), at);
    set_zones(world, ship, old, new);
}

/// `removeFromZones`: a deleted ship leaves every dock zone.
fn leave_zones(world: &mut World, ship: i32) {
    let Some(old) = world
        .objects
        .get_component::<AirShip>(&ship)
        .filter(|a| a.is_controllable())
        .map(|a| a.zones)
    else {
        return;
    };
    set_zones(world, ship, old, 0);
}

fn set_zones(world: &mut World, ship: i32, old: u8, new: u8) {
    if let Some(a) = world.objects.get_component_mut::<AirShip>(&ship) {
        a.zones = new;
    }
    for dock in 0..crate::game_loop::space::clan_airships::DOCKS.len() {
        let bit = 1 << dock;
        if old & bit != 0 && new & bit == 0 {
            crate::game_loop::space::clan_airships::on_exit_dock(world, dock, ship);
        }
    }
    for dock in 0..crate::game_loop::space::clan_airships::DOCKS.len() {
        let bit = 1 << dock;
        if old & bit == 0 && new & bit != 0 {
            crate::game_loop::space::clan_airships::on_enter_dock(world, dock, ship);
        }
    }
}

/// Sampling step along a flight, in ticks (half a second: 140 units at full
/// speed).
const ZONE_SAMPLE_TICKS: u64 = 5;

/// Schedule the moment a clan airship in flight first crosses a dock zone's
/// edge, if it does before arriving. Java's zone check runs on every position
/// update; this finds the same moment to within a sampling step.
fn schedule_zone_edge(world: &mut World, ship: i32) {
    let Some(a) = world.objects.get_component::<AirShip>(&ship) else {
        return;
    };
    let Some(to) = a.moving_to.filter(|_| a.is_controllable()) else {
        return;
    };
    let zones = dock_zones(world);
    let end = a.start_tick + a.travel_ticks;
    let mut tick = world.tick;
    let edge = loop {
        tick += ZONE_SAMPLE_TICKS;
        if tick >= end {
            break None;
        }
        if zones_at(&zones, along(a, to, tick)) != a.zones {
            break Some(tick);
        }
    };
    let seq = a.move_seq;
    if let Some(tick) = edge {
        world
            .scheduler
            .schedule(tick, ScheduledTask::AirShipZoneEdge { ship, seq });
    }
}

/// The ship crosses a dock zone's edge mid-flight.
pub(crate) fn handle_zone_edge(world: &mut World, ship: i32, seq: u32) {
    if !world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.move_seq == seq && a.moving_to.is_some())
    {
        return;
    }
    if let Some(at) = current_position(world, ship) {
        place(world, ship, at);
    }
    apply_zones(world, ship);
    if world
        .objects
        .get_component::<AirShip>(&ship)
        .is_some_and(|a| a.move_seq == seq)
    {
        schedule_zone_edge(world, ship);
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
    // The bow swing, `isSitting() || isMovementDisabled()`, then
    // `!isInAirShip()` and the ship id: each an `ActionFailed`.
    let aboard = ship_of(world, player) == Some(ship);
    if crate::game_loop::space::boats::deck_walk_refused(world, player) || !aboard {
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
