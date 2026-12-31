//! Backups of the SQLite database, safe while the servers write to it.
//!
//! Copying the file is not a backup: with WAL on, committed writes may still be
//! in the `-wal` file next to it, and a copy taken during a checkpoint can be
//! half old and half new. `VACUUM INTO` writes one consistent snapshot, and in
//! WAL mode it blocks no writer.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{DbError, OpenError};

/// Write a snapshot of the database `url` names to `dest`, replacing it.
///
/// The snapshot is made and checked under a temporary name, so a failure
/// leaves the old `dest` as it was.
///
/// # Errors
///
/// When the database file is missing, or the snapshot cannot be written or fails
/// its check.
pub async fn to_file(url: &str, dest: &Path) -> Result<(), DbError> {
    let (source, _) = super::resolve_sqlite_url(url)?;
    let failed = |reason: String| {
        DbError::Open(OpenError {
            url: url.to_string(),
            resolved: source.display().to_string(),
            reason,
        })
    };
    // Opening would create it, and "back up" an empty database.
    if !source.is_file() {
        return Err(failed("there is no such file".into()));
    }

    let mut partial = dest.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    let _ = std::fs::remove_file(&partial);

    let result = write_checked(url, &partial, &failed).await;
    let result = result.and_then(|()| {
        std::fs::File::open(&partial)
            .and_then(|f| f.sync_all())
            .and_then(|()| std::fs::rename(&partial, dest))
            .map_err(|e| failed(format!("{}: {e}", dest.display())))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

async fn write_checked(
    url: &str,
    partial: &Path,
    failed: &impl Fn(String) -> DbError,
) -> Result<(), DbError> {
    let target = partial
        .to_str()
        .ok_or_else(|| failed("the backup path is not UTF-8".into()))?;
    let pool = super::init(url, 1).await?;
    let written = sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(&pool)
        .await;
    pool.close().await;
    written?;

    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(partial)
        .read_only(true);
    let copy = sqlx::SqlitePool::connect_with(options).await?;
    let check: Result<String, _> = sqlx::query_scalar("PRAGMA quick_check(1)")
        .fetch_one(&copy)
        .await;
    copy.close().await;
    match check? {
        ok if ok == "ok" => Ok(()),
        problem => Err(failed(format!("the backup is damaged: {problem}"))),
    }
}

/// A folder of dated backups of one database: `<database file>.<unix
/// seconds>.bak`.
pub struct Folder {
    dir: PathBuf,
    url: String,
    file_name: String,
}

impl Folder {
    /// The backups in `dir` of the database `url` names.
    ///
    /// # Errors
    ///
    /// When `url` is not a valid SQLite URL.
    pub fn new(url: &str, dir: &Path) -> Result<Self, DbError> {
        let (source, _) = super::resolve_sqlite_url(url)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            url: url.to_string(),
            file_name: source
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned()),
        })
    }

    /// The backups here, oldest first, as (unix seconds, file). Only names
    /// this type writes: nothing else in the folder is ever touched.
    fn list(&self) -> Vec<(u64, PathBuf)> {
        let mut found: Vec<(u64, PathBuf)> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let stamp = name
                    .strip_prefix(&self.file_name)?
                    .strip_prefix('.')?
                    .strip_suffix(".bak")?;
                Some((stamp.parse().ok()?, entry.path()))
            })
            .collect();
        found.sort_unstable();
        found
    }

    /// How long until the newest backup is `every` old; zero without one.
    #[must_use]
    pub fn due_in(&self, every: Duration, now: u64) -> Duration {
        self.list().last().map_or(Duration::ZERO, |(stamp, _)| {
            every.saturating_sub(Duration::from_secs(now.saturating_sub(*stamp)))
        })
    }

    /// Take a backup dated `now`. Returns its path.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made or the backup fails.
    pub async fn add(&self, now: u64) -> Result<PathBuf, DbError> {
        std::fs::create_dir_all(&self.dir).map_err(|e| {
            DbError::Open(OpenError {
                url: self.url.clone(),
                resolved: self.dir.display().to_string(),
                reason: e.to_string(),
            })
        })?;
        let target = self.dir.join(format!("{}.{now}.bak", self.file_name));
        to_file(&self.url, &target).await?;
        Ok(target)
    }

    /// Delete the backups older than `days`, but never the newest one. 0 keeps
    /// all of them.
    pub fn prune(&self, days: u32, now: u64) {
        if days == 0 {
            return;
        }
        let oldest = now.saturating_sub(u64::from(days) * 86_400);
        let mut backups = self.list();
        backups.pop();
        for (_, path) in backups.into_iter().filter(|(stamp, _)| *stamp < oldest) {
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::warn!("Old database backup {} stays: {e}", path.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("l2r_backup_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn url_of(path: &Path) -> String {
        format!("jdbc:sqlite:{}?journal_mode=WAL", path.display())
    }

    /// The reason this module exists: the write is committed and still only in
    /// the WAL, with the database open, and the backup has it.
    #[tokio::test]
    async fn a_backup_has_the_writes_a_file_copy_misses() {
        let dir = scratch("wal");
        let source = dir.join("live.db");
        let live = super::super::init(&url_of(&source), 1).await.unwrap();
        for sql in [
            "PRAGMA wal_autocheckpoint = 0",
            "CREATE TABLE t (v INTEGER)",
            "INSERT INTO t VALUES (7)",
        ] {
            sqlx::query(sql).execute(&live).await.unwrap();
        }
        let plain_copy = dir.join("plain.db");
        std::fs::copy(&source, &plain_copy).unwrap();
        let backup = dir.join("backup.db");
        std::fs::write(&backup, "an older backup").unwrap();
        to_file(&url_of(&source), &backup).await.unwrap();

        let read = async |path: &Path| {
            let pool = super::super::init(&url_of(path), 1).await.unwrap();
            let v: Result<i64, _> = sqlx::query_scalar("SELECT v FROM t").fetch_one(&pool).await;
            pool.close().await;
            v.ok()
        };
        assert_eq!(read(&plain_copy).await, None, "the copy misses the WAL");
        assert_eq!(read(&backup).await, Some(7));
        live.close().await;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_missing_database_fails_and_keeps_the_old_backup() {
        let dir = scratch("missing");
        let source = dir.join("gone.db");
        let backup = dir.join("backup.db");
        std::fs::write(&backup, "the last good one").unwrap();
        assert!(to_file(&url_of(&source), &backup).await.is_err());
        assert!(!source.exists(), "not created by the attempt");
        assert_eq!(std::fs::read(&backup).unwrap(), b"the last good one");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pruning_keeps_the_newest_and_foreign_files() {
        const DAY: u64 = 86_400;
        let dir = scratch("prune");
        let folder = Folder::new("jdbc:sqlite:/srv/x.db", &dir).unwrap();
        let hour = Duration::from_secs(3600);
        assert_eq!(folder.due_in(hour, 0), Duration::ZERO, "none yet");
        for name in [
            "x.db.100.bak",
            "x.db.200.bak",
            "y.db.100.bak",
            "x.db.old.bak",
        ] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(folder.due_in(hour, 800), Duration::from_mins(50));
        folder.prune(0, 100 * DAY);
        assert!(dir.join("x.db.100.bak").exists(), "0 days keeps all");
        folder.prune(30, 100 * DAY);
        assert!(!dir.join("x.db.100.bak").exists());
        for kept in ["x.db.200.bak", "y.db.100.bak", "x.db.old.bak"] {
            assert!(dir.join(kept).exists(), "{kept}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
