//! Shared infrastructure; depends on external crates only, never on another
//! workspace crate.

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
pub mod number;
pub mod shutdown;
pub mod system_messages;
pub mod tls;
pub mod util;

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
