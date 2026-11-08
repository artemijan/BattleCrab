//! A shuttle (Java `Shuttle` + `ShuttleStop`): a vehicle that rides its
//! routes on `ShuttleEngine`'s cycle. Its riders carry the same
//! [`InVehicle`](crate::model::boat::InVehicle) a boat's do. The vehicle
//! itself is told apart by this component.

use bevy_ecs::component::Component;

/// One stop's door (`ShuttleStop`): open or not, and when it last changed.
#[derive(Debug, Clone)]
pub struct ShuttleStopState {
    pub id: i32,
    pub dimensions: Vec<(i32, i32, i32)>,
    pub open: bool,
    /// `_lastDoorStatusChanges`, epoch ms. A stop starts open, "changed" at
    /// its creation.
    pub changed_at_ms: i64,
}

impl ShuttleStopState {
    /// `openDoor` / `closeDoor`: a change only when the state differs.
    pub fn set_open(&mut self, open: bool, now_ms: i64) {
        if self.open != open {
            self.open = open;
            self.changed_at_ms = now_ms;
        }
    }

    /// `hasDoorChanged`: within the last second.
    pub fn has_changed(&self, now_ms: i64) -> bool {
        now_ms - self.changed_at_ms <= 1000
    }
}

#[derive(Debug, Clone, Component)]
pub struct Shuttle {
    /// The `ShuttleData.xml` id (`getId`).
    pub id: i32,
    /// `ShuttleEngine`'s two world doors.
    pub doors: [i32; 2],
    pub stops: Vec<ShuttleStopState>,
    pub routes: Vec<Vec<(i32, i32, i32)>>,
    /// `ShuttleEngine._cycle`, 0..5.
    pub cycle: u8,
    /// `getStat().getMoveSpeed()` / `getRotationSpeed()`.
    pub move_speed: i32,
    pub rotation_speed: i32,
    /// `_currentPath` (a route index) and `_runState` (the point it heads
    /// for).
    pub path: Option<usize>,
    pub run_state: usize,
    /// The leg under way: where it started, where it ends, and the epoch-ms
    /// window it takes. The stored position stays at `from` until arrival;
    /// [`Shuttle::current_xyz`] interpolates. Riders are moved at arrival.
    pub leg: Option<ShuttleLeg>,
}

#[derive(Debug, Clone, Copy)]
pub struct ShuttleLeg {
    pub from: (i32, i32, i32),
    pub to: (i32, i32, i32),
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Shuttle {
    /// Where the shuttle is at `now_ms`: on its leg if one is under way,
    /// else `rest`, its stored position.
    pub fn current_xyz(&self, rest: (i32, i32, i32), now_ms: i64) -> (i32, i32, i32) {
        let Some(leg) = self.leg else {
            return rest;
        };
        let span = (leg.end_ms - leg.start_ms).max(1) as f64;
        let t = ((now_ms - leg.start_ms) as f64 / span).clamp(0.0, 1.0);
        let lerp = |a: i32, b: i32| a + ((b - a) as f64 * t) as i32;
        (
            lerp(leg.from.0, leg.to.0),
            lerp(leg.from.1, leg.to.1),
            lerp(leg.from.2, leg.to.2),
        )
    }
}
