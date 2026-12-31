//! Port of `org.l2jmobius.commons` — shared infrastructure for the login
//! server, the game server crates and the dashboard: config files, logging and
//! audit, crypto, packet framing, metrics and the monitor, the system-message
//! table, shutdown and small utilities.
//!
//! The bottom of the workspace: depends on external crates only, never on
//! another workspace crate (docs/CONVENTIONS.md).

pub mod audit;
pub mod config;
pub mod cron;
pub mod crypt;
pub mod db;
pub mod logging;
pub mod logsearch;
pub mod metrics;
pub mod monitor;
pub mod network;
pub mod shutdown;
pub mod system_messages;
pub mod tls;
pub mod unsigned;
pub mod util;

/// `assert!(x.is_empty())` that shows what `x` held.
#[macro_export]
macro_rules! assert_empty {
    ($held:expr $(,)?) => {
        $crate::assert_empty!($held, "expected nothing")
    };
    ($held:expr, $($why:tt)+) => {{
        let held = &$held;
        assert!(held.is_empty(), "{}: {held:?}", format_args!($($why)+));
    }};
}
