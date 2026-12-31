pub mod store;
pub mod wire;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use commons::logsearch::{SearchRequest, StreamInfo};
use commons::monitor::clients::ClientRecord;
use commons::number::ToNumber;
use commons::util::lock;

use crate::alerts::{Rules, Webhook};
use crate::config::DashboardConfig;
use store::MetricsDb;
use wire::WireSample;

/// Query buckets are whole multiples of it, so a bucket never splits a sample.
pub const SAMPLE_STEP_MS: i64 = 5000;

const POLL_TIMEOUT: Duration = Duration::from_secs(3);

const MAX_POLL_BYTES: u64 = 8 * 1024 * 1024;

const MAX_LOG_BYTES: u64 = 64 * 1024 * 1024;

const LOG_TIMEOUT_SLACK: Duration = Duration::from_secs(5);

/// Polls run this long after each period boundary, on which the servers sample.
const POLL_OFFSET_MS: u64 = 1500;

const PRUNE_EVERY: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub service: String,
    pub address: String,
}

/// # Errors
///
/// When an entry is not `service=host:port` or names a service twice.
pub fn parse_targets(raw: &str) -> Result<Vec<Target>, String> {
    let mut out: Vec<Target> = Vec::new();
    for entry in raw.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (service, address) = entry
            .split_once('=')
            .map(|(s, a)| (s.trim(), a.trim()))
            .filter(|(s, a)| !s.is_empty() && a.contains(':'))
            .ok_or_else(|| format!("MonitorTargets entry {entry:?} is not service=host:port"))?;
        if out.iter().any(|t| t.service == service) {
            return Err(format!("MonitorTargets names {service:?} twice"));
        }
        out.push(Target {
            service: service.to_string(),
            address: address.to_string(),
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetStatus {
    pub service: String,
    pub address: String,
    pub up: bool,
    pub last_poll_ms: Option<i64>,
    pub last_sample_ts: Option<i64>,
    pub started_ms: Option<i64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetAnswer {
    pub service: String,
    pub up: bool,
    pub error: Option<String>,
}

#[derive(Debug, Default)]
pub struct KickSummary {
    pub kicked: Vec<ClientRecord>,
    pub errors: Vec<String>,
}

pub struct Monitor {
    pub db: MetricsDb,
    targets: Vec<Target>,
    status: Mutex<BTreeMap<String, TargetStatus>>,
    alerts: Option<(Webhook, Mutex<Rules>)>,
    pub poll_seconds: u64,
    pub retention_days: u64,
}

impl Monitor {
    #[must_use]
    pub fn new(
        db: MetricsDb,
        targets: Vec<Target>,
        poll_seconds: u64,
        retention_days: u64,
    ) -> Self {
        let status = targets
            .iter()
            .map(|t| {
                (
                    t.service.clone(),
                    TargetStatus {
                        service: t.service.clone(),
                        address: t.address.clone(),
                        ..TargetStatus::default()
                    },
                )
            })
            .collect();
        Self {
            db,
            targets,
            status: Mutex::new(status),
            alerts: None,
            poll_seconds: poll_seconds.max(1),
            retention_days,
        }
    }

    #[must_use]
    pub fn with_alerts(mut self, webhook: Option<Webhook>) -> Self {
        self.alerts = webhook.map(|w| (w, Mutex::new(Rules::default())));
        self
    }

    fn alert(&self, ask: impl FnOnce(&mut Rules) -> Vec<String>) {
        if let Some((webhook, rules)) = &self.alerts {
            let messages = ask(&mut lock(rules));
            for text in messages {
                webhook.send(text);
            }
        }
    }

    pub fn is_target(&self, service: &str) -> bool {
        self.targets.iter().any(|t| t.service == service)
    }

    pub fn statuses(&self) -> Vec<TargetStatus> {
        let status = lock(&self.status);
        self.targets
            .iter()
            .filter_map(|t| status.get(&t.service).cloned())
            .collect()
    }

    pub async fn poll(&self, target: &Target) {
        let outcome = self.poll_inner(target).await;
        let now = commons::util::now_millis();
        let service = target.service.as_str();
        self.alert(|rules| match &outcome {
            Ok(samples) => rules.poll_ok(service, now, samples),
            Err(e) => rules.poll_failed(service, now, e).into_iter().collect(),
        });
        let mut status = lock(&self.status);
        let st = status.entry(target.service.clone()).or_default();
        let was_failing = st.last_error.is_some();
        st.last_poll_ms = Some(now);
        match outcome {
            Ok(samples) => {
                st.up = true;
                st.last_error = None;
                if let Some(newest) = samples.iter().max_by_key(|s| s.ts) {
                    st.last_sample_ts = Some(newest.ts);
                    st.started_ms = Some(newest.started);
                }
            }
            Err(e) => {
                if !was_failing {
                    tracing::warn!(
                        "monitor: {} ({}) unavailable: {e}",
                        target.service,
                        target.address
                    );
                }
                st.up = false;
                st.last_error = Some(e);
            }
        }
    }

    async fn poll_inner(&self, target: &Target) -> Result<Vec<WireSample>, String> {
        let since = self
            .db
            .last_ts(&target.service)
            .await
            .map_err(|e| format!("metrics db: {e}"))?
            .unwrap_or(0);
        let line = format!("since {since}");
        let body = request(target, &line, MAX_POLL_BYTES, POLL_TIMEOUT).await?;
        let samples: Vec<WireSample> =
            rows_of(target, &body, "line", |s: &WireSample| s.service.as_str())?;
        self.db
            .insert_samples(&samples)
            .await
            .map_err(|e| format!("metrics db: {e}"))?;
        Ok(samples)
    }

    async fn ask_all<T, F, Fut>(&self, ask: F) -> (Vec<T>, Vec<TargetAnswer>)
    where
        T: Send + 'static,
        F: Fn(Target) -> Fut,
        Fut: Future<Output = Result<Vec<T>, String>> + Send + 'static,
    {
        let mut asks = tokio::task::JoinSet::new();
        for (i, target) in self.targets.iter().cloned().enumerate() {
            let answer = ask(target);
            asks.spawn(async move { (i, answer.await) });
        }
        let mut answers = Vec::with_capacity(self.targets.len());
        while let Some(joined) = asks.join_next().await {
            if let Ok(answer) = joined {
                answers.push(answer);
            }
        }
        answers.sort_by_key(|(i, _)| *i);
        let mut rows = Vec::new();
        let mut sources = Vec::with_capacity(answers.len());
        for (i, answer) in answers {
            let service = self.targets[i].service.clone();
            match answer {
                Ok(r) => {
                    rows.extend(r);
                    sources.push(TargetAnswer {
                        service,
                        up: true,
                        error: None,
                    });
                }
                Err(e) => sources.push(TargetAnswer {
                    service,
                    up: false,
                    error: Some(e),
                }),
            }
        }
        (rows, sources)
    }

    pub async fn clients(&self) -> (Vec<ClientRecord>, Vec<TargetAnswer>) {
        self.ask_all(|target| async move { client_list(&target).await })
            .await
    }

    pub async fn log_streams(&self) -> (Vec<StreamInfo>, Vec<TargetAnswer>) {
        self.ask_all(|target| async move { log_streams(&target).await })
            .await
    }

    pub async fn log_search(
        &self,
        service: &str,
        search: &SearchRequest,
    ) -> Option<Result<serde_json::Map<String, serde_json::Value>, String>> {
        let target = self.targets.iter().find(|t| t.service == service)?;
        Some(log_search(target, search).await)
    }

    /// `Ok(false)` when the connection is not open; `None` when `service` is
    /// not a target.
    pub async fn kick(
        &self,
        service: &str,
        id: u64,
        connected_ms: u64,
    ) -> Option<Result<bool, String>> {
        let target = self.targets.iter().find(|t| t.service == service)?;
        Some(kick(target, id, connected_ms).await)
    }

    pub async fn kick_covered(&self, ban: &str) -> KickSummary {
        let (clients, sources) = self.clients().await;
        let mut summary = KickSummary {
            errors: sources
                .into_iter()
                .filter_map(|s| s.error.map(|e| format!("{}: {e}", s.service)))
                .collect(),
            ..KickSummary::default()
        };
        for c in clients.iter().filter(|c| {
            entities::repo::ip_bans::covering(&c.ip)
                .iter()
                .any(|b| b == ban)
        }) {
            match self.kick(&c.service, c.id, c.connected_ms).await {
                Some(Ok(true)) => summary.kicked.push(c.clone()),
                Some(Ok(false)) | None => {}
                Some(Err(e)) => summary.errors.push(format!("{}: {e}", c.service)),
            }
        }
        summary
    }

    pub async fn prune(&self) {
        let cutoff = commons::util::now_millis() - self.retention_days.to_i64() * 86_400_000;
        match self.db.prune(cutoff).await {
            Ok(n) if n > 0 => tracing::info!("monitor: pruned {n} sample(s) past retention"),
            Ok(_) => {}
            Err(e) => tracing::warn!("monitor: prune failed: {e}"),
        }
    }

    pub async fn run(self: Arc<Self>) {
        let period_ms = self.poll_seconds * 1000;
        let mut last_prune: Option<Instant> = None;
        loop {
            let now = commons::util::now_millis().to_u64();
            let wait = (period_ms - now % period_ms + POLL_OFFSET_MS) % period_ms;
            tokio::time::sleep(Duration::from_millis(wait.max(1))).await;

            for target in &self.targets {
                self.poll(target).await;
            }
            if last_prune.is_none_or(|t| t.elapsed() >= PRUNE_EVERY) {
                self.prune().await;
                last_prune = Some(Instant::now());
            }
        }
    }
}

async fn request(
    target: &Target,
    line: &str,
    max_bytes: u64,
    timeout: Duration,
) -> Result<String, String> {
    tokio::time::timeout(timeout, async {
        let mut stream = tokio::net::TcpStream::connect(&target.address).await?;
        stream.write_all(format!("{line}\n").as_bytes()).await?;
        let mut buf = Vec::new();
        stream.take(max_bytes).read_to_end(&mut buf).await?;
        String::from_utf8(buf).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    })
    .await
    .map_err(|_| "timed out".to_string())?
    .map_err(|e| e.to_string())
}

fn rows_of<T: serde::de::DeserializeOwned>(
    target: &Target,
    body: &str,
    what: &str,
    service_of: impl Fn(&T) -> &str,
) -> Result<Vec<T>, String> {
    let parsed = wire::parse_body::<T>(body);
    if let Some(e) = parsed.error {
        return Err(format!("channel refused the request: {e}"));
    }
    if parsed.malformed > 0 {
        tracing::warn!(
            "monitor: {} sent {} unparseable {what}(s)",
            target.service,
            parsed.malformed
        );
    }
    check_service(target, parsed.rows.iter().map(service_of))?;
    Ok(parsed.rows)
}

/// An answer from another service (usually two ports swapped in
/// `MonitorTargets`) is refused, so it is not stored under the wrong name.
fn check_service<'a>(
    target: &Target,
    mut services: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    match services.find(|s| *s != target.service) {
        Some(other) => Err(format!(
            "answered as service {other:?}, expected {:?} — check MonitorTargets",
            target.service
        )),
        None => Ok(()),
    }
}

async fn client_list(target: &Target) -> Result<Vec<ClientRecord>, String> {
    let body = request(target, "clients", MAX_POLL_BYTES, POLL_TIMEOUT).await?;
    rows_of(target, &body, "client line", |c: &ClientRecord| {
        c.service.as_str()
    })
}

async fn kick(target: &Target, id: u64, connected_ms: u64) -> Result<bool, String> {
    let line = format!("kick {id} {connected_ms}");
    let body = request(target, &line, MAX_POLL_BYTES, POLL_TIMEOUT).await?;
    wire::parse_kick(&body)
}

async fn log_streams(target: &Target) -> Result<Vec<StreamInfo>, String> {
    let body = request(target, "logs streams", MAX_POLL_BYTES, POLL_TIMEOUT).await?;
    let streams = wire::parse_streams(&body)?;
    check_service(target, streams.iter().map(|s| s.service.as_str()))?;
    Ok(streams)
}

async fn log_search(
    target: &Target,
    search: &SearchRequest,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let json = serde_json::to_string(search).map_err(|e| e.to_string())?;
    let deadline = Duration::from_millis(search.timeout_ms) + LOG_TIMEOUT_SLACK;
    let line = format!("logs search {json}");
    let body = request(target, &line, MAX_LOG_BYTES, deadline).await?;
    let outcome = wire::parse_search(&body)?;
    match outcome.get("service").and_then(|s| s.as_str()) {
        Some(s) if s == target.service => Ok(outcome),
        other => Err(format!(
            "answered as service {:?}, expected {:?} — check MonitorTargets",
            other.unwrap_or("unnamed"),
            target.service
        )),
    }
}

/// An epoch-aligned range can touch one bucket more than `range / width`, hence
/// `max_points - 1`; the width is a whole number of sample periods.
#[must_use]
pub fn bucket_ms(range_ms: i64, max_points: i64) -> i64 {
    let gaps = max_points.max(2) - 1;
    let raw = (range_ms.max(1) + gaps - 1) / gaps;
    ((raw + SAMPLE_STEP_MS - 1) / SAMPLE_STEP_MS).max(1) * SAMPLE_STEP_MS
}

pub async fn start(config: &DashboardConfig) -> Option<Arc<Monitor>> {
    let targets = match parse_targets(&config.monitor_targets) {
        Ok(t) if t.is_empty() => {
            tracing::info!("monitor: disabled (MonitorTargets is empty)");
            return None;
        }
        Ok(t) => t,
        Err(e) => {
            tracing::error!("monitor: disabled — {e}");
            return None;
        }
    };
    let path = PathBuf::from(&config.metrics_database);
    let path = if path.is_absolute() {
        path
    } else {
        commons::db::executable_dir().join(path)
    };
    let db = match MetricsDb::open(&path).await {
        Ok(db) => db,
        Err(e) => {
            tracing::error!("monitor: disabled — cannot open {}: {e}", path.display());
            return None;
        }
    };
    tracing::info!(
        "monitor: storing samples in {} ({} day retention), polling {}",
        path.display(),
        config.metrics_retention_days,
        targets
            .iter()
            .map(|t| format!("{}@{}", t.service, t.address))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let monitor = Monitor::new(
        db,
        targets,
        config.metrics_poll_seconds,
        config.metrics_retention_days,
    )
    .with_alerts(Webhook::start(&config.alert_webhook));
    let monitor = Arc::new(monitor);
    tokio::spawn(monitor.clone().run());
    Some(monitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_parse_and_typos_fail_loudly() {
        assert_eq!(
            parse_targets(" game_server=127.0.0.1:7779 , login_server=127.0.0.1:7780 ").unwrap(),
            vec![
                Target {
                    service: "game_server".into(),
                    address: "127.0.0.1:7779".into()
                },
                Target {
                    service: "login_server".into(),
                    address: "127.0.0.1:7780".into()
                },
            ]
        );
        commons::assert_empty!(parse_targets("").unwrap());
        assert!(parse_targets("game_server").is_err());
        assert!(parse_targets("=127.0.0.1:7779").is_err());
        assert!(parse_targets("game_server=7779").is_err());
        assert!(parse_targets("a=h:1,a=h:2").is_err());
    }

    #[test]
    fn a_week_at_500_points_stays_within_500_buckets_wherever_it_starts() {
        let week = 7 * 86_400_000;
        let b = bucket_ms(week, 500);
        assert_eq!(b % SAMPLE_STEP_MS, 0);
        for from in [0, 1, 2_500, b - 1, 1_759_000_003_217] {
            let to = from + week;
            let touched = (to - 1).div_euclid(b) - from.div_euclid(b) + 1;
            assert!(touched <= 500, "from {from}: {touched} buckets of {b} ms");
        }
    }

    #[test]
    fn short_ranges_bottom_out_at_one_sample_per_bucket() {
        assert_eq!(bucket_ms(60_000, 500), SAMPLE_STEP_MS);
        assert_eq!(bucket_ms(0, 500), SAMPLE_STEP_MS);
        assert_eq!(bucket_ms(3_600_000, 2), 3_600_000, "two points: one width");
        assert_eq!(
            bucket_ms(3_600_001, 2),
            3_605_000,
            "rounded up to whole periods"
        );
    }
}
