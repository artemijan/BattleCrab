//! Containing panics on the game thread.
//!
//! Java survives an exception in any task: each packet, timer and task-manager
//! beat runs under its own `catch`. This is the same boundary for the game
//! loop: one packet (`net::session`, which also drops the client), one timer,
//! one NPC's think, one service event, one tick step. The unit of work that
//! panicked is lost, everything else goes on. A repeating timer that panics
//! before it re-arms itself stops, as Java's `scheduleAtFixedRate` does.
//!
//! A panic that keeps coming back means a system is broken, not one input.
//! After [`LIMIT`] of them inside [`WINDOW_TICKS`] the loop stops, saves
//! everyone and exits nonzero for a restart.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::game_loop::world::World;

/// The length of one counting window: a minute.
const WINDOW_TICKS: u64 = 600;

/// Panics in one window that stop the server. One NPC failing on every think
/// makes 60 a minute and must not reach it; a tick step failing every tick
/// makes 600.
const LIMIT: u32 = 100;

/// The panics contained in the current window.
#[derive(Default)]
pub struct PanicLog {
    window_start: u64,
    count: u32,
    /// Unit tests see a contained panic as the failure it is, unless the test
    /// is about containing it.
    #[cfg(test)]
    pub contain_in_tests: bool,
}

impl PanicLog {
    fn record(&mut self, tick: u64) {
        if tick.saturating_sub(self.window_start) >= WINDOW_TICKS {
            self.window_start = tick;
            self.count = 0;
        }
        self.count += 1;
    }

    /// Whether the panics come so often that the server should restart.
    pub(crate) fn tripped(&self) -> bool {
        self.count >= LIMIT
    }
}

/// Every contained panic since the start, for the dashboard.
pub(crate) fn panics_contained() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("panics_contained"))
}

/// Run `f`, and keep a panic in it from leaving. Returns whether `f` ran to
/// its end. `what` names the work for the log, and is asked only on a panic.
pub(crate) fn contain(
    world: &mut World,
    what: impl FnOnce() -> String,
    f: impl FnOnce(&mut World),
) -> bool {
    match catch_unwind(AssertUnwindSafe(|| f(world))) {
        Ok(()) => true,
        Err(payload) => {
            note(world, &what(), payload);
            false
        }
    }
}

/// Log and count a caught panic. The message and place are already in the log,
/// from the panic hook.
pub(crate) fn note(world: &mut World, what: &str, payload: Box<dyn Any + Send>) {
    #[cfg(test)]
    if !world.panics.contain_in_tests {
        std::panic::resume_unwind(payload);
    }
    drop(payload);
    panics_contained().incr();
    world.panics.record(world.tick);
    tracing::error!("GameLoop: panic contained in {what}; the rest of the tick goes on.");
}
