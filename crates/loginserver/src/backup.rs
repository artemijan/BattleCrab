use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use commons::db::Backend;
use commons::db::backup::Folder;
use commons::number::ToNumber;
use tracing::{info, warn};

use crate::config::{LOGIN_ROOT, LoginConfig};
use crate::context::LoginContext;

const RETRY: Duration = Duration::from_secs(3600);

fn now_secs() -> u64 {
    (commons::util::now_millis() / 1000).to_u64()
}

/// `None` for PostgreSQL, which has its own tools.
fn folder(config: &LoginConfig) -> Option<Folder> {
    if Backend::of(&config.database_url).ok()? != Backend::Sqlite {
        return None;
    }
    // `BackupPath` is relative to the login root.
    Folder::new(
        &config.database_url,
        &Path::new(LOGIN_ROOT).join(&config.backup_path),
    )
    .ok()
}

pub async fn run(config: &LoginConfig) -> bool {
    let Some(folder) = folder(config) else {
        return true;
    };
    let now = now_secs();
    match folder.add(now).await {
        Ok(path) => {
            info!("Database backed up to {}", path.display());
            folder.prune(config.backup_days.to_u32(), now);
            true
        }
        Err(e) => {
            crate::metrics::backups_failed().incr();
            warn!("Database backup failed: {e}");
            false
        }
    }
}

/// Due times are counted from the backup files, so restarts neither skip nor
/// add one.
pub async fn schedule(ctx: Arc<LoginContext>) {
    let hours = ctx.config.backup_interval_hours;
    let Some(folder) = folder(&ctx.config) else {
        return;
    };
    if hours <= 0 {
        return;
    }
    let every = Duration::from_secs(hours.to_u64() * 3600);
    loop {
        tokio::time::sleep(folder.due_in(every, now_secs())).await;
        if !run(&ctx.config).await {
            tokio::time::sleep(RETRY).await;
        }
    }
}
