pub mod backup;

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use tracing::info;

/// Environment only: every `.ini` is committed.
pub const PASSWORD_ENV: &str = "L2_DATABASE_PASSWORD";

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("unsupported database URL `{0}` — use jdbc:sqlite:… or jdbc:postgresql://…")]
    UnsupportedUrl(String),
    #[error(transparent)]
    Open(#[from] OpenError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
}

#[derive(Debug, thiserror::Error)]
#[error("cannot open database `{resolved}` (from URL `{url}`): {reason}")]
pub struct OpenError {
    pub url: String,
    pub resolved: String,
    pub reason: String,
}

#[must_use]
pub fn executable_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Sqlite,
    Postgres,
}

impl Backend {
    /// # Errors
    ///
    /// When the URL names another driver.
    pub fn of(url: &str) -> Result<Self, DbError> {
        if url.starts_with("jdbc:postgresql:")
            || url.starts_with("postgres:")
            || url.starts_with("postgresql:")
        {
            Ok(Self::Postgres)
        } else if url.starts_with("jdbc:") && !url.starts_with("jdbc:sqlite:") {
            Err(DbError::UnsupportedUrl(url.to_string()))
        } else {
            Ok(Self::Sqlite)
        }
    }
}

/// # Errors
///
/// When the URL is not one we support or the database cannot be opened.
pub async fn connect(
    jdbc_url: &str,
    max_connections: u32,
) -> Result<sea_orm::DatabaseConnection, DbError> {
    match Backend::of(jdbc_url)? {
        Backend::Sqlite => {
            let pool = init(jdbc_url, max_connections).await?;
            Ok(sea_orm::SqlxSqliteConnector::from_sqlx_sqlite_pool(pool))
        }
        Backend::Postgres => {
            let pool = init_postgres(jdbc_url, max_connections).await?;
            Ok(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
                pool,
            ))
        }
    }
}

/// # Errors
///
/// When the database query fails.
pub async fn missing_tables<'a, C: sea_orm::ConnectionTrait>(
    db: &C,
    tables: &[&'a str],
) -> Result<Vec<&'a str>, sea_orm::DbErr> {
    let backend = db.get_database_backend();
    let sql = match backend {
        sea_orm::DatabaseBackend::Postgres => {
            "SELECT 1 FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = $1"
        }
        _ => "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?",
    };
    let mut missing = Vec::new();
    for table in tables {
        let found = db
            .query_one_raw(sea_orm::Statement::from_sql_and_values(
                backend,
                sql,
                [(*table).into()],
            ))
            .await?;
        if found.is_none() {
            missing.push(*table);
        }
    }
    Ok(missing)
}

fn postgres_options(jdbc_url: &str) -> Result<PgConnectOptions, DbError> {
    let url = jdbc_url.strip_prefix("jdbc:").unwrap_or(jdbc_url);
    let url = match url.strip_prefix("postgresql:") {
        Some(rest) => format!("postgres:{rest}"),
        None => url.to_string(),
    };
    let options = PgConnectOptions::from_str(&url).map_err(|e| OpenError {
        url: redact(jdbc_url),
        resolved: redact(jdbc_url),
        reason: e.to_string(),
    })?;
    // No prepared-statement cache: sqlx keys it by SQL text alone, so
    // PostgreSQL rejects a rerun that binds another integer width.
    let options = options.statement_cache_capacity(0);
    let has_password = url.contains("password=") || url_userinfo_has_password(&url);
    Ok(match std::env::var(PASSWORD_ENV) {
        Ok(password) if !has_password && !password.is_empty() => options.password(&password),
        _ => options,
    })
}

fn url_userinfo_has_password(url: &str) -> bool {
    url.split_once("://")
        .and_then(|(_, rest)| rest.split_once('@'))
        .is_some_and(|(userinfo, _)| userinfo.contains(':'))
}

#[must_use]
pub fn redact(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    let (head, query) = match url.split_once('?') {
        Some((h, q)) => (h, Some(q)),
        None => (url, None),
    };
    match head.split_once("://").and_then(|(scheme, rest)| {
        rest.split_once('@')
            .map(|(userinfo, host)| (scheme, userinfo, host))
    }) {
        Some((scheme, userinfo, host)) if userinfo.contains(':') => {
            let user = userinfo.split(':').next().unwrap_or("");
            let _ = write!(out, "{scheme}://{user}:***@{host}");
        }
        _ => out.push_str(head),
    }
    if let Some(query) = query {
        let params: Vec<String> = query
            .split('&')
            .map(|kv| match kv.split_once('=') {
                Some(("password", _)) => "password=***".to_string(),
                _ => kv.to_string(),
            })
            .collect();
        out.push('?');
        out.push_str(&params.join("&"));
    }
    out
}

/// # Errors
///
/// When the URL is not valid or the server cannot be reached.
pub async fn init_postgres(jdbc_url: &str, max_connections: u32) -> Result<sqlx::PgPool, DbError> {
    let options = postgres_options(jdbc_url)?;
    let shown = format!(
        "postgres://{}@{}:{}/{}",
        options.get_username(),
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or("")
    );
    let pool = PgPoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await
        .map_err(|e| OpenError {
            url: redact(jdbc_url),
            resolved: shown.clone(),
            reason: e.to_string(),
        })?;
    info!("Database: Initialized ({shown})");
    Ok(pool)
}

/// # Errors
///
/// When the URL is not valid, the parent folder is missing or the file cannot be
/// opened.
pub async fn init(jdbc_url: &str, max_connections: u32) -> Result<SqlitePool, DbError> {
    let (resolved, params) = resolve_sqlite_url(jdbc_url)?;

    // SQLite's error for a missing parent directory is vague, so fail clearly
    // here.
    if let Some(parent) = resolved.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        return Err(DbError::Open(OpenError {
            url: jdbc_url.to_string(),
            resolved: resolved.display().to_string(),
            reason: format!("parent directory {} does not exist", parent.display()),
        }));
    }

    // `filename`, not a `sqlite://` URL: the path may hold spaces, `?` or `#`.
    let mut options = SqliteConnectOptions::new()
        .filename(&resolved)
        .create_if_missing(true);

    for (key, value) in &params {
        match key.as_str() {
            "journal_mode" => {
                let mode = SqliteJournalMode::from_str(value).unwrap_or(SqliteJournalMode::Wal);
                options = options.journal_mode(mode);
            }
            "busy_timeout" => {
                if let Ok(ms) = value.parse::<u64>() {
                    options = options.busy_timeout(Duration::from_millis(ms));
                }
            }
            _ => {}
        }
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await
        .map_err(|e| OpenError {
            url: jdbc_url.to_string(),
            resolved: resolved.display().to_string(),
            reason: e.to_string(),
        })?;

    let shown = std::fs::canonicalize(&resolved).unwrap_or_else(|_| resolved.clone());
    info!("Database: Initialized ({})", shown.display());
    Ok(pool)
}

/// Whether the same write can succeed later (locked, disk full, unreachable).
/// Anything unknown is not, so a bad statement is not retried forever.
#[must_use]
pub fn is_transient(error: &sea_orm::DbErr) -> bool {
    use sea_orm::{DbErr, RuntimeErr};
    match error {
        DbErr::ConnectionAcquire(_) => true,
        DbErr::Conn(RuntimeErr::SqlxError(e))
        | DbErr::Exec(RuntimeErr::SqlxError(e))
        | DbErr::Query(RuntimeErr::SqlxError(e)) => is_transient_sqlx(e),
        _ => false,
    }
}

fn is_transient_sqlx(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => true,
        sqlx::Error::Database(e) => {
            let Some(code) = e.code() else {
                return false;
            };
            if e.try_downcast_ref::<sqlx::sqlite::SqliteError>().is_some() {
                let primary = code.parse::<i32>().map_or(0, |c| c & 0xff);
                matches!(primary, 5 | 6 | 8 | 10 | 13 | 14)
            } else {
                ["08", "40", "53", "57", "58"]
                    .iter()
                    .any(|class| code.starts_with(class))
            }
        }
        _ => false,
    }
}

/// A relative path is resolved against the executable's directory, not the
/// working directory.
fn resolve_sqlite_url(url: &str) -> Result<(std::path::PathBuf, Vec<(String, String)>), DbError> {
    let (path, params) = parse_jdbc_sqlite_url(url)?;
    Ok((executable_dir().join(path), params))
}

fn parse_jdbc_sqlite_url(url: &str) -> Result<(String, Vec<(String, String)>), DbError> {
    if Backend::of(url)? != Backend::Sqlite {
        return Err(DbError::UnsupportedUrl(url.to_string()));
    }
    let rest = url.strip_prefix("jdbc:sqlite:").unwrap_or(url);
    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };
    let params = query.map_or_default(|q| {
        q.split('&')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    });
    Ok((path.to_string(), params))
}

#[doc(hidden)]
pub mod testing {
    use sea_orm::ConnectionTrait;

    pub const ENV: &str = "L2R_TEST_DATABASE_URL";

    pub struct TestDb {
        pub url: String,
        place: Place,
    }

    enum Place {
        Dir(std::path::PathBuf),
        Postgres { admin_url: String, name: String },
    }

    impl TestDb {
        pub async fn new(tag: &str) -> Self {
            let unique = format!(
                "{tag}_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            );
            match std::env::var(ENV) {
                Ok(admin_url) if !admin_url.is_empty() => {
                    let name = format!("l2r_test_{unique}").to_lowercase();
                    let admin = sea_orm::Database::connect(admin_url.as_str())
                        .await
                        .unwrap_or_else(|e| panic!("{ENV}: {e}"));
                    admin
                        .execute_unprepared(&format!("CREATE DATABASE {name}"))
                        .await
                        .unwrap();
                    admin.close().await.ok();
                    let url = with_database(&admin_url, &name);
                    Self {
                        url,
                        place: Place::Postgres { admin_url, name },
                    }
                }
                _ => {
                    let dir = std::env::temp_dir().join(format!("l2r_{unique}"));
                    std::fs::create_dir_all(&dir).unwrap();
                    Self {
                        url: format!("jdbc:sqlite:{}", dir.join("test.db").display()),
                        place: Place::Dir(dir),
                    }
                }
            }
        }

        #[must_use]
        pub fn is_postgres(&self) -> bool {
            matches!(self.place, Place::Postgres { .. })
        }

        pub fn remove(self) {
            drop(self);
        }
    }

    impl Drop for TestDb {
        fn drop(&mut self) {
            match &self.place {
                Place::Dir(dir) => {
                    let _ = std::fs::remove_dir_all(dir);
                }
                // `Drop` cannot await and may run inside a runtime, so the
                // database is dropped on its own thread and runtime; `FORCE`
                // ends connections left open.
                Place::Postgres { admin_url, name } => {
                    let (admin_url, name) = (admin_url.clone(), name.clone());
                    let _ = std::thread::spawn(move || {
                        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        else {
                            return;
                        };
                        rt.block_on(async {
                            if let Ok(admin) = sea_orm::Database::connect(admin_url.as_str()).await
                            {
                                let _ = admin
                                    .execute_unprepared(&format!(
                                        "DROP DATABASE IF EXISTS {name} WITH (FORCE)"
                                    ))
                                    .await;
                                admin.close().await.ok();
                            }
                        });
                    })
                    .join();
                }
            }
        }
    }

    fn with_database(admin_url: &str, name: &str) -> String {
        let (base, query) = match admin_url.split_once('?') {
            Some((b, q)) => (b, format!("?{q}")),
            None => (admin_url, String::new()),
        };
        let after_scheme = base.find("://").map_or(0, |i| i + 3);
        let server = match base[after_scheme..].find('/') {
            Some(i) => &base[..after_scheme + i],
            None => base,
        };
        format!("{server}/{name}{query}")
    }

    #[cfg(test)]
    #[test]
    fn the_database_name_is_swapped_and_the_rest_kept() {
        assert_eq!(
            with_database("postgres://l2:pw@db:5432/l2?sslmode=disable", "t1"),
            "postgres://l2:pw@db:5432/t1?sslmode=disable"
        );
        assert_eq!(with_database("postgres://db", "t1"), "postgres://db/t1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jdbc_sqlite_url() {
        let (path, params) = parse_jdbc_sqlite_url(
            "jdbc:sqlite:../../salvation.db?journal_mode=WAL&busy_timeout=5000",
        )
        .unwrap();
        assert_eq!(path, "../../salvation.db");
        assert_eq!(params[0], ("journal_mode".into(), "WAL".into()));
        assert_eq!(params[1], ("busy_timeout".into(), "5000".into()));
    }

    #[test]
    fn rejects_other_drivers() {
        assert!(parse_jdbc_sqlite_url("jdbc:mariadb://localhost/db").is_err());
        assert!(Backend::of("jdbc:mariadb://localhost/db").is_err());
    }

    #[test]
    fn the_url_picks_the_backend() {
        assert_eq!(Backend::of("jdbc:sqlite:x.db").unwrap(), Backend::Sqlite);
        assert_eq!(Backend::of("x.db").unwrap(), Backend::Sqlite);
        for pg in [
            "jdbc:postgresql://10.0.0.9:5432/l2?user=l2",
            "postgres://l2@db/l2",
            "postgresql://db/l2",
        ] {
            assert_eq!(Backend::of(pg).unwrap(), Backend::Postgres, "{pg}");
        }
    }

    #[test]
    fn a_jdbc_postgres_url_reads_host_database_and_user() {
        let o = postgres_options("jdbc:postgresql://10.0.0.9:5433/l2db?user=game").unwrap();
        assert_eq!(
            (
                o.get_host(),
                o.get_port(),
                o.get_database(),
                o.get_username()
            ),
            ("10.0.0.9", 5433, Some("l2db"), "game")
        );
    }

    #[test]
    fn passwords_never_reach_a_message() {
        for url in [
            "jdbc:postgresql://db/l2?user=l2&password=hunter2&sslmode=require",
            "postgres://l2:hunter2@db:5432/l2",
            "jdbc:sqlite:x.db?journal_mode=WAL",
        ] {
            assert_eq!(redact(url), url.replace("hunter2", "***"));
        }
    }

    #[tokio::test]
    async fn a_relative_path_opens_next_to_the_executable() {
        let exe_dir = executable_dir();
        let name = format!("commons_db_test_{}.db", std::process::id());
        let expected = exe_dir.join(&name);
        let _ = std::fs::remove_file(&expected);

        // Does not chdir: that is process-global and would race the other
        // tests.
        let cwd = std::env::current_dir().unwrap();
        assert_ne!(cwd, exe_dir, "test needs cwd and exe dir to differ");
        let _ = std::fs::remove_file(cwd.join(&name));

        let pool = init(&format!("jdbc:sqlite:{name}"), 1).await.unwrap();
        drop(pool);

        assert!(
            expected.exists(),
            "expected the database beside the executable at {}",
            expected.display()
        );
        assert!(
            !cwd.join(&name).exists(),
            "must not have been created in the working directory"
        );
        let _ = std::fs::remove_file(&expected);
    }

    #[tokio::test]
    async fn an_absolute_path_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("commons_db_abs_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abs.db");

        let pool = init(&format!("jdbc:sqlite:{}", file.display()), 1)
            .await
            .unwrap();
        drop(pool);

        assert!(
            file.exists(),
            "absolute paths must not be re-rooted at the executable"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
