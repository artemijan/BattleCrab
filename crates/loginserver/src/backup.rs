//! Port of `commons/database/DatabaseBackup.java` for SQLite: a dated backup
//! at shutdown, and one every `BackupIntervalHours` while the server runs
//! (Java has only the first). It is the login server's job because it runs on
//! the machine with the database file.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use commons::db::Backend;
use commons::db::backup::Folder;
use commons::unsigned::ToUnsigned;
use tracing::{info, warn};

use crate::config::{LOGIN_ROOT, LoginConfig};
use crate::context::LoginContext;

/// The wait after a failed backup, so a full disk is not hammered.
const RETRY: Duration = Duration::from_secs(3600);

fn now_secs() -> u64 {
    (commons::util::now_millis() / 1000).to_u64()
}

/// The configured folder; `None` for PostgreSQL, which has its own tools.
fn folder(config: &LoginConfig) -> Option<Folder> {
    if Backend::of(&config.database_url).ok()? != Backend::Sqlite {
        return None;
    }
    // `BackupPath` is written from the login root, like Java's.
    Folder::new(
        &config.database_url,
        &Path::new(LOGIN_ROOT).join(&config.backup_path),
    )
    .ok()
}

/// `DatabaseBackup.performBackup`: one backup now, then the old ones go.
/// Returns whether it worked; a failure never stops the server.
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

/// Back up whenever the newest backup is `BackupIntervalHours` old. Counted
/// from the files, so restarts neither skip a backup nor add one.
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
