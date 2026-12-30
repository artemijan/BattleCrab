//! In-memory fixed-window limiter, keyed by an arbitrary string.
//!
//! This is load-bearing, not decorative: throttling is the primary defence
//! against online password guessing (DASHBOARD.md §5.2). Login is limited per-IP *and*
//! per-account, so one attacker cannot spread a spray across many IPs against
//! one account, nor walk many accounts from one IP.
//!
//! Deliberately in-process: a single dashboard instance is the deployment shape
//! (it must share a host with the game server anyway — §9). If this ever runs
//! multi-instance, this becomes per-instance and needs rethinking.
//!
//! The keys come from whoever calls, so their number is bounded. A full table
//! refuses keys it does not hold and never drops one that is still counting:
//! evicting would let an attacker push out their own spent budget.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Keys one limiter holds. An address or an account takes at most a few hundred
/// bytes, so a full table stays in the tens of megabytes.
const MAX_KEYS: usize = 50_000;

/// How often a full table looks for expired keys. A sweep visits every key, so
/// it must not run on each request that finds the table full.
const FULL_SWEEP_EVERY: Duration = Duration::from_secs(1);

pub struct RateLimiter {
    limit: u32,
    window: Duration,
    max_keys: usize,
    table: Mutex<Table>,
}

struct Table {
    /// Key → when its window started, and the attempts in it.
    hits: HashMap<String, (Instant, u32)>,
    last_sweep: Instant,
}

impl RateLimiter {
    pub fn new(limit: u32, window_secs: u64) -> Self {
        Self {
            limit,
            window: Duration::from_secs(window_secs),
            max_keys: MAX_KEYS,
            table: Mutex::new(Table {
                hits: HashMap::new(),
                last_sweep: Instant::now(),
            }),
        }
    }

    /// Records an attempt. Returns false when the caller should be rejected:
    /// the key is over its limit, or it is new and the table is full.
    pub fn check(&self, key: &str) -> bool {
        self.check_at(key, true, Instant::now())
    }

    /// [`check`](Self::check) for a key that is only counted if it already is:
    /// a new one passes and leaves nothing behind.
    pub fn check_known(&self, key: &str) -> bool {
        self.check_at(key, false, Instant::now())
    }

    fn check_at(&self, key: &str, record_new: bool, now: Instant) -> bool {
        let mut table = self.table.lock().unwrap_or_else(|e| e.into_inner());

        let sweep_every = if table.hits.len() >= self.max_keys {
            FULL_SWEEP_EVERY.min(self.window)
        } else {
            self.window
        };
        if now.duration_since(table.last_sweep) >= sweep_every {
            table
                .hits
                .retain(|_, (started, _)| now.duration_since(*started) < self.window);
            table.last_sweep = now;
        }

        if let Some(entry) = table.hits.get_mut(key) {
            if now.duration_since(entry.0) >= self.window {
                *entry = (now, 0);
            }
            entry.1 = entry.1.saturating_add(1);
            return entry.1 <= self.limit;
        }
        if !record_new {
            return true;
        }
        if table.hits.len() >= self.max_keys {
            return false;
        }
        table.hits.insert(key.to_string(), (now, 1));
        self.limit >= 1
    }

    /// Clears a key's budget and returns the attempts it had spent.
    pub fn take(&self, key: &str) -> u32 {
        let mut table = self.table.lock().unwrap_or_else(|e| e.into_inner());
        table.hits.remove(key).map_or(0, |(_, spent)| spent)
    }

    /// Gives a key back `attempts` of those it has spent.
    pub fn refund(&self, key: &str, attempts: u32) {
        let mut table = self.table.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, spent)) = table.hits.get_mut(key) {
            *spent = spent.saturating_sub(attempts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_up_to_the_limit_then_rejects() {
        let rl = RateLimiter::new(3, 60);
        assert!(rl.check("a"));
        assert!(rl.check("a"));
        assert!(rl.check("a"));
        assert!(!rl.check("a"));
    }

    #[test]
    fn keys_are_independent() {
        let rl = RateLimiter::new(1, 60);
        assert!(rl.check("a"));
        assert!(!rl.check("a"));
        assert!(rl.check("b"));
    }

    #[test]
    fn the_window_rolls_over() {
        let rl = RateLimiter::new(1, 60);
        let t0 = Instant::now();
        assert!(rl.check_at("a", true, t0));
        assert!(!rl.check_at("a", true, t0 + Duration::from_secs(30)));
        assert!(rl.check_at("a", true, t0 + Duration::from_secs(61)));
    }

    /// Filling the table neither grows it past its size nor buys anyone a fresh
    /// budget, and it takes new keys again once the old ones have expired.
    #[test]
    fn a_full_table_refuses_new_keys_and_keeps_the_old_counts() {
        let rl = RateLimiter {
            max_keys: 2,
            ..RateLimiter::new(1, 60)
        };
        let t0 = Instant::now();
        let at = |secs| t0 + Duration::from_secs(secs);
        assert!(rl.check_at("spent", true, at(0)));
        assert!(rl.check_at("b", true, at(0)));
        for i in 0..100 {
            assert!(!rl.check_at(&format!("new{i}"), true, at(30)));
        }
        assert_eq!(rl.table.lock().unwrap().hits.len(), 2);
        assert!(!rl.check_at("spent", true, at(30)), "still over its limit");

        assert!(rl.check_at("new", true, at(61)));
        assert_eq!(rl.table.lock().unwrap().hits.len(), 1);
    }

    /// Expired keys go even when the table never fills.
    #[test]
    fn expired_keys_are_dropped_with_time() {
        let rl = RateLimiter::new(1, 60);
        let t0 = Instant::now();
        for i in 0..100 {
            rl.check_at(&format!("old{i}"), true, t0);
        }
        rl.check_at("new", true, t0 + Duration::from_secs(61));
        assert_eq!(rl.table.lock().unwrap().hits.len(), 1);
    }

    #[test]
    fn a_known_key_is_counted_and_a_new_one_is_not_recorded() {
        let rl = RateLimiter::new(1, 60);
        assert!(rl.check_known("a"));
        assert!(rl.check("a"), "the first recorded attempt");
        assert!(!rl.check_known("a"));
    }

    #[test]
    fn take_restores_the_budget_and_tells_what_was_spent() {
        let rl = RateLimiter::new(1, 60);
        assert!(rl.check("a"));
        assert!(!rl.check("a"));
        assert_eq!(rl.take("a"), 2);
        assert_eq!(rl.take("a"), 0);
        assert!(rl.check("a"));
    }

    #[test]
    fn a_refund_gives_back_only_that_much() {
        let rl = RateLimiter::new(3, 60);
        for _ in 0..3 {
            assert!(rl.check("a"));
        }
        rl.refund("a", 1);
        assert!(rl.check("a"));
        assert!(!rl.check("a"));
        rl.refund("a", 100);
        rl.refund("unknown", 1);
        assert!(rl.check("a"));
    }
}
