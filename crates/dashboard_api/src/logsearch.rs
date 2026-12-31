use std::sync::Arc;
use std::time::Duration;

use commons::logsearch::{Bounds, Source};

use crate::config::DashboardConfig;

pub const DASHBOARD_AUDIT_DIR: &str = "log/audit-dashboard";

pub const DASHBOARD_SERVICE: &str = "dashboard_api";

pub struct LogSearch {
    pub local: Source,
    pub bounds: Bounds,
    /// One permit per running search, local or remote.
    pub permits: Arc<tokio::sync::Semaphore>,
}

impl LogSearch {
    #[must_use]
    pub fn new(local: Source, bounds: Bounds, concurrency: usize) -> Self {
        Self {
            local,
            bounds,
            permits: Arc::new(tokio::sync::Semaphore::new(concurrency.max(1))),
        }
    }

    pub fn from_config(config: &DashboardConfig) -> Option<Arc<Self>> {
        if !config.log_search_enabled {
            tracing::info!("log search: disabled (LogSearchEnabled = False)");
            return None;
        }
        Some(Arc::new(Self::new(
            Source::resolve(DASHBOARD_SERVICE, "dist/game/", DASHBOARD_AUDIT_DIR),
            Bounds {
                max_bytes: config.log_search_max_bytes,
                deadline: Duration::from_millis(config.log_search_timeout_ms),
            },
            config.log_search_concurrency,
        )))
    }
}
