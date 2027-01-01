pub mod client_packets;
pub mod connection;
pub mod connection_state;
pub mod enter_world;
pub mod html_actions;
pub mod loginlink;
pub mod masks;
pub mod server_packets;
pub mod trade;
pub mod user_info;

pub use connection_state::ConnectionState;

/// The channel is unbounded because the game thread must never block. Past
/// `drop_threshold` queued packets the droppable ones are discarded; past
/// `MAX_QUEUED_BYTES` the connection is closed.
#[derive(Clone)]
pub struct OutboundTx {
    tx: tokio::sync::mpsc::UnboundedSender<bytes::Bytes>,
    queue: std::sync::Arc<OutboundQueue>,
    max_queued_bytes: usize,
    stats: std::sync::Arc<commons::monitor::clients::ConnectionStats>,
    drop_packets: bool,
    drop_threshold: usize,
}

/// It has to hold what a client misses while it loads a map and reads nothing.
pub const MAX_QUEUED_BYTES: usize = 8 * 1024 * 1024;

/// Counted per packet, so that tiny packets are bounded in number too.
const QUEUED_PACKET_OVERHEAD: usize = 64;

#[derive(Default)]
pub(crate) struct OutboundQueue {
    depth: std::sync::atomic::AtomicUsize,
    bytes: std::sync::atomic::AtomicUsize,
    /// Never cleared: a packet was lost, so the stream cannot go on.
    overflowed: std::sync::atomic::AtomicBool,
    overflow: tokio::sync::Notify,
}

impl OutboundQueue {
    pub(crate) fn note_dequeued(&self, body_len: usize) {
        use std::sync::atomic::Ordering;
        self.depth.fetch_sub(1, Ordering::Relaxed);
        self.bytes
            .fetch_sub(body_len + QUEUED_PACKET_OVERHEAD, Ordering::Relaxed);
    }

    pub(crate) async fn overflowed(&self) {
        self.overflow.notified().await;
    }
}

fn packets_dropped() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("packets_dropped"))
}

pub(crate) use traffic::{note_connection_opened, note_outbound_batch};

mod traffic {
    use commons::monitor::clients::ConnectionStats;
    use commons::network::traffic::{
        bytes_out, connections_accepted, connections_open, packets_out,
    };

    pub(crate) fn note_outbound_batch(
        conn: &ConnectionStats,
        packet_count: u64,
        wire_bytes: usize,
    ) {
        packets_out().add(packet_count);
        bytes_out().add(wire_bytes as u64);
        conn.note_out(packet_count, wire_bytes as u64);
    }

    pub(crate) fn note_connection_opened() -> commons::metrics::GaugeHold {
        connections_accepted().incr();
        connections_open().hold()
    }
}

pub fn register_metrics() {
    use commons::network::traffic::{
        bytes_in, bytes_out, connections_accepted, connections_open, packets_in, packets_out,
    };
    packets_dropped();
    packets_in();
    bytes_in();
    packets_out();
    bytes_out();
    connections_accepted();
    connections_open().set(0);
}

impl OutboundTx {
    #[must_use]
    pub fn new(
        tx: tokio::sync::mpsc::UnboundedSender<bytes::Bytes>,
        drop_packets: bool,
        drop_threshold: usize,
    ) -> Self {
        Self {
            tx,
            queue: std::sync::Arc::default(),
            max_queued_bytes: MAX_QUEUED_BYTES,
            stats: std::sync::Arc::default(),
            drop_packets,
            drop_threshold,
        }
    }

    /// `usize::MAX` suits a bench or test that reads the channel itself and
    /// reports nothing dequeued.
    #[must_use]
    pub fn with_queue_limit(mut self, max_queued_bytes: usize) -> Self {
        self.max_queued_bytes = max_queued_bytes;
        self
    }

    pub(crate) fn queue_handle(&self) -> std::sync::Arc<OutboundQueue> {
        self.queue.clone()
    }

    #[must_use]
    pub fn stats_handle(&self) -> std::sync::Arc<commons::monitor::clients::ConnectionStats> {
        self.stats.clone()
    }

    #[must_use]
    pub fn stats(&self) -> &commons::monitor::clients::ConnectionStats {
        &self.stats
    }

    pub fn send(&self, body: bytes::Bytes) {
        use std::sync::atomic::Ordering;
        if self.drop_packets
            && self.queue.depth.load(Ordering::Relaxed) > self.drop_threshold
            && can_be_dropped(body.first().copied().unwrap_or(0))
        {
            packets_dropped().incr();
            return;
        }
        if self.queue.overflowed.load(Ordering::Relaxed) {
            return;
        }
        // Counted before it is queued, or the connection task could take it off
        // first and wrap the count below zero.
        let cost = body.len() + QUEUED_PACKET_OVERHEAD;
        let queued = self.queue.bytes.fetch_add(cost, Ordering::Relaxed) + cost;
        if queued > self.max_queued_bytes {
            self.queue.overflowed.store(true, Ordering::Relaxed);
            self.queue.overflow.notify_one();
            return;
        }
        self.queue.depth.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(body).is_err() {
            self.queue.note_dequeued(cost - QUEUED_PACKET_OVERHEAD);
        }
    }
}

pub type OutboundRx = tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>;

#[cfg(any(test, feature = "test-support"))]
impl From<tokio::sync::mpsc::UnboundedSender<bytes::Bytes>> for OutboundTx {
    fn from(tx: tokio::sync::mpsc::UnboundedSender<bytes::Bytes>) -> Self {
        Self::new(tx, false, 0).with_queue_limit(usize::MAX)
    }
}

/// List only packets whose next update supersedes a lost one: the client cannot
/// recover lost inventory, dialog or combat state.
#[must_use]
pub fn can_be_dropped(opcode: u8) -> bool {
    use server_packets::opcodes as op;
    matches!(
        opcode,
        op::STATUS_UPDATE
            | op::AUTO_ATTACK_START
            | op::AUTO_ATTACK_STOP
            | op::SOCIAL_ACTION
            | op::MOVE_TO_PAWN
            | op::MOVE_TO_LOCATION
    )
}

#[derive(Clone)]
pub struct NetEventTx(
    pub std::sync::Arc<dyn Fn(NetEvent) -> Result<(), std::sync::mpsc::SendError<()>> + Send + Sync>,
);

impl From<std::sync::mpsc::Sender<NetEvent>> for NetEventTx {
    fn from(tx: std::sync::mpsc::Sender<NetEvent>) -> Self {
        Self(std::sync::Arc::new(move |event| {
            tx.send(event).map_err(|_| std::sync::mpsc::SendError(()))
        }))
    }
}

impl NetEventTx {
    /// # Errors
    ///
    /// When the game thread is gone; callers treat it as shutdown.
    pub fn send(&self, event: NetEvent) -> Result<(), std::sync::mpsc::SendError<()>> {
        self.0(event)
    }
}

pub enum NetEvent {
    Connected {
        client_id: u32,
        out: OutboundTx,
        addr: std::net::SocketAddr,
    },
    Received {
        client_id: u32,
        data: Vec<u8>,
        permit: tokio::sync::OwnedSemaphorePermit,
    },
    ProtocolVersion {
        client_id: u32,
        version: i32,
    },
    Disconnected {
        client_id: u32,
    },
}

#[cfg(test)]
mod outbound_tests {
    use super::*;

    fn body(opcode: u8) -> bytes::Bytes {
        bytes::Bytes::from(vec![opcode, 0, 0, 0, 0])
    }

    fn outbound(drop_packets: bool, threshold: usize) -> (OutboundTx, OutboundRx) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (OutboundTx::new(tx, drop_packets, threshold), rx)
    }

    const NOT_DROPPABLE: u8 = server_packets::opcodes::CHAR_INFO;

    #[test]
    fn the_droppable_set_matches_javas_overrides() {
        use server_packets::opcodes as op;
        for op in [
            op::STATUS_UPDATE,
            op::AUTO_ATTACK_START,
            op::AUTO_ATTACK_STOP,
            op::SOCIAL_ACTION,
            op::MOVE_TO_PAWN,
            op::MOVE_TO_LOCATION,
        ] {
            assert!(can_be_dropped(op), "0x{op:02x} overrides canBeDropped");
        }
        assert!(!can_be_dropped(NOT_DROPPABLE));
        assert!(!can_be_dropped(server_packets::opcodes::ACTION_FAIL));
    }

    #[test]
    fn past_the_threshold_only_droppable_packets_are_discarded() {
        use server_packets::opcodes as op;

        let (out, mut rx) = outbound(true, 2);
        for _ in 0..3 {
            out.send(body(op::MOVE_TO_LOCATION));
        }
        out.send(body(op::STATUS_UPDATE));
        out.send(body(NOT_DROPPABLE));
        let mut queued = Vec::new();
        while let Ok(b) = rx.try_recv() {
            queued.push(b[0]);
        }
        assert_eq!(
            queued,
            vec![
                op::MOVE_TO_LOCATION,
                op::MOVE_TO_LOCATION,
                op::MOVE_TO_LOCATION,
                NOT_DROPPABLE
            ],
            "one StatusUpdate dropped, everything else in order"
        );
    }

    #[test]
    fn draining_the_queue_lets_droppable_packets_flow_again() {
        use server_packets::opcodes as op;

        let (out, mut rx) = outbound(true, 0);
        out.send(body(op::MOVE_TO_LOCATION));
        out.send(body(op::MOVE_TO_LOCATION));
        let taken = rx.try_recv().expect("the first packet");
        out.queue_handle().note_dequeued(taken.len());
        out.send(body(op::MOVE_TO_LOCATION));
        assert!(rx.try_recv().is_ok());
    }

    #[tokio::test]
    async fn a_queue_past_its_limit_takes_nothing_more() {
        let cost = body(NOT_DROPPABLE).len() + QUEUED_PACKET_OVERHEAD;
        let (out, mut rx) = outbound(false, 0);
        let out = out.with_queue_limit(3 * cost);
        let queue = out.queue_handle();
        for _ in 0..10 {
            for _ in 0..3 {
                out.send(body(NOT_DROPPABLE));
            }
            for _ in 0..3 {
                queue.note_dequeued(rx.try_recv().expect("queued").len());
            }
        }
        for _ in 0..4 {
            out.send(body(NOT_DROPPABLE));
        }
        tokio::time::timeout(std::time::Duration::from_secs(5), queue.overflowed())
            .await
            .expect("the connection task is told");
        for _ in 0..3 {
            queue.note_dequeued(rx.try_recv().expect("within the limit").len());
        }
        out.send(body(NOT_DROPPABLE));
        assert!(rx.try_recv().is_err(), "nothing follows the lost packet");
    }

    #[test]
    fn with_the_policy_off_nothing_is_ever_dropped() {
        let (out, mut rx) = outbound(false, 0);
        for _ in 0..10 {
            out.send(body(server_packets::opcodes::STATUS_UPDATE));
        }
        let mut n = 0;
        while rx.try_recv().is_ok() {
            n += 1;
        }
        assert_eq!(n, 10);
    }
}
