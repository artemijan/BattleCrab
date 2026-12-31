use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::epoch_ms;

#[derive(Debug)]
pub struct ConnectionStats {
    connected_ms: u64,
    packets_in: AtomicU64,
    bytes_in: AtomicU64,
    packets_out: AtomicU64,
    bytes_out: AtomicU64,
    last_in_ms: AtomicU64,
}

impl ConnectionStats {
    #[must_use]
    pub fn new() -> Self {
        Self::started_at(epoch_ms())
    }

    #[must_use]
    pub fn started_at(connected_ms: u64) -> Self {
        Self {
            connected_ms,
            packets_in: AtomicU64::new(0),
            bytes_in: AtomicU64::new(0),
            packets_out: AtomicU64::new(0),
            bytes_out: AtomicU64::new(0),
            last_in_ms: AtomicU64::new(0),
        }
    }

    pub fn connected_ms(&self) -> u64 {
        self.connected_ms
    }

    pub fn note_in(&self, wire_bytes: u64) {
        self.packets_in.fetch_add(1, Ordering::Relaxed);
        self.bytes_in.fetch_add(wire_bytes, Ordering::Relaxed);
        self.last_in_ms.store(epoch_ms(), Ordering::Relaxed);
    }

    pub fn note_out(&self, packets: u64, wire_bytes: u64) {
        self.packets_out.fetch_add(packets, Ordering::Relaxed);
        self.bytes_out.fetch_add(wire_bytes, Ordering::Relaxed);
    }

    pub fn traffic(&self) -> Traffic {
        let last = self.last_in_ms.load(Ordering::Relaxed);
        Traffic {
            packets_in: self.packets_in.load(Ordering::Relaxed),
            bytes_in: self.bytes_in.load(Ordering::Relaxed),
            packets_out: self.packets_out.load(Ordering::Relaxed),
            bytes_out: self.bytes_out.load(Ordering::Relaxed),
            last_packet_ms: (last != 0).then_some(last),
        }
    }
}

impl Default for ConnectionStats {
    fn default() -> Self {
        Self::new()
    }
}

/// Totals since the connection opened.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Traffic {
    pub packets_in: u64,
    pub bytes_in: u64,
    pub packets_out: u64,
    pub bytes_out: u64,
    pub last_packet_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientRecord {
    #[serde(default)]
    pub service: String,
    pub id: u64,
    pub ip: String,
    pub port: u16,
    pub connected_ms: u64,
    pub stage: String,
    pub account: Option<String>,
    pub character: Option<String>,
    /// The MAC address the client reports; `None` when it sends none.
    pub hwid: Option<String>,
    pub traffic: Traffic,
    #[serde(default)]
    pub details: serde_json::Map<String, serde_json::Value>,
}

pub type ClientsReply = tokio::sync::oneshot::Receiver<Vec<ClientRecord>>;

pub type KickReply = tokio::sync::oneshot::Receiver<bool>;

pub struct Provider {
    pub list: Box<dyn Fn() -> Option<ClientsReply> + Send + Sync>,
    /// `connected_ms` must match too: ids are reused across restarts, and a
    /// stale list must not kick whoever has the id now.
    pub kick: Box<dyn Fn(u64, u64) -> Option<KickReply> + Send + Sync>,
}

#[derive(Default)]
pub struct ProviderSlot(OnceLock<Provider>);

impl ProviderSlot {
    #[must_use]
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    pub(crate) fn list(&self) -> Option<ClientsReply> {
        (self.0.get()?.list)()
    }

    pub(crate) fn kick(&self, id: u64, connected_ms: u64) -> Option<KickReply> {
        (self.0.get()?.kick)(id, connected_ms)
    }

    fn set(&self, provider: Provider) -> bool {
        self.0.set(provider).is_ok()
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&self, provider: Provider) -> bool {
        self.set(provider)
    }
}

pub(crate) static PROVIDER: ProviderSlot = ProviderSlot::new();

/// The first call wins.
pub fn set_provider(
    list: impl Fn() -> Option<ClientsReply> + Send + Sync + 'static,
    kick: impl Fn(u64, u64) -> Option<KickReply> + Send + Sync + 'static,
) {
    let provider = Provider {
        list: Box::new(list),
        kick: Box::new(kick),
    };
    if !PROVIDER.set(provider) {
        tracing::warn!("monitor: a clients provider was already installed; ignoring another");
    }
}

pub fn ready<T>(value: T) -> Option<tokio::sync::oneshot::Receiver<T>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = tx.send(value);
    Some(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traffic_accumulates_and_stamps_the_last_inbound_frame() {
        let stats = ConnectionStats::started_at(1);
        assert_eq!(stats.traffic().last_packet_ms, None);
        stats.note_in(10);
        stats.note_in(5);
        stats.note_out(3, 40);
        let t = stats.traffic();
        assert_eq!(
            (t.packets_in, t.bytes_in, t.packets_out, t.bytes_out),
            (2, 15, 3, 40)
        );
        assert!(t.last_packet_ms.is_some_and(|ms| ms > 1));
    }

    #[test]
    fn a_record_round_trips_in_camel_case() {
        let record = ClientRecord {
            service: "game_server".into(),
            id: 7,
            ip: "10.0.0.1".into(),
            port: 51000,
            connected_ms: 1,
            stage: "in_game".into(),
            account: Some("acc".into()),
            character: Some("Hero".into()),
            hwid: None,
            traffic: Traffic::default(),
            details: serde_json::Map::new(),
        };
        let json = serde_json::to_value(&record).unwrap();
        assert_eq!(json["connectedMs"], 1);
        assert_eq!(json["traffic"]["packetsIn"], 0);
        assert_eq!(
            serde_json::from_value::<ClientRecord>(json).unwrap(),
            record
        );
    }
}
