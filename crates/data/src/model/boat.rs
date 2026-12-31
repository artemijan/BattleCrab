//! Boat (vehicle) model (G24.5) — a scheduled ferry that cycles a fixed route.
//! Java `model/actor/instance/Boat` + `VehiclePathPoint`. The boat is a world
//! object (position + heading) but neither a player nor an NPC, so it carries
//! only this component and does not appear in NPC/player queries.
//!
//! Route data (waypoints + dock schedules) is owned by the [`BoatRoutes`]
//! registry on `World`; the [`Boat`] component and boat scheduler tasks refer
//! to it by [`RouteId`]/index, so components stay plain `Copy` data and routes
//! can be built at runtime (boot, tests, or a future data loader).

use bevy_ecs::component::Component;
use commons::number::ToNumber;

/// One announcement stage of a harbor dwell (Java boat-script `run()` `case`):
/// broadcast these system-message ids, then wait `then_ms` before the next
/// stage. After the final stage the ferry weighs anchor (its `then_ms` is
/// ignored — Java departs in the same `case` that shouts "leaving now").
#[derive(Debug, Clone)]
pub struct DwellStage {
    /// `SystemMessageId` ids to broadcast as `CreatureSay(BOAT, ...)`.
    pub messages: Vec<u32>,
    /// Delay before the next stage fires.
    pub then_ms: u64,
}

/// The fare collected when the ferry departs a harbor (Java `Vehicle.payForRide`):
/// the boat-ticket item id and where a rider without one is put ashore.
#[derive(Debug, Clone, Copy)]
pub struct Fare {
    /// The ticket item consumed on departure, or 0 for free passage (Innadril).
    pub ticket_item_id: i32,
    /// Where a ticketless rider is teleported (the `oust` args in the scripts).
    pub oust: (i32, i32, i32),
}

/// The dwell schedule for a harbor waypoint (a boat script's per-dock cadence):
/// the `CreatureSay` sender id (Java uses 801 for every ferry), the ordered
/// announcement stages starting with the "arrived" shout fired on docking, and
/// the fare collected when the ferry finally departs.
#[derive(Debug, Clone)]
pub struct DockSchedule {
    pub char_id: i32,
    pub stages: Vec<DwellStage>,
    pub fare: Fare,
    /// In-transit "the ferry will arrive in ~N minutes" shouts fired after
    /// leaving this harbor: `(delay_ms_from_departure, message_ids)`. Empty for
    /// ferries that make no such announcement (Rune↔Primeval).
    pub voyage: Vec<(u64, Vec<u32>)>,
    /// The "the ferry … has been delayed" line shouted while another ferry is
    /// anchored at this harbor and this one waits off it (Java's
    /// `dockBusy` branch). `None`: the script does not check this harbor.
    pub busy: Option<u32>,
    /// Who hears `itemsound.ship_arrival_departure` when the ferry anchors
    /// here and when it leaves; `None` for silence.
    pub sound: Option<ShipSound>,
}

/// The audience of a ferry's arrival/departure sound: `BoatGludinRune` sends
/// it with `_boat.broadcastPacket` (everyone who sees the ferry), the other
/// two scripts with `BoatManager.broadcastPackets` around both harbors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShipSound {
    Boat,
    Docks,
}

/// One waypoint of a route (Java `VehiclePathPoint`): the target position, the
/// move speed used to reach it, and the rotation speed.
#[derive(Debug, Clone, Copy)]
pub struct VehiclePathPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub move_speed: i32,
    pub rotation_speed: i32,
    /// A harbor: the ferry anchors here for a dwell, and only while anchored can
    /// players board or disembark (Java gates both on `!boat.isMoving()`).
    pub dock: bool,
    /// Index into [`RouteDef::schedules`] of this harbor's staged departure
    /// announcements, if any. Docks without a schedule dwell silently for a
    /// default period.
    pub schedule: Option<u16>,
    /// The first point of one of the script's paths (`executePath`): the
    /// ferry was stopped and is set going again here, which `BoatAI.moveTo`
    /// announces with `VehicleStarted(1)` ahead of the `VehicleDeparture`.
    pub starts_path: bool,
}

/// A ferry route: the whole cycle of waypoints (legs flattened; the boat loops
/// back to index 0) plus the dock schedules its harbor waypoints refer to.
#[derive(Debug, Clone)]
pub struct RouteDef {
    pub waypoints: Vec<VehiclePathPoint>,
    pub schedules: Vec<DockSchedule>,
}

impl RouteDef {
    /// The dwell schedule of a harbor waypoint, if it has one.
    #[must_use]
    pub fn schedule_of(&self, wp: &VehiclePathPoint) -> Option<&DockSchedule> {
        wp.schedule.map(|i| &self.schedules[i as usize])
    }
}

/// Handle to a route registered in [`BoatRoutes`] — what [`Boat`] components
/// and boat scheduler tasks store instead of borrowing the route data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteId(u32);

/// The ferry route registry (`World::boat_routes`): routes are registered once
/// (at boot by `spawn_boats`, or per-test for synthetic routes) and never
/// removed, so a `RouteId` stays valid for the life of the world.
#[derive(Debug, Default)]
pub struct BoatRoutes(Vec<RouteDef>);

impl BoatRoutes {
    pub fn register(&mut self, def: RouteDef) -> RouteId {
        let id = RouteId(self.0.len().to_u32());
        self.0.push(def);
        id
    }

    #[must_use]
    pub fn get(&self, id: RouteId) -> &RouteDef {
        &self.0[id.0 as usize]
    }
}

/// A ferry and its progress along a cyclic route.
#[derive(Debug, Clone, Copy, Component)]
pub struct Boat {
    /// The route this ferry cycles, in `World::boat_routes`.
    pub route: RouteId,
    /// The waypoint index the boat is currently sailing toward.
    pub leg: usize,
    /// Current facing (updated toward each waypoint).
    pub heading: i32,
    /// Whether the boat is under way (Java `Vehicle.isMoving`). Boarding is
    /// only allowed while `false` (anchored at a dock, or stopped off a busy
    /// harbor).
    pub moving: bool,
    /// Stopped off a busy harbor (Java's `dockBusy` polls): still the voyage,
    /// so its in-transit lines go out.
    pub waiting: bool,
    /// Where the current leg began and when, and how many ticks it takes:
    /// the line `Vehicle.updatePosition` moves the ferry (and everyone aboard)
    /// along between waypoints.
    pub from: (i32, i32, i32),
    pub start_tick: u64,
    pub travel_ticks: u64,
    /// Java's `_shoutCount`: polls spent waiting off a busy harbor (the delay
    /// line is shouted on poll 0, and again every 36 polls).
    pub busy_polls: u16,
}

/// A player riding a boat (Java `Player._vehicle` + `_inVehiclePosition`): the
/// boat they're on and their seat position **relative to** the boat's origin.
#[derive(Debug, Clone, Copy, Component)]
pub struct InVehicle {
    pub boat_object_id: i32,
    pub seat_x: i32,
    pub seat_y: i32,
    pub seat_z: i32,
}

impl InVehicle {
    /// The place in the vehicle, from its middle.
    #[must_use]
    pub fn seat(&self) -> (i32, i32, i32) {
        (self.seat_x, self.seat_y, self.seat_z)
    }
}

impl Boat {
    /// The waypoint the boat is heading to (`route` must be this boat's route).
    #[must_use]
    pub fn target(&self, route: &RouteDef) -> VehiclePathPoint {
        route.waypoints[self.leg]
    }
    /// Advance to the next waypoint (wrapping the cycle).
    pub fn advance(&mut self, route: &RouteDef) {
        self.leg = (self.leg + 1) % route.waypoints.len();
    }
    /// Where the ferry is at `tick` on its current leg toward `to`.
    #[must_use]
    pub fn along(&self, to: (i32, i32, i32), tick: u64) -> (i32, i32, i32) {
        let t = if self.travel_ticks == 0 {
            1.0
        } else {
            (tick.saturating_sub(self.start_tick).to_f64() / self.travel_ticks.to_f64()).min(1.0)
        };
        let lerp = |a: i32, b: i32| a + (f64::from(b - a) * t).round().to_i32();
        (
            lerp(self.from.0, to.0),
            lerp(self.from.1, to.1),
            lerp(self.from.2, to.2),
        )
    }
}
