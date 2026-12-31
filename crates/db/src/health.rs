use std::sync::OnceLock;
use std::time::Duration;

use commons::metrics::{Counter, Gauge, counter, gauge};

pub(crate) fn writes_failed() -> &'static Counter {
    static C: OnceLock<Counter> = OnceLock::new();
    C.get_or_init(|| counter("db_writes_failed"))
}

pub(crate) fn write_failed(what: &str, error: &entities::sea_orm::DbErr) {
    writes_failed().incr();
    tracing::warn!("DB thread: {what} failed: {error}");
}

pub(crate) fn save_retries() -> &'static Counter {
    static C: OnceLock<Counter> = OnceLock::new();
    C.get_or_init(|| counter("player_save_retries"))
}

pub(crate) fn queue_depth() -> &'static Gauge {
    static G: OnceLock<Gauge> = OnceLock::new();
    G.get_or_init(|| gauge("db_queue_depth"))
}

pub fn register_metrics() {
    writes_failed();
    save_retries();
    queue_depth().set(0);
}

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
