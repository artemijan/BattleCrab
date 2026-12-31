//! The wrong passwords each address has typed lately, for the automatic ban
//! (`LoginTryBeforeBan`).
//!
//! Java keeps one number per address and clears it on any good login, so
//! somebody with an account of their own never reached the limit: four guesses
//! at another account, one login, four more. Here a login only takes back the
//! failures on **that** account, a deliberate difference. The others are
//! forgotten with time instead, or the players behind one shared address would
//! add up to a ban over a day.

use std::collections::HashMap;

/// How long a failure counts when `LoginBlockAfterBan` says bans are permanent.
const DEFAULT_WINDOW_MS: i64 = 15 * 60 * 1000;

pub struct FailedLogins {
    window_ms: i64,
    /// Address → the account each failure was on, and when.
    by_ip: HashMap<String, Vec<(String, i64)>>,
    last_sweep: i64,
}

impl FailedLogins {
    /// Failures count for as long as the ban they lead to: guessing slowly
    /// enough to stay below the limit is then no faster than being banned.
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

    /// Notes a failure of `ip` on `account`. Returns how many it has now.
    pub fn record(&mut self, ip: &str, account: &str, now: i64) -> usize {
        let since = now - self.window_ms;
        // Addresses that never come back leave nothing behind.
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

    /// The right password for `account` came from `ip`: its failures there were
    /// typos.
    pub fn logged_in(&mut self, ip: &str, account: &str) {
        if let Some(failures) = self.by_ip.get_mut(ip) {
            failures.retain(|(on, _)| on != account);
            if failures.is_empty() {
                self.by_ip.remove(ip);
            }
        }
    }

    /// Starts `ip` over, once it is banned.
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
