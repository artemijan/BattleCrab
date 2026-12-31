//! `metrics.db` — the dashboard-owned sample store (`docs/MONITORING.md` §3).
//!
//! Its own SQLite file, never the game database: it is derived data (losing it
//! costs the graphs and nothing else), the poller is its only writer, and
//! hourly pruning would otherwise contend with the game servers for one lock.
//!
//! Schema lives here, not in the `migration` crate — that crate is wired to
//! the game database, and this file must stay droppable on its own.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{AssertSqlSafe, Row, SqlitePool};

use super::wire::WireSample;

/// How a column folds into a bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agg {
    /// Per-interval deltas: a bucket's value is their sum, and a rate is that
    /// sum over the bucket's summed `interval_ms`.
    Sum,
    /// Instantaneous readings: a bucket reports its peak, because pressure is
    /// about the worst moment, and an average hides it.
    Max,
}

/// One queryable `metric_sample` column. The name is both the column and the
/// API's metric name, and is the whitelist dynamic SQL is built from — a
/// client string is only ever *looked up* here, never interpolated.
pub struct Column {
    pub name: &'static str,
    pub agg: Agg,
    /// Where the value comes from in a sample: the registry series of this
    /// name, or `None` for the sampler's fixed fields.
    pub registry: bool,
}

const fn col(name: &'static str, agg: Agg, registry: bool) -> Column {
    Column {
        name,
        agg,
        registry,
    }
}

/// Every series `/admin/monitor/series` can return. Registry series not listed
/// here are still stored, in `extra` (JSON), so a new counter is recorded from
/// day one and promoting it to a column later loses no history.
pub const COLUMNS: &[Column] = &[
    col("cpu_micros", Agg::Sum, false),
    col("rss_bytes", Agg::Max, false),
    col("heap_bytes", Agg::Max, false),
    col("packets_in", Agg::Sum, true),
    col("packets_out", Agg::Sum, true),
    col("bytes_in", Agg::Sum, true),
    col("bytes_out", Agg::Sum, true),
    col("connections_accepted", Agg::Sum, true),
    col("connections_open", Agg::Max, true),
    // Login server only — NULL on the game server's rows.
    col("sessions_handshaking", Agg::Max, true),
    col("sessions_logged_in", Agg::Max, true),
    // Game server only — NULL on the login server's rows.
    col("sessions_authenticating", Agg::Max, true),
    col("sessions_lobby", Agg::Max, true),
    col("sessions_entering", Agg::Max, true),
    col("players_online", Agg::Max, true),
    col("offline_traders", Agg::Max, true),
    col("packets_handled", Agg::Sum, true),
    col("packets_dropped", Agg::Sum, true),
    col("tick_busy_micros_total", Agg::Sum, true),
    col("ticks", Agg::Sum, true),
    col("tick_overruns", Agg::Sum, true),
    col("panics_contained", Agg::Sum, true),
    col("db_writes_failed", Agg::Sum, true),
    col("player_save_retries", Agg::Sum, true),
    col("db_queue_depth", Agg::Max, true),
];

#[must_use]
pub fn column(name: &str) -> Option<&'static Column> {
    COLUMNS.iter().find(|c| c.name == name)
}

const SCHEMA_VERSION: i64 = 2;

fn schema_v1() -> String {
    let mut metric_cols = String::new();
    for c in COLUMNS {
        let _ = writeln!(metric_cols, "  {} INTEGER,", c.name);
    }
    format!(
        "CREATE TABLE IF NOT EXISTS metric_sample (
  service     TEXT    NOT NULL,
  ts          INTEGER NOT NULL,
  started     INTEGER NOT NULL,
  interval_ms INTEGER NOT NULL,
{metric_cols}  extra       TEXT,
  PRIMARY KEY (service, ts)
) WITHOUT ROWID;"
    )
}

/// v2 retired the dashboard's own host sampling: machine-level load, memory
/// and disk belong to an external host monitor, which sees every machine
/// rather than just the dashboard's.
const SCHEMA_V2: &str = "DROP TABLE IF EXISTS host_sample;";

/// One bucketed query result, columnar: `ts[i]` pairs with `series[name][i]`.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Buckets {
    pub ts: Vec<i64>,
    /// How many raw samples fell in each bucket — fewer than expected means a
    /// gap (server or dashboard down), which a chart should show, not smooth.
    pub samples: Vec<i64>,
    /// Summed real elapsed time per bucket; divide a `Sum` series by it for a
    /// rate.
    pub interval_ms: Vec<i64>,
    pub series: BTreeMap<String, Vec<Option<f64>>>,
}

pub struct MetricsDb {
    pool: SqlitePool,
}

impl MetricsDb {
    /// Opens (creating if needed) the file at `path` and brings its schema up
    /// to date. WAL plus `synchronous = NORMAL`: a crash can lose the last
    /// few samples, which for derived data is the right trade.
    ///
    /// # Errors
    ///
    /// When the file cannot be opened or its schema cannot be updated.
    pub async fn open(path: &Path) -> Result<Self, sqlx::Error> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    /// A private in-memory store — for tests. One connection, because each
    /// connection to `:memory:` is its own empty database.
    ///
    /// # Errors
    ///
    /// When the schema cannot be created.
    pub async fn in_memory() -> Result<Self, sqlx::Error> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::from_str("sqlite::memory:")?)
            .await?;
        Self::from_pool(pool).await
    }

    async fn from_pool(pool: SqlitePool) -> Result<Self, sqlx::Error> {
        let db = Self { pool };
        db.migrate().await?;
        Ok(db)
    }

    /// `PRAGMA user_version` is the whole migration ledger: this file has one
    /// writer and no history worth more than that.
    async fn migrate(&self) -> Result<(), sqlx::Error> {
        let (version,): (i64,) = sqlx::query_as("PRAGMA user_version")
            .fetch_one(&self.pool)
            .await?;
        if version < 1 {
            sqlx::raw_sql(AssertSqlSafe(schema_v1()))
                .execute(&self.pool)
                .await?;
        }
        if version < 2 {
            sqlx::raw_sql(SCHEMA_V2).execute(&self.pool).await?;
        }
        if version < SCHEMA_VERSION {
            sqlx::raw_sql(AssertSqlSafe(format!(
                "PRAGMA user_version = {SCHEMA_VERSION}"
            )))
            .execute(&self.pool)
            .await?;
        }
        self.add_missing_columns().await
    }

    /// Promoting a series to a [`COLUMNS`] entry adds a column to a store
    /// created before it. Additive and idempotent, so it runs on every open
    /// rather than as a numbered step; older rows read NULL there (their
    /// value, if any, is still in `extra`).
    async fn add_missing_columns(&self) -> Result<(), sqlx::Error> {
        let existing: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('metric_sample')")
                .fetch_all(&self.pool)
                .await?;
        for c in COLUMNS {
            if !existing.iter().any(|e| e == c.name) {
                sqlx::raw_sql(AssertSqlSafe(format!(
                    "ALTER TABLE metric_sample ADD COLUMN {} INTEGER",
                    c.name
                )))
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    /// The newest stored sample for `service` — where a poller resumes, so a
    /// dashboard restart backfills from the server's ring instead of leaving
    /// a gap.
    ///
    /// # Errors
    ///
    /// When the database query fails.
    pub async fn last_ts(&self, service: &str) -> Result<Option<i64>, sqlx::Error> {
        let (ts,): (Option<i64>,) =
            sqlx::query_as("SELECT MAX(ts) FROM metric_sample WHERE service = ?")
                .bind(service)
                .fetch_one(&self.pool)
                .await?;
        Ok(ts)
    }

    /// Stores one poll's samples in one transaction. `OR IGNORE`: a sample
    /// already stored (an overlapping re-poll) is not an error.
    ///
    /// # Errors
    ///
    /// When the database query fails.
    pub async fn insert_samples(&self, samples: &[WireSample]) -> Result<u64, sqlx::Error> {
        if samples.is_empty() {
            return Ok(0);
        }
        let names: Vec<&str> = COLUMNS.iter().map(|c| c.name).collect();
        let placeholders = vec!["?"; 4 + names.len() + 1].join(", ");
        let sql = format!(
            "INSERT OR IGNORE INTO metric_sample (service, ts, started, interval_ms, {}, extra) \
             VALUES ({placeholders})",
            names.join(", ")
        );
        let mut tx = self.pool.begin().await?;
        let mut stored = 0;
        for s in samples {
            let mut q = sqlx::query(AssertSqlSafe(sql.clone()))
                .bind(&s.service)
                .bind(s.ts)
                .bind(s.started)
                .bind(s.interval_ms);
            for c in COLUMNS {
                let v = match c.name {
                    "cpu_micros" => Some(s.cpu_micros),
                    "rss_bytes" => s.rss_bytes,
                    "heap_bytes" => s.heap_bytes,
                    name => s.metrics.get(name).copied(),
                };
                q = q.bind(v);
            }
            let extra: BTreeMap<&String, &i64> = s
                .metrics
                .iter()
                .filter(|(k, _)| !COLUMNS.iter().any(|c| c.registry && c.name == k.as_str()))
                .collect();
            q = q.bind((!extra.is_empty()).then(|| serde_json::json!(extra).to_string()));
            stored += q.execute(&mut *tx).await?.rows_affected();
        }
        tx.commit().await?;
        Ok(stored)
    }

    /// Deletes everything stamped before `before_ms`. No `VACUUM`: the row
    /// count is steady, so freed pages are reused and the file plateaus.
    ///
    /// # Errors
    ///
    /// When the database query fails.
    pub async fn prune(&self, before_ms: i64) -> Result<u64, sqlx::Error> {
        Ok(sqlx::query("DELETE FROM metric_sample WHERE ts < ?")
            .bind(before_ms)
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    /// `service`'s samples in `[from, to)`, folded into `bucket_ms` buckets
    /// aligned to the epoch. `metrics` must already be validated against
    /// [`COLUMNS`] — this builds SQL from their names.
    ///
    /// # Errors
    ///
    /// When the database query fails.
    ///
    /// # Panics
    ///
    /// Never: every metric it reads has its list by then.
    pub async fn series(
        &self,
        service: &str,
        from: i64,
        to: i64,
        bucket_ms: i64,
        metrics: &[&'static Column],
    ) -> Result<Buckets, sqlx::Error> {
        let mut aggs = String::new();
        for c in metrics {
            let f = match c.agg {
                Agg::Sum => "SUM",
                Agg::Max => "MAX",
            };
            let _ = write!(aggs, ", {f}({})", c.name);
        }
        let sql = format!(
            "SELECT (ts / ?1) * ?1 AS bucket, COUNT(*), SUM(interval_ms){aggs} \
             FROM metric_sample WHERE service = ?2 AND ts >= ?3 AND ts < ?4 \
             GROUP BY bucket ORDER BY bucket"
        );
        let rows = sqlx::query(AssertSqlSafe(sql))
            .bind(bucket_ms)
            .bind(service)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?;
        let mut out = Buckets::default();
        for c in metrics {
            out.series
                .insert(c.name.to_string(), Vec::with_capacity(rows.len()));
        }
        for row in &rows {
            out.ts.push(row.try_get(0)?);
            out.samples.push(row.try_get(1)?);
            out.interval_ms
                .push(row.try_get::<Option<i64>, _>(2)?.unwrap_or(0));
            for (i, c) in metrics.iter().enumerate() {
                let v: Option<i64> = row.try_get(3 + i)?;
                out.series
                    .get_mut(c.name)
                    .expect("inserted above")
                    .push(v.map(commons::number::ToNumber::to_f64));
            }
        }
        Ok(out)
    }

    /// The `extra` JSON of one stored row — for tests and for checking what a
    /// promoted column would have held.
    ///
    /// # Errors
    ///
    /// When the database query fails.
    pub async fn extra(&self, service: &str, ts: i64) -> Result<Option<String>, sqlx::Error> {
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT extra FROM metric_sample WHERE service = ? AND ts = ?")
                .bind(service)
                .bind(ts)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.and_then(|(e,)| e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample(service: &str, ts: i64, metrics: &[(&str, i64)]) -> WireSample {
        WireSample {
            service: service.to_string(),
            ts,
            started: 1,
            interval_ms: 5000,
            cpu_micros: 1000,
            rss_bytes: Some(100),
            heap_bytes: None,
            metrics: metrics.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    async fn db_with(samples: &[WireSample]) -> MetricsDb {
        let db = MetricsDb::in_memory().await.unwrap();
        db.insert_samples(samples).await.unwrap();
        db
    }

    async fn user_version(db: &MetricsDb) -> i64 {
        sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    }

    /// A store turned into an older one by `sql`, then migrated.
    async fn migrated_after(sql: &'static str) -> MetricsDb {
        let db = MetricsDb::in_memory().await.unwrap();
        sqlx::raw_sql(sql).execute(&db.pool).await.unwrap();
        db.migrate().await.unwrap();
        db
    }

    #[tokio::test]
    async fn migrate_is_idempotent() {
        let db = MetricsDb::in_memory().await.unwrap();
        db.migrate().await.unwrap();
        assert_eq!(user_version(&db).await, SCHEMA_VERSION);
    }

    #[tokio::test]
    async fn a_v1_store_loses_its_host_table() {
        let db = migrated_after(
            "CREATE TABLE host_sample (ts INTEGER PRIMARY KEY, load1 REAL) WITHOUT ROWID;
             INSERT INTO host_sample VALUES (5000, 1.5);
             PRAGMA user_version = 1;",
        )
        .await;
        let tables: Vec<String> =
            sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table'")
                .fetch_all(&db.pool)
                .await
                .unwrap();
        assert_eq!(tables, vec!["metric_sample".to_string()]);
        assert_eq!(user_version(&db).await, SCHEMA_VERSION);
    }

    #[tokio::test]
    async fn opening_an_older_store_adds_promoted_columns() {
        let db = migrated_after("ALTER TABLE metric_sample DROP COLUMN sessions_lobby").await;
        db.insert_samples(&[sample("game_server", 5000, &[("sessions_lobby", 3)])])
            .await
            .unwrap();
        let b = db
            .series(
                "game_server",
                0,
                10_000,
                10_000,
                &[column("sessions_lobby").unwrap()],
            )
            .await
            .unwrap();
        assert_eq!(b.series["sessions_lobby"], vec![Some(3.0)]);
    }

    #[tokio::test]
    async fn known_series_get_columns_and_the_rest_lands_in_extra() {
        let db = MetricsDb::in_memory().await.unwrap();
        let s = sample(
            "game_server",
            5000,
            &[("packets_in", 7), ("audit_blocked", 2)],
        );
        assert_eq!(
            db.insert_samples(&[s.clone(), s]).await.unwrap(),
            1,
            "duplicate ignored"
        );
        assert_eq!(db.last_ts("game_server").await.unwrap(), Some(5000));
        assert_eq!(db.last_ts("login_server").await.unwrap(), None);
        assert_eq!(
            db.extra("game_server", 5000).await.unwrap().as_deref(),
            Some(r#"{"audit_blocked":2}"#)
        );
    }

    #[tokio::test]
    async fn buckets_sum_deltas_take_peak_gauges_and_keep_services_apart() {
        let db = db_with(&[
            sample(
                "game_server",
                0,
                &[("packets_in", 10), ("connections_open", 3)],
            ),
            sample(
                "game_server",
                5000,
                &[("packets_in", 20), ("connections_open", 5)],
            ),
            sample(
                "game_server",
                10000,
                &[("packets_in", 30), ("connections_open", 4)],
            ),
            sample("login_server", 5000, &[("packets_in", 999)]),
        ])
        .await;
        let cols = [
            column("packets_in").unwrap(),
            column("connections_open").unwrap(),
        ];
        let b = db
            .series("game_server", 0, 15000, 10000, &cols)
            .await
            .unwrap();
        assert_eq!(b.ts, vec![0, 10000]);
        assert_eq!(b.samples, vec![2, 1]);
        assert_eq!(b.interval_ms, vec![10000, 5000]);
        assert_eq!(b.series["packets_in"], vec![Some(30.0), Some(30.0)]);
        assert_eq!(b.series["connections_open"], vec![Some(5.0), Some(4.0)]);
    }

    #[tokio::test]
    async fn range_is_half_open_and_absent_series_are_null() {
        let db = db_with(&[
            sample("login_server", 5000, &[]),
            sample("login_server", 10000, &[]),
        ])
        .await;
        let cols = [column("players_online").unwrap()];
        let b = db
            .series("login_server", 5000, 10000, 5000, &cols)
            .await
            .unwrap();
        assert_eq!(b.ts, vec![5000], "`to` is exclusive, `from` inclusive");
        assert_eq!(b.series["players_online"], vec![None]);
    }

    #[tokio::test]
    async fn prune_drops_only_what_is_older_than_the_cutoff() {
        let db = db_with(&[
            sample("game_server", 1000, &[]),
            sample("game_server", 9000, &[]),
        ])
        .await;
        assert_eq!(db.prune(5000).await.unwrap(), 1);
        assert_eq!(db.last_ts("game_server").await.unwrap(), Some(9000));
    }
}
