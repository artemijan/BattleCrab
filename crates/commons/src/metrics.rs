//! Counters and gauges — the third answer, next to diagnostics and audit.
//!
//! Logs answer *what happened to this player*. Audit answers *what did this
//! account do, months ago*. Neither answers *how is the server doing right
//! now*, and reaching for log lines to answer it is what creates the volume
//! problem [`crate::logging`] then has to shed. A counter costs one relaxed
//! atomic add and stays one number no matter how often it fires.
//!
//! Deliberately tiny: an atomic per metric and a name-keyed registry. Nothing
//! here writes anywhere — [`crate::monitor`] samples [`readings`] into its
//! ring, and the dashboard's monitoring page charts them
//! (`docs/MONITORING.md`).
//!
//! ```ignore
//! metrics::counter("packets_handled").incr();
//! metrics::gauge("players_online").set(world.clients.len() as u64);
//! ```

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::util::lock;

#[derive(Clone)]
pub struct Counter(Arc<AtomicU64>);

impl Counter {
    pub fn incr(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    pub fn add(&self, n: u64) {
        self.0.fetch_add(n, Ordering::Relaxed);
    }

    #[must_use]
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone)]
pub struct Gauge(Arc<AtomicU64>);

impl Gauge {
    pub fn set(&self, v: u64) {
        self.0.store(v, Ordering::Relaxed);
    }

    #[must_use]
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    pub fn incr(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    /// Saturates at zero, so a close that races ahead of its open cannot wrap.
    pub fn decr(&self) {
        let _ = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some(v.saturating_sub(1))
            });
    }

    #[must_use = "the gauge is decremented when the guard drops"]
    pub fn hold(&self) -> GaugeHold {
        self.incr();
        GaugeHold(self.clone())
    }
}

pub struct GaugeHold(Gauge);

impl Drop for GaugeHold {
    fn drop(&mut self) {
        self.0.decr();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Counter,
    Gauge,
}

type Registry = Mutex<BTreeMap<String, (Kind, Arc<AtomicU64>)>>;

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// The first registration fixes the kind; a later one under the other kind
/// shares the slot.
fn slot(name: &str, kind: Kind) -> Arc<AtomicU64> {
    lock(registry())
        .entry(name.to_string())
        .or_insert_with(|| (kind, Arc::new(AtomicU64::new(0))))
        .1
        .clone()
}

/// Hold the handle in a hot path: the lookup takes a lock.
#[must_use]
pub fn counter(name: &str) -> Counter {
    Counter(slot(name, Kind::Counter))
}

#[must_use]
pub fn gauge(name: &str) -> Gauge {
    Gauge(slot(name, Kind::Gauge))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub name: String,
    pub kind: Kind,
    pub value: u64,
}

#[must_use]
pub fn readings() -> Vec<Reading> {
    lock(registry())
        .iter()
        .map(|(name, (kind, v))| Reading {
            name: name.clone(),
            kind: *kind,
            value: v.load(Ordering::Relaxed),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_accumulate_and_share_one_slot() {
        let a = counter("test_shared_counter");
        let b = counter("test_shared_counter");
        a.incr();
        b.add(4);
        assert_eq!(a.get(), 5);
        assert_eq!(b.get(), 5);
    }

    #[test]
    fn gauges_move_in_both_directions_but_not_below_zero() {
        let g = gauge("test_gauge");
        g.set(10);
        assert_eq!(g.get(), 10);
        g.set(1);
        assert_eq!(g.get(), 1, "set lowers it too");
        g.incr();
        g.incr();
        assert_eq!(g.get(), 3);
        for left in [2, 1, 0] {
            g.decr();
            assert_eq!(g.get(), left);
        }
        g.decr();
        assert_eq!(g.get(), 0, "a decr below zero must not wrap to u64::MAX");
    }

    #[test]
    fn gauge_hold_gives_its_slot_back_even_on_panic() {
        let g = gauge("test_gauge_hold");
        g.set(0);
        let held = g.hold();
        assert_eq!(g.get(), 1);
        drop(held);
        assert_eq!(g.get(), 0);

        let g2 = g.clone();
        let _ = std::panic::catch_unwind(move || {
            let _held = g2.hold();
            panic!("connection task blew up");
        });
        assert_eq!(g.get(), 0, "unwinding must still run the decrement");
    }

    #[test]
    fn readings_carry_the_kind_of_the_first_registration() {
        counter("test_kind_counter").incr();
        gauge("test_kind_gauge").set(7);
        let _ = gauge("test_kind_counter");
        let all = readings();
        let find = |n: &str| all.iter().find(|r| r.name == n).cloned().unwrap();
        assert_eq!(find("test_kind_counter").kind, Kind::Counter);
        assert_eq!(find("test_kind_gauge").kind, Kind::Gauge);
        assert_eq!(find("test_kind_gauge").value, 7);
    }
}
