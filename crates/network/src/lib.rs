//! Port of `gameserver/network` — the client-facing network layer.
//!
//! Transport mirrors the login server (tokio, 2-byte LE framing from
//! `commons::network`, inside `commons::tls`); the packet set is game-specific.
//! The connection task owns the TLS stream and the transport handshake
//! (`ProtocolVersion` → `KeyPacket`); gameplay packets are forwarded
//! to the game thread as [`NetEvent::Received`] (`THREADING_MODEL` §1).
//! The game server's link to the login server lives here too, in
//! [`loginlink`].
//!
//! The `network` crate may depend on `data` and `db` (and external crates); it
//! never names `geo` or `gameserver` (docs/CONVENTIONS.md).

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

/// Outbound queue endpoint held by the **game thread** to push serialized packet
/// bodies (opcode + payload, unencrypted) to a connection. The connection task
/// encrypts and frames them.
///
/// Carries [`bytes::Bytes`], not `Vec<u8>`: a broadcast hands the *same* packet
/// to every player in a 3×3×3 block, and cloning `Bytes` is a refcount bump
/// instead of a heap allocation plus a memcpy per recipient. The copy that does
/// have to happen — into the connection's batch — happens in the
/// connection task, on a tokio worker, instead of on the single game thread
/// that everything else is waiting for.
///
/// The channel itself is unbounded (the game thread must never block), but the
/// queue is *pressure-managed*: `depth` counts packets queued and not yet
/// written, and past `drop_threshold` any [`can_be_dropped`] packet is
/// discarded instead of queued — the port of Java `Client.packetCanBeDropped`
/// (`Network.ini` `DropPackets`/`DropPacketThreshold`). A slow or absent
/// reader therefore costs bounded memory for the spammy broadcast traffic,
/// while state-bearing packets still always queue.
///
/// Up to [`MAX_QUEUED_BYTES`], that is. Java has no such bound: a client that
/// stopped reading grew its queue for as long as it stayed connected. Here the
/// connection task closes it.
#[derive(Clone)]
pub struct OutboundTx {
    tx: tokio::sync::mpsc::UnboundedSender<bytes::Bytes>,
    /// What is sent and not yet dequeued by the connection task (which owns
    /// the decrement side).
    queue: std::sync::Arc<OutboundQueue>,
    max_queued_bytes: usize,
    /// This connection's own traffic and start time, for the dashboard's
    /// client list (`docs/MONITORING.md` §10). Here because this handle is
    /// the one piece of the connection every session state already carries.
    stats: std::sync::Arc<commons::monitor::clients::ConnectionStats>,
    drop_packets: bool,
    drop_threshold: usize,
}

/// The most one connection may have queued before it is closed. Not config: a
/// structural bound, like `connection::MAX_PACKETS_IN_FLIGHT`. It has to hold
/// what a client misses while it loads a map and reads nothing. By estimate,
/// arriving among 500 players takes about half a MiB and a busy siege adds
/// some 100 KB a second, so this is over a minute of not reading at all.
pub const MAX_QUEUED_BYTES: usize = 8 * 1024 * 1024;

/// What a queued packet costs beyond its body (the channel slot, the shared
/// buffer's header), so tiny packets are bounded in number too.
const QUEUED_PACKET_OVERHEAD: usize = 64;

/// The fill level of one connection's outbound queue, shared by the game
/// thread's [`OutboundTx`] and the connection task.
#[derive(Default)]
pub(crate) struct OutboundQueue {
    /// Packets — Java `Client._estimateQueueSize`.
    depth: std::sync::atomic::AtomicUsize,
    bytes: std::sync::atomic::AtomicUsize,
    /// Set for good once `bytes` passed the limit: a packet was lost, so the
    /// stream cannot go on.
    overflowed: std::sync::atomic::AtomicBool,
    overflow: tokio::sync::Notify,
}

impl OutboundQueue {
    /// The connection task took one packet of `body_len` bytes off the queue.
    pub(crate) fn note_dequeued(&self, body_len: usize) {
        use std::sync::atomic::Ordering;
        self.depth.fetch_sub(1, Ordering::Relaxed);
        self.bytes
            .fetch_sub(body_len + QUEUED_PACKET_OVERHEAD, Ordering::Relaxed);
    }

    /// Resolves once the queue has passed its limit.
    pub(crate) async fn overflowed(&self) {
        self.overflow.notified().await;
    }
}

/// Dropped-under-pressure counter (Java drops silently; a drop that leaves no
/// trace looks like a network bug when a client misses a movement packet).
fn packets_dropped() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("packets_dropped"))
}

pub(crate) use traffic::{note_connection_opened, note_outbound_batch};

/// Small wrapper module so `connection.rs` records traffic through named
/// verbs instead of reaching into these statics directly — the counter names
/// above stay this module's business.
mod traffic {
    use commons::monitor::clients::ConnectionStats;
    use commons::network::traffic::{
        bytes_out, connections_accepted, connections_open, packets_out,
    };

    /// One socket write carrying `packet_count` frames in `wire_bytes` bytes
    /// — a coalesced batch, or `1` for a frame written on its own.
    pub(crate) fn note_outbound_batch(
        conn: &ConnectionStats,
        packet_count: u64,
        wire_bytes: usize,
    ) {
        packets_out().add(packet_count);
        bytes_out().add(wire_bytes as u64);
        conn.note_out(packet_count, wire_bytes as u64);
    }

    /// The returned guard is the connection's slot in `connections_open`;
    /// the connection task owns it, so the count drops when the task ends
    /// however it ends, including by panic.
    pub(crate) fn note_connection_opened() -> commons::metrics::GaugeHold {
        connections_accepted().incr();
        connections_open().hold()
    }
}

/// Registered at boot so every series reads `0` from the first snapshot
/// instead of being *absent* until first traffic.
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

    /// Another limit than [`MAX_QUEUED_BYTES`]: `usize::MAX` for a bench or a
    /// test that reads the channel itself and reports nothing dequeued.
    #[must_use]
    pub fn with_queue_limit(mut self, max_queued_bytes: usize) -> Self {
        self.max_queued_bytes = max_queued_bytes;
        self
    }

    /// The fill level the connection task lowers as it dequeues.
    pub(crate) fn queue_handle(&self) -> std::sync::Arc<OutboundQueue> {
        self.queue.clone()
    }

    /// The connection's traffic counters, which the connection task bumps.
    #[must_use]
    pub fn stats_handle(&self) -> std::sync::Arc<commons::monitor::clients::ConnectionStats> {
        self.stats.clone()
    }

    #[must_use]
    pub fn stats(&self) -> &commons::monitor::clients::ConnectionStats {
        &self.stats
    }

    /// Queue one packet body, or drop it under pressure. A send to a closed
    /// channel (connection task gone, session not yet reaped) is silently
    /// discarded, as before. So is everything once the queue has passed its
    /// limit: the connection task is closing the socket.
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
        // Counted before it is queued, or the connection task could take it
        // off first and wrap the count below zero.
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

/// Test convenience: wrap a bare channel sender with the drop policy off, so
/// the hundreds of `Session::new(id, out_tx, …)` fixtures keep reading as
/// plain channels. Deliberately `cfg(test)`: production must decide its drop
/// policy explicitly via [`OutboundTx::new`].
#[cfg(any(test, feature = "test-support"))]
impl From<tokio::sync::mpsc::UnboundedSender<bytes::Bytes>> for OutboundTx {
    fn from(tx: tokio::sync::mpsc::UnboundedSender<bytes::Bytes>) -> Self {
        Self::new(tx, false, 0).with_queue_limit(usize::MAX)
    }
}

/// Port of the `WritablePacket.canBeDropped` overrides: the packet types Java
/// marks disposable under outbound pressure. All are high-frequency broadcast
/// state the next update of which supersedes the lost one (a missed
/// `StatusUpdate` is corrected by the next; a missed `MoveToLocation` by the
/// next move or the arrival `StopMove`). Everything else — inventory, dialog,
/// combat results — must never be dropped: the client has no way to recover
/// the state. Keyed by opcode because the game thread queues serialized
/// bodies; like `flood.rs`, a missing entry here is a missing table row, not a
/// silently unguarded call site.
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

/// Sender facade for the network's share of the unified service→game channel
/// (`events::GameEvent`). `std::sync::mpsc` because the game thread
/// is a plain (non-async) thread that sleeps on the receiver between tick
/// boundaries; sends from the async connection tasks are non-blocking and
/// wake it.
///
/// The field is the boot's push into that channel, built by
/// `events::net_event_tx`, which tags each event with its service.
#[derive(Clone)]
pub struct NetEventTx(
    pub std::sync::Arc<dyn Fn(NetEvent) -> Result<(), std::sync::mpsc::SendError<()>> + Send + Sync>,
);

impl NetEventTx {
    /// Hands an event to the game thread.
    ///
    /// # Errors
    ///
    /// When the game thread is gone; callers treat it as shutdown.
    pub fn send(&self, event: NetEvent) -> Result<(), std::sync::mpsc::SendError<()>> {
        self.0(event)
    }
}

/// Events the network layer reports to the game thread.
pub enum NetEvent {
    /// A client finished connecting; carries the handle the game thread uses to
    /// send packets back and identify the client.
    Connected {
        client_id: u32,
        out: OutboundTx,
        addr: std::net::SocketAddr,
    },
    /// A decrypted gameplay packet body (opcode byte + payload) past the
    /// transport handshake. Opcode dispatch happens on the game thread (G2+).
    Received {
        client_id: u32,
        data: Vec<u8>,
        /// The connection's in-flight slot; dropping the handled event
        /// releases it, letting the read task pull the next frame
        /// (`connection::MAX_PACKETS_IN_FLIGHT`).
        permit: tokio::sync::OwnedSemaphorePermit,
    },
    /// The client announced its protocol version during the handshake.
    ///
    /// Purely informational on the game thread — the handshake itself already
    /// accepted or rejected the version connection-side. It is forwarded so
    /// `//charinfo`'s `%protocol%` has something to read, which is the one
    /// place Java surfaces `GameClient.getProtocolVersion()` to an operator.
    ProtocolVersion { client_id: u32, version: i32 },
    /// The connection closed (EOF, IO error, or server-side close).
    Disconnected { client_id: u32 },
}

#[cfg(test)]
mod outbound_tests {
    use super::*;

    fn body(opcode: u8) -> bytes::Bytes {
        bytes::Bytes::from(vec![opcode, 0, 0, 0, 0])
    }

    /// A connection's sending half and what it queues.
    fn outbound(drop_packets: bool, threshold: usize) -> (OutboundTx, OutboundRx) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (OutboundTx::new(tx, drop_packets, threshold), rx)
    }

    /// `CharInfo` — a state-bearing packet the client cannot recover if lost.
    const NOT_DROPPABLE: u8 = server_packets::opcodes::CHAR_INFO;

    /// The six `canBeDropped` overrides, and nothing else nearby.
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
        // `ActionFailed`'s override is commented out in Java — not droppable.
        assert!(!can_be_dropped(server_packets::opcodes::ACTION_FAIL));
    }

    /// Java `packetCanBeDropped`: strictly *over* the threshold, droppable
    /// packets are discarded; state-bearing packets always queue.
    #[test]
    fn past_the_threshold_only_droppable_packets_are_discarded() {
        use server_packets::opcodes as op;

        let (out, mut rx) = outbound(true, 2);
        // Depths 0, 1, 2 — none strictly over 2, all queue.
        for _ in 0..3 {
            out.send(body(op::MOVE_TO_LOCATION));
        }
        // Depth 3 > 2: the droppable is discarded, the state-bearing queues.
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

    /// The connection task's decrement reopens the queue for droppables —
    /// pressure is a state, not a latch.
    #[test]
    fn draining_the_queue_lets_droppable_packets_flow_again() {
        use server_packets::opcodes as op;

        let (out, mut rx) = outbound(true, 0);
        out.send(body(op::MOVE_TO_LOCATION)); // depth 0 → queues
        out.send(body(op::MOVE_TO_LOCATION)); // depth 1 > 0 → dropped
        // The connection task dequeues (as its write loop does)…
        let taken = rx.try_recv().expect("the first packet");
        out.queue_handle().note_dequeued(taken.len());
        // …and the next droppable queues again.
        out.send(body(op::MOVE_TO_LOCATION));
        assert!(rx.try_recv().is_ok());
    }

    /// Up to the limit every packet queues, and dequeuing makes room again.
    /// The packet past it is refused, and so is every later one: the stream
    /// has a hole, so the connection has to go.
    #[tokio::test]
    async fn a_queue_past_its_limit_takes_nothing_more() {
        let cost = body(NOT_DROPPABLE).len() + QUEUED_PACKET_OVERHEAD;
        let (out, mut rx) = outbound(false, 0);
        let out = out.with_queue_limit(3 * cost);
        let queue = out.queue_handle();
        // A client that keeps up is never cut off, however much it is sent.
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

    /// `DropPackets = False` (Java's code default): never drop anything.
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
