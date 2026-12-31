//! Noticing a game loop that hangs.
//!
//! A panic ends or is contained (`panic_guard`), but a handler that never
//! returns stops the world for everyone while the process looks alive. The
//! loop beats a [`Heartbeat`] at each step and `main` waits on
//! [`Heartbeat::stalled`]: when the beats stop for [`STALL_SECS`], it flushes
//! the queued database writes and exits nonzero, and systemd starts the server
//! again. What the players did since their last save is lost: the world belongs
//! to the thread that hangs.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::game_loop::EventLabel;

/// Polls without a beat, a second apart, that mean a hang. Far above anything
/// legitimate: a tick is 100 ms, the slowest GM reload takes seconds.
pub const STALL_SECS: u32 = 60;

/// What the loop is doing, for the log line that names the culprit.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Activity {
    Step(&'static str),
    Event(EventLabel),
}

impl std::fmt::Display for Activity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Activity::Step(name) => write!(f, "step {name}"),
            Activity::Event(label) => write!(f, "event {label}"),
        }
    }
}

struct Inner {
    /// 0 while the loop is not running (boot, the shutdown saves): not watched.
    beats: AtomicU64,
    activity: Mutex<Activity>,
}

/// Shared by the game thread, which beats, and `main`, which watches.
#[derive(Clone)]
pub struct Heartbeat(Arc<Inner>);

impl Default for Heartbeat {
    fn default() -> Self {
        Self(Arc::new(Inner {
            beats: AtomicU64::new(0),
            activity: Mutex::new(Activity::Step("boot")),
        }))
    }
}

impl Heartbeat {
    /// The loop is alive and starts on `activity`.
    pub(crate) fn beat(&self, activity: Activity) {
        *self
            .0
            .activity
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = activity;
        self.0.beats.fetch_add(1, Ordering::Relaxed);
    }

    /// The loop ended by itself; stop watching.
    pub(crate) fn rest(&self) {
        self.0.beats.store(0, Ordering::Relaxed);
    }

    /// Resolves when the loop has not beaten for `polls` polls `every` apart,
    /// with what it was doing.
    ///
    /// Counted in polls and not in elapsed time, so a machine that was
    /// suspended does not look like a hang.
    pub async fn stalled(&self, polls: u32, every: Duration) -> String {
        let mut last = 0;
        let mut silent = 0;
        loop {
            tokio::time::sleep(every).await;
            let beats = self.0.beats.load(Ordering::Relaxed);
            if beats == 0 || beats != last {
                last = beats;
                silent = 0;
                continue;
            }
            silent += 1;
            if silent >= polls {
                let activity = *self
                    .0
                    .activity
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                return activity.to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLL: Duration = Duration::from_millis(5);

    async fn stalls_within(heartbeat: &Heartbeat, ms: u64) -> Option<String> {
        tokio::time::timeout(Duration::from_millis(ms), heartbeat.stalled(4, POLL))
            .await
            .ok()
    }

    #[tokio::test]
    async fn a_loop_that_stops_beating_is_named() {
        let heartbeat = Heartbeat::default();
        heartbeat.beat(Activity::Step("npc_ai"));
        let culprit = stalls_within(&heartbeat, 10_000).await;
        assert_eq!(culprit.as_deref(), Some("step npc_ai"));
    }

    /// Neither the boot, which takes longer than the limit, nor the shutdown
    /// saves are a hang.
    #[tokio::test]
    async fn a_loop_that_is_not_running_is_not_watched() {
        let heartbeat = Heartbeat::default();
        assert_eq!(stalls_within(&heartbeat, 100).await, None);
        heartbeat.beat(Activity::Step("events"));
        heartbeat.rest();
        assert_eq!(stalls_within(&heartbeat, 100).await, None);
    }
}
