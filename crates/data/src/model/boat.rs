use bevy_ecs::component::Component;
use commons::number::ToNumber;

/// The last stage's `then_ms` is ignored: the ferry departs at once.
#[derive(Debug, Clone)]
pub struct DwellStage {
    pub messages: Vec<u32>,
    pub then_ms: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Fare {
    /// The ticket item taken on departure; 0 = free passage.
    pub ticket_item_id: i32,
    pub oust: (i32, i32, i32),
}

#[derive(Debug, Clone)]
pub struct DockSchedule {
    pub char_id: i32,
    pub stages: Vec<DwellStage>,
    pub fare: Fare,
    /// `(delay in ms from departure, system message ids)`.
    pub voyage: Vec<(u64, Vec<u32>)>,
    /// Shouted while this ferry waits off a harbor that another one holds;
    /// `None` if the harbor is not checked.
    pub busy: Option<u32>,
    pub sound: Option<ShipSound>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShipSound {
    Boat,
    Docks,
}

#[derive(Debug, Clone, Copy)]
pub struct VehiclePathPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub move_speed: i32,
    pub rotation_speed: i32,
    pub dock: bool,
    pub schedule: Option<u16>,
    /// The ferry is set going again here, so `VehicleStarted(1)` goes out
    /// before the `VehicleDeparture`.
    pub starts_path: bool,
}

#[derive(Debug, Clone)]
pub struct RouteDef {
    pub waypoints: Vec<VehiclePathPoint>,
    pub schedules: Vec<DockSchedule>,
}

impl RouteDef {
    #[must_use]
    pub fn schedule_of(&self, wp: &VehiclePathPoint) -> Option<&DockSchedule> {
        wp.schedule.map(|i| &self.schedules[i as usize])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteId(u32);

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

#[derive(Debug, Clone, Copy, Component)]
pub struct Boat {
    pub route: RouteId,
    pub leg: usize,
    pub heading: i32,
    pub moving: bool,
    /// Stopped off a busy harbor but still on the voyage, so the in-transit
    /// lines still go out.
    pub waiting: bool,
    pub from: (i32, i32, i32),
    pub start_tick: u64,
    pub travel_ticks: u64,
    pub busy_polls: u16,
}

#[derive(Debug, Clone, Copy, Component)]
pub struct InVehicle {
    pub boat_object_id: i32,
    pub seat_x: i32,
    pub seat_y: i32,
    pub seat_z: i32,
}

impl InVehicle {
    #[must_use]
    pub fn seat(&self) -> (i32, i32, i32) {
        (self.seat_x, self.seat_y, self.seat_z)
    }
}

impl Boat {
    #[must_use]
    pub fn target(&self, route: &RouteDef) -> VehiclePathPoint {
        route.waypoints[self.leg]
    }
    pub fn advance(&mut self, route: &RouteDef) {
        self.leg = (self.leg + 1) % route.waypoints.len();
    }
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
