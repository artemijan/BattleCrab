mod channel;
pub mod clients;
pub mod process;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::net::TcpListener;
use tracing::{info, warn};

use crate::config::PropertiesParser;
use crate::metrics::{Kind, Reading};
use crate::number::ToNumber;
use crate::util::lock;

pub const MONITOR_CONFIG_FILE: &str = "config/Monitor.ini";

#[derive(Debug, Clone)]
pub struct MonitorConfig {
    /// Loopback by default, which is the security control.
    pub bind_address: String,
    /// `0` disables the channel and the sampler.
    pub port: u16,
    pub sample_seconds: u64,
    pub ring_samples: usize,
}

impl MonitorConfig {
    #[must_use]
    pub fn load(root: &str, default_port: u16) -> Self {
        Self::from_parser(
            &PropertiesParser::load_rel(root, MONITOR_CONFIG_FILE),
            default_port,
        )
    }

    #[must_use]
    pub fn from_content(content: &str, default_port: u16) -> Self {
        Self::from_parser(
            &PropertiesParser::from_content(MONITOR_CONFIG_FILE, content),
            default_port,
        )
    }

    fn from_parser(p: &PropertiesParser, default_port: u16) -> Self {
        Self {
            bind_address: p.get_string("InternalMonitorBindAddress", "127.0.0.1"),
            port: p.get_number("InternalMonitorPort", default_port),
            sample_seconds: u64::from(p.get_number::<u32>("SampleSeconds", 5)).max(1),
            ring_samples: p.get_number::<usize>("RingSamples", 720).max(1),
        }
    }
}

pub type HeapProbe = fn() -> Option<u64>;

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// Epoch ms floor-aligned to the sample period, so both servers' samples of
    /// one interval share it.
    pub ts_ms: u64,
    /// Sampler start, epoch ms; a change between samples means the server
    /// restarted.
    pub started_ms: u64,
    pub interval_ms: u64,
    pub cpu_micros: u64,
    pub rss_bytes: Option<u64>,
    pub heap_bytes: Option<u64>,
    /// Counters as their delta over the interval, gauges as their reading.
    pub metrics: BTreeMap<String, u64>,
}

impl Sample {
    #[must_use]
    pub fn to_json_line(&self, service: &str) -> String {
        let body = serde_json::json!({
            "service": service,
            "ts": self.ts_ms,
            "started": self.started_ms,
            "interval_ms": self.interval_ms,
            "cpu_micros": self.cpu_micros,
            "rss_bytes": self.rss_bytes,
            "heap_bytes": self.heap_bytes,
            "metrics": self.metrics,
        });
        format!("{body}\n")
    }
}

pub struct Ring {
    capacity: usize,
    samples: Mutex<VecDeque<Sample>>,
}

impl Ring {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            samples: Mutex::new(VecDeque::with_capacity(capacity)),
        }
    }

    pub fn push(&self, sample: Sample) {
        let mut samples = lock(&self.samples);
        if samples.len() == self.capacity {
            samples.pop_front();
        }
        samples.push_back(sample);
    }

    /// Strictly after `since_ms`, so a poller passing back the last `ts` never
    /// sees it twice.
    pub fn since(&self, since_ms: u64) -> Vec<Sample> {
        lock(&self.samples)
            .iter()
            .filter(|s| s.ts_ms > since_ms)
            .cloned()
            .collect()
    }

    fn last_ts(&self) -> Option<u64> {
        lock(&self.samples).back().map(|s| s.ts_ms)
    }
}

fn interval_values(
    prev: &mut BTreeMap<String, u64>,
    readings: Vec<Reading>,
) -> BTreeMap<String, u64> {
    readings
        .into_iter()
        .map(|r| {
            let value = match r.kind {
                Kind::Gauge => r.value,
                Kind::Counter => {
                    let before = prev.insert(r.name.clone(), r.value).unwrap_or(0);
                    r.value.saturating_sub(before)
                }
            };
            (r.name, value)
        })
        .collect()
}

fn align_down(ms: u64, period_ms: u64) -> u64 {
    ms - ms % period_ms
}

fn until_next_boundary(now_ms: u64, period_ms: u64) -> u64 {
    period_ms - now_ms % period_ms
}

fn epoch_ms() -> u64 {
    crate::util::now_millis().to_u64()
}

struct Sampler {
    period_ms: u64,
    started_ms: u64,
    heap: Option<HeapProbe>,
    prev_counters: BTreeMap<String, u64>,
    prev_cpu: u64,
    prev_at: Instant,
}

impl Sampler {
    fn new(period_ms: u64, heap: Option<HeapProbe>) -> Self {
        let mut prev_counters = BTreeMap::new();
        interval_values(&mut prev_counters, crate::metrics::readings());
        Self {
            period_ms,
            started_ms: epoch_ms(),
            heap,
            prev_counters,
            prev_cpu: process::cpu_micros(),
            prev_at: Instant::now(),
        }
    }

    fn take(&mut self, ts_ms: u64) -> Sample {
        let now = Instant::now();
        let cpu = process::cpu_micros();
        let sample = Sample {
            ts_ms,
            started_ms: self.started_ms,
            interval_ms: now.duration_since(self.prev_at).as_millis().to_u64(),
            cpu_micros: cpu.saturating_sub(self.prev_cpu),
            rss_bytes: process::rss_bytes(),
            heap_bytes: self.heap.and_then(|probe| probe()),
            metrics: interval_values(&mut self.prev_counters, crate::metrics::readings()),
        };
        self.prev_cpu = cpu;
        self.prev_at = now;
        sample
    }

    /// A plain thread, so a busy tokio runtime cannot delay a sample.
    fn run(mut self, ring: &Ring) {
        loop {
            std::thread::sleep(Duration::from_millis(until_next_boundary(
                epoch_ms(),
                self.period_ms,
            )));
            let ts = align_down(epoch_ms(), self.period_ms);
            // A wall clock stepped backwards would repeat a bucket (storage is
            // keyed on service and ts). Skip without advancing the baseline:
            // the next sample covers both.
            if ring.last_ts().is_some_and(|last| ts <= last) {
                continue;
            }
            ring.push(self.take(ts));
        }
    }
}

/// A bind failure is only logged: a server must not fail to boot over a
/// monitoring port.
pub async fn spawn(
    service: &'static str,
    cfg: &MonitorConfig,
    heap: Option<HeapProbe>,
    logs: crate::logsearch::Source,
) {
    if cfg.port == 0 {
        info!("Monitor channel: disabled (InternalMonitorPort = 0).");
        return;
    }
    if let Err(e) = crate::network::internal::check_bind(&cfg.bind_address, cfg.port) {
        warn!(
            "Monitor channel: refusing InternalMonitorBindAddress — {e}. Monitoring unavailable."
        );
        return;
    }
    let bind = format!("{}:{}", cfg.bind_address, cfg.port);
    let listener = match TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            warn!("Monitor channel: could not bind {bind}: {e} — monitoring unavailable.");
            return;
        }
    };
    let ring = Arc::new(Ring::new(cfg.ring_samples));
    let sampler = Sampler::new(cfg.sample_seconds * 1000, heap);
    let sampler_ring = ring.clone();
    if let Err(e) = std::thread::Builder::new()
        .name("monitor-sampler".to_string())
        .spawn(move || sampler.run(&sampler_ring))
    {
        warn!("Monitor channel: could not start the sampler thread: {e} — monitoring unavailable.");
        return;
    }
    info!(
        "Monitor channel: listening on {bind} ({}s samples, {} kept).",
        cfg.sample_seconds, cfg.ring_samples
    );
    tokio::spawn(channel::accept_loop(
        listener,
        channel::Channel::new(service, ring, &clients::PROVIDER, Some(logs)),
    ));
}

pub async fn serve(
    listener: TcpListener,
    service: &'static str,
    logs: Option<crate::logsearch::Source>,
) {
    channel::accept_loop(
        listener,
        channel::Channel::new(service, Arc::new(Ring::new(1)), &clients::PROVIDER, logs),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn readings<const N: usize>(rows: [(&str, Kind, u64); N]) -> Vec<Reading> {
        rows.map(|(name, kind, value)| Reading {
            name: name.to_string(),
            kind,
            value,
        })
        .into()
    }

    pub(super) fn sample(ts_ms: u64) -> Sample {
        Sample {
            ts_ms,
            started_ms: 1,
            interval_ms: 5000,
            cpu_micros: 0,
            rss_bytes: None,
            heap_bytes: None,
            metrics: BTreeMap::new(),
        }
    }

    #[test]
    fn counters_become_deltas_and_gauges_pass_through() {
        let mut prev = BTreeMap::new();
        let first = interval_values(
            &mut prev,
            readings([
                ("packets_in", Kind::Counter, 100),
                ("connections_open", Kind::Gauge, 3),
            ]),
        );
        assert_eq!(first["packets_in"], 100, "no baseline: counts from zero");
        assert_eq!(first["connections_open"], 3);

        let second = interval_values(
            &mut prev,
            readings([
                ("packets_in", Kind::Counter, 130),
                ("connections_open", Kind::Gauge, 2),
            ]),
        );
        assert_eq!(second["packets_in"], 30);
        assert_eq!(second["connections_open"], 2, "a gauge is never diffed");
    }

    #[test]
    fn a_counter_below_its_baseline_saturates_instead_of_wrapping() {
        let mut prev = BTreeMap::from([("ticks".to_string(), 50)]);
        let v = interval_values(&mut prev, readings([("ticks", Kind::Counter, 10)]));
        assert_eq!(v["ticks"], 0);
    }

    #[test]
    fn ring_evicts_the_oldest_and_since_is_strict() {
        let ring = Ring::new(3);
        for ts in [5, 10, 15, 20] {
            ring.push(sample(ts));
        }
        let all: Vec<u64> = ring.since(0).iter().map(|s| s.ts_ms).collect();
        assert_eq!(
            all,
            vec![10, 15, 20],
            "capacity 3: the first sample fell off"
        );
        let newer: Vec<u64> = ring.since(15).iter().map(|s| s.ts_ms).collect();
        assert_eq!(newer, vec![20], "the sample *at* since is not repeated");
        crate::assert_empty!(ring.since(20));
    }

    #[test]
    fn boundaries_align_both_servers_to_the_same_buckets() {
        assert_eq!(align_down(1_759_000_003_217, 5000), 1_759_000_000_000);
        assert_eq!(align_down(1_759_000_005_000, 5000), 1_759_000_005_000);
        assert_eq!(until_next_boundary(1_759_000_003_217, 5000), 1783);
        // On a boundary the wait is a full period: zero would sample one bucket
        // twice.
        assert_eq!(until_next_boundary(1_759_000_005_000, 5000), 5000);
    }

    #[test]
    fn json_line_nests_registry_series_under_metrics() {
        let mut s = sample(1_759_000_005_000);
        s.rss_bytes = Some(64 << 20);
        s.metrics.insert("packets_in".into(), 1204);
        let line = s.to_json_line("game_server");
        assert!(line.ends_with('\n'));
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["service"], "game_server");
        assert_eq!(v["ts"], 1_759_000_005_000u64);
        assert_eq!(v["started"], 1);
        assert_eq!(v["rss_bytes"], 64u64 << 20);
        assert!(v["heap_bytes"].is_null());
        assert_eq!(v["metrics"]["packets_in"], 1204);
    }

    #[test]
    fn config_defaults_and_overrides() {
        let d = MonitorConfig::from_content("", 7779);
        assert_eq!(d.port, 7779);
        assert_eq!(d.bind_address, "127.0.0.1");
        assert_eq!(d.sample_seconds, 5);
        assert_eq!(d.ring_samples, 720);

        let c = MonitorConfig::from_content(
            "InternalMonitorPort = 0\nSampleSeconds = 0\nRingSamples = 10\n",
            7779,
        );
        assert_eq!(c.port, 0);
        assert_eq!(c.sample_seconds, 1, "a zero period would spin");
        assert_eq!(c.ring_samples, 10);
    }

    #[test]
    fn sampler_reports_cpu_and_registry_deltas_for_its_interval() {
        let c = crate::metrics::counter("test_monitor_sampler_counter");
        let mut sampler = Sampler::new(5000, Some(|| Some(123)));
        c.add(7);
        let s = sampler.take(5000);
        assert_eq!(s.metrics["test_monitor_sampler_counter"], 7);
        assert_eq!(s.heap_bytes, Some(123));
        let s2 = sampler.take(10000);
        assert_eq!(s2.metrics["test_monitor_sampler_counter"], 0);
    }
}
