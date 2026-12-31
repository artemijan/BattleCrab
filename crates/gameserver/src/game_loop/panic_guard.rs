//! A panic is contained to one unit of work; a repeating timer that panics
//! before re-arming stops. Too many in one window save everyone and exit
//! nonzero for a restart.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::game_loop::world::World;

const WINDOW_TICKS: u64 = 600;

/// One NPC failing on every think makes 60 a minute and must not reach this; a
/// tick step failing every tick makes 600.
const LIMIT: u32 = 100;

#[derive(Default)]
pub struct PanicLog {
    window_start: u64,
    count: u32,
    /// Unit tests see a contained panic as a failure, unless the test is about
    /// containing it.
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

    pub(crate) fn tripped(&self) -> bool {
        self.count >= LIMIT
    }
}

pub(crate) fn panics_contained() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("panics_contained"))
}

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
