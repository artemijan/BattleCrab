//! What the dashboard sees of the DB thread's health (`docs/MONITORING.md`
//! §2): writes that were lost, saves that had to wait, and how much work is
//! queued behind them.

use std::sync::OnceLock;
use std::time::Duration;

use commons::metrics::{Counter, Gauge, counter, gauge};

/// Writes given up on. Each also logs a line; the change then lives only in
/// the game's memory.
pub(crate) fn writes_failed() -> &'static Counter {
    static C: OnceLock<Counter> = OnceLock::new();
    C.get_or_init(|| counter("db_writes_failed"))
}

/// Report the loss of the write `what`.
pub(crate) fn write_failed(what: &str, error: &entities::sea_orm::DbErr) {
    writes_failed().incr();
    tracing::warn!("DB thread: {what} failed: {error}");
}

/// Character saves tried again after a temporary error. Nothing is lost yet,
/// but the database is not taking writes.
pub(crate) fn save_retries() -> &'static Counter {
    static C: OnceLock<Counter> = OnceLock::new();
    C.get_or_init(|| counter("player_save_retries"))
}

/// Commands waiting for the DB thread, once a second while one is running and
/// after each.
pub(crate) fn queue_depth() -> &'static Gauge {
    static G: OnceLock<Gauge> = OnceLock::new();
    G.get_or_init(|| gauge("db_queue_depth"))
}

/// Register the series, so they read 0 from the first sample.
pub fn register_metrics() {
    writes_failed();
    save_retries();
    queue_depth().set(0);
}

/// The wait before retry number `attempt` (from 0): 100 ms, doubling to 5 s.
pub(crate) fn retry_delay(attempt: u32) -> Duration {
    Duration::from_millis((100u64 << attempt.min(6)).min(5000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_slow_down_to_five_seconds() {
        assert_eq!(retry_delay(0), Duration::from_millis(100));
        assert_eq!(retry_delay(3), Duration::from_millis(800));
        assert_eq!(retry_delay(6), Duration::from_secs(5));
        assert_eq!(retry_delay(u32::MAX), Duration::from_secs(5));
    }
}
