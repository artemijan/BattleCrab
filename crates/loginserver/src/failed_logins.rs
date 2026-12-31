//! A good login takes back only that account's failures, or an attacker with an
//! own account could reset the limit; the others expire with time.

use std::collections::HashMap;

/// How long a failure counts when bans are permanent.
const DEFAULT_WINDOW_MS: i64 = 15 * 60 * 1000;

pub struct FailedLogins {
    window_ms: i64,
    by_ip: HashMap<String, Vec<(String, i64)>>,
    last_sweep: i64,
}

impl FailedLogins {
    /// Failures count for as long as the ban they lead to, so slow guessing is
    /// no faster than being banned.
    #[must_use]
    pub fn new(block_after_ban_ms: i64) -> Self {
        Self {
            window_ms: if block_after_ban_ms > 0 {
                block_after_ban_ms
            } else {
                DEFAULT_WINDOW_MS
            },
            by_ip: HashMap::new(),
            last_sweep: 0,
        }
    }

    pub fn record(&mut self, ip: &str, account: &str, now: i64) -> usize {
        let since = now - self.window_ms;
        if self.last_sweep <= since {
            self.by_ip
                .retain(|_, failures| failures.iter().any(|(_, at)| *at > since));
            self.last_sweep = now;
        }
        let failures = self.by_ip.entry(ip.to_string()).or_default();
        failures.retain(|(_, at)| *at > since);
        failures.push((account.to_string(), now));
        failures.len()
    }

    pub fn logged_in(&mut self, ip: &str, account: &str) {
        if let Some(failures) = self.by_ip.get_mut(ip) {
            failures.retain(|(on, _)| on != account);
            if failures.is_empty() {
                self.by_ip.remove(ip);
            }
        }
    }

    pub fn forget(&mut self, ip: &str) {
        self.by_ip.remove(ip);
    }
}

#[cfg(test)]
mod tests {
    use super::FailedLogins;

    #[test]
    fn a_login_takes_back_only_the_failures_on_its_own_account() {
        let mut failed = FailedLogins::new(1000);
        failed.record("ip", "victim", 0);
        failed.record("ip", "own", 1);
        failed.logged_in("ip", "own");
        assert_eq!(failed.record("ip", "victim", 2), 2);
        failed.logged_in("ip", "victim");
        assert_eq!(failed.record("ip", "victim", 3), 1);
    }

    #[test]
    fn failures_are_forgotten_with_time() {
        let mut failed = FailedLogins::new(1000);
        assert_eq!(failed.record("ip", "a", 5000), 1);
        assert_eq!(failed.record("ip", "b", 5999), 2);
        assert_eq!(failed.record("ip", "c", 6000), 2, "the first has expired");
        for i in 0..100 {
            failed.record(&format!("ip{i}"), "a", 6000);
        }
        failed.record("ip", "a", 9000);
        assert_eq!(failed.by_ip.len(), 1, "old addresses are swept out");
    }

    #[test]
    fn addresses_are_counted_apart_and_start_over_after_a_ban() {
        let mut failed = FailedLogins::new(0);
        assert_eq!(failed.record("one", "a", 1), 1);
        assert_eq!(failed.record("two", "a", 2), 1);
        failed.forget("one");
        assert_eq!(failed.record("one", "a", 3), 1);
    }
}
