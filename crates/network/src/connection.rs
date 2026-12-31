//! Per-connection tokio task + the acceptor. Replaces Async-mmocore's AIO
//! read/write handlers (THREADING_MODEL §1).
//!
//! One task per socket owns the [`GameClient`] transport state (and thus the
//! cipher). It reads → decrypts → either answers the transport handshake
//! (`ProtocolVersion` → `KeyPacket`) itself, or forwards the decrypted body to
//! the game thread. Outbound packet bodies queued by the game thread are
//! encrypted and framed here.

use rustc_hash::FxHashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use commons::monitor::clients::ConnectionStats;
use commons::network::traffic::note_inbound_frame;
use commons::network::{FrameReader, HEADER_SIZE, write_frame};
use commons::tls::{self, TlsAcceptor};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tracing::{debug, info, warn};

use data::config::SecurityConfig;

use super::client_packets::opcodes as cop;
use super::client_packets::session::ProtocolVersion;
use super::game_client::GameClient;
use super::server_packets::key_packet;
use super::{ConnectionState, NetEvent, NetEventTx, note_connection_opened, note_outbound_batch};

/// Frame payloads never exceed the 16-bit length header.
const MAX_PAYLOAD: usize = u16::MAX as usize;

/// Stop coalescing outbound packets once the batch reaches this size and get
/// it on the wire; whatever is still queued rides the next wakeup. Bounds the
/// per-connection buffer against a pathological burst without capping the
/// common case (a tick's worth of packets is far below this).
const OUT_BATCH_SOFT_LIMIT: usize = 32 * 1024;

/// Capacity the outbound batch buffer is allowed to retain between wakeups.
/// Anything larger was a one-off burst and is released rather than held per
/// connection for the rest of the session.
const OUT_BATCH_KEEP_CAPACITY: usize = 8 * 1024;

/// After a write, packets gather this long before the next one. A lone packet
/// still goes out at once; in a crowd, where one arrives every few
/// milliseconds, each would otherwise cost every onlooker's task a wakeup and a
/// socket write of its own (`benches/send.rs`).
const OUT_GATHER: Duration = Duration::from_millis(10);

/// How long the goodbye at the end of a connection may take.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

/// The handshake-relevant config, resolved once from `ServerConfig`.
pub struct NetworkConfig {
    /// Serves TLS under the server's key (`Server.ini` `TlsKeyFile`).
    pub tls: TlsAcceptor,
    pub packet_encryption: bool,
    pub protocol_list: Vec<i32>,
    pub server_id: i32,
    pub is_classic: bool,
    /// `Security.ini` — the transport-level flood limits.
    pub security: SecurityConfig,
    /// `Network.ini` `DropPackets` — the outbound drop policy switch.
    pub drop_packets: bool,
    /// `Network.ini` `DropPacketThreshold` — outbound queue depth above which
    /// disposable packets are dropped.
    pub drop_packet_threshold: usize,
}

/// Inbound packets one connection may have *queued at the game thread* before
/// its socket stops being read (the read task blocks on a permit, so TCP flow
/// control pushes back to the client). Bounds what one connection can put in
/// flight during a game-thread stall to a constant, where the per-second rate
/// limit above alone would let the backlog grow for as long as the stall
/// lasts. Not config: like the frame-size limit, it is a structural bound far
/// above anything a real client queues (a tick drains the whole backlog), not
/// an operator tunable. Java has no equivalent — its unbounded instant pool
/// queue is one of the defects THREADING_MODEL §3 lists.
const MAX_PACKETS_IN_FLIGHT: usize = 256;

/// Java `FloodProtectedListener.ForeignConnection`: what one address is doing.
struct ForeignConnection {
    /// Live connections from this address.
    connection_number: i32,
    last_connection: Instant,
    /// Java's `isFlooding` latch — log the onset and the recovery, not each
    /// refused packet.
    is_flooding: bool,
}

/// Java: `ConnectionBuilder<>(addr, GameClient::new, GamePacketHandler, ...).build().start()`.
///
/// Plus the per-IP accept rules Java keeps in `FloodProtectedListener` (which
/// upstream wires only to the game-server↔login listener, never to players).
///
/// `bans` is the database the IP ban list (`ip_bans`) is read from, once per
/// accepted connection — the same check the login server makes, so a ban
/// placed on the dashboard or by the authentication deadline
/// (`game_loop::net::auth_guard`) applies here at once. `None` skips it.
///
/// The per-address table is owned **solely by this task** and connections
/// report their close over a channel, rather than sharing a `Mutex`: the game
/// server deliberately holds exactly one lock process-wide
/// (`geo::GeoEngine::nswe_overrides`), which is the standing argument for not
/// needing Java's deadlock detector, and a second lock would cost that argument
/// for no benefit here.
pub async fn accept_loop(
    listener: TcpListener,
    net_tx: NetEventTx,
    cfg: Arc<NetworkConfig>,
    bans: Option<entities::sea_orm::DatabaseConnection>,
) {
    static NEXT_ID: AtomicU32 = AtomicU32::new(1);
    let (closed_tx, mut closed_rx) = tokio::sync::mpsc::unbounded_channel::<IpAddr>();
    let mut per_ip: FxHashMap<IpAddr, ForeignConnection> = FxHashMap::default();

    loop {
        tokio::select! {
            // Java `removeFloodProtection`: drop the address once its last
            // connection is gone, so the table tracks live clients only.
            Some(ip) = closed_rx.recv() => {
                if let Some(entry) = per_ip.get_mut(&ip) {
                    entry.connection_number -= 1;
                    if entry.connection_number <= 0 {
                        per_ip.remove(&ip);
                    }
                }
            }
            accepted = listener.accept() => match accepted {
                Ok((stream, addr)) => {
                    if cfg.security.enable_connection_flood_protection
                        && refuse_connection(&mut per_ip, addr.ip(), &cfg.security, Instant::now())
                    {
                        // Dropping the stream closes it, as Java's
                        // `connection.close()` does.
                        continue;
                    }
                    let client_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                    let net_tx = net_tx.clone();
                    let cfg = cfg.clone();
                    let closed_tx = closed_tx.clone();
                    let bans = bans.clone();
                    tokio::spawn(async move {
                        // In the connection's own task, so a slow lookup
                        // holds up this connection and not the acceptor.
                        if let Some(db) = &bans
                            && is_banned(db, addr.ip()).await
                        {
                            debug!("GameServer: refused {addr} — the address is banned");
                            let _ = closed_tx.send(addr.ip());
                            return;
                        }
                        let _open_slot = note_connection_opened();
                        stream.set_nodelay(true).ok();
                        // The game thread hears of a client only once the
                        // handshake is through.
                        let ended = match tls::accept(&cfg.tls, stream).await {
                            Ok(stream) => handle(stream, addr, client_id, net_tx, cfg).await,
                            Err(e) => Err(e),
                        };
                        if let Err(e) = ended {
                            debug!("client {client_id} ({addr}) ended: {e}");
                        }
                        let _ = closed_tx.send(addr.ip());
                    });
                }
                Err(e) => {
                    warn!("GameServer: accept error: {e}");
                }
            },
        }
    }
}

/// Whether `ip_bans` covers `ip` right now. A database error lets the client
/// through, as on the login server: the ban list is not worth refusing every
/// player over.
async fn is_banned(db: &entities::sea_orm::DatabaseConnection, ip: IpAddr) -> bool {
    match entities::repo::ip_bans::active_for(db, &ip.to_string(), commons::util::now_millis())
        .await
    {
        Ok(ban) => ban.is_some(),
        Err(e) => {
            warn!("GameServer: could not check {ip} against ip_bans: {e}");
            false
        }
    }
}

/// Java `FloodProtectedListener.run`'s accept test, verbatim in structure:
/// count the new connection first, then refuse when *any* of the three rules
/// trips. Returns `true` when the connection must be dropped.
fn refuse_connection(
    per_ip: &mut FxHashMap<IpAddr, ForeignConnection>,
    ip: IpAddr,
    cfg: &SecurityConfig,
    now: Instant,
) -> bool {
    let Some(entry) = per_ip.get_mut(&ip) else {
        per_ip.insert(
            ip,
            ForeignConnection {
                connection_number: 1,
                last_connection: now,
                is_flooding: false,
            },
        );
        return false;
    };

    entry.connection_number += 1;
    let since_last = now.duration_since(entry.last_connection);
    let too_many_too_fast = entry.connection_number > cfg.fast_connection_limit
        && since_last < Duration::from_millis(cfg.normal_connection_time.max(0) as u64);
    let too_fast = since_last < Duration::from_millis(cfg.fast_connection_time.max(0) as u64);
    let too_many = entry.connection_number > cfg.max_connections_per_ip;

    if too_many_too_fast || too_fast || too_many {
        // Java updates `lastConnection` on the *refused* attempt too, so a
        // client hammering the port keeps pushing its own window out.
        entry.last_connection = now;
        entry.connection_number -= 1;
        if !entry.is_flooding {
            warn!("GameServer: potential connection flood from {ip}");
        }
        entry.is_flooding = true;
        return true;
    }

    if entry.is_flooding {
        entry.is_flooding = false;
        info!("GameServer: {ip} is not considered as flooding anymore.");
    }
    entry.last_connection = now;
    false
}

/// A fixed one-second window of inbound packets for one connection.
///
/// The game thread's inbound queue is unbounded, so without this a single
/// socket can put an unbounded amount of work in flight between two 100 ms
/// ticks. This is a transport backstop — per-*action* limits are
/// `FloodProtector.ini`'s job — so it only trips far above any real client,
/// and it closes the connection rather than silently dropping packets, which
/// would desynchronise the client's view of its own requests.
struct PacketRateLimiter {
    window_start: Instant,
    count: u32,
    max_per_second: u32,
}

impl PacketRateLimiter {
    fn new(max_per_second: u32) -> Self {
        Self {
            window_start: Instant::now(),
            count: 0,
            max_per_second,
        }
    }

    /// `true` when this packet is over the limit and the connection should die.
    fn is_over_limit(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window_start) >= Duration::from_secs(1) {
            self.window_start = now;
            self.count = 0;
        }
        self.count += 1;
        self.count > self.max_per_second
    }
}

/// The connection task's end of the outbound queue.
struct Outbound {
    rx: super::OutboundRx,
    queue: Arc<super::OutboundQueue>,
    stats: Arc<ConnectionStats>,
}

/// One connection from accept to close: announces it to the game thread,
/// serves it, and reports its end however it came.
async fn handle<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    addr: SocketAddr,
    client_id: u32,
    net_tx: NetEventTx,
    cfg: Arc<NetworkConfig>,
) -> std::io::Result<()> {
    let (out_tx, rx) = tokio::sync::mpsc::unbounded_channel::<bytes::Bytes>();
    let out = super::OutboundTx::new(out_tx, cfg.drop_packets, cfg.drop_packet_threshold);
    // The decrement side of the fill level; the game thread's sends increment
    // it inside `OutboundTx::send`.
    let queue = out.queue_handle();
    let outbound = Outbound {
        rx,
        queue: queue.clone(),
        stats: out.stats_handle(),
    };
    // Tell the game thread this client exists (registry, later broadcast).
    if net_tx
        .send(NetEvent::Connected {
            client_id,
            out,
            addr,
        })
        .is_err()
    {
        return Ok(()); // game thread gone
    }

    // A client that stops reading leaves `serve` waiting inside a socket
    // write, so the overflow is watched from outside: it cancels `serve`
    // wherever that waits, and the socket closes with it.
    let result = tokio::select! {
        result = serve(&mut stream, addr, client_id, &net_tx, &cfg, outbound) => {
            // Says goodbye, so that the client can tell the end from a cut line.
            let _ = tokio::time::timeout(CLOSE_TIMEOUT, stream.shutdown()).await;
            result
        }
        () = queue.overflowed() => {
            warn!(
                "GameServer: client {client_id} ({addr}) stopped reading, over {} KB \
                 queued — closing.",
                super::MAX_QUEUED_BYTES / 1024
            );
            Ok(())
        }
    };
    let _ = net_tx.send(NetEvent::Disconnected { client_id });
    result
}

/// Moves packets both ways until the connection ends.
async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    addr: SocketAddr,
    client_id: u32,
    net_tx: &NetEventTx,
    cfg: &NetworkConfig,
    outbound: Outbound,
) -> std::io::Result<()> {
    let Outbound {
        rx: mut out_rx,
        queue,
        stats,
    } = outbound;
    // The inbound in-flight bound (`MAX_PACKETS_IN_FLIGHT`): each forwarded
    // packet carries a permit the game thread releases by dropping the event.
    let in_flight = Arc::new(tokio::sync::Semaphore::new(MAX_PACKETS_IN_FLIGHT));

    let mut client = GameClient::new(client_id, cfg.packet_encryption);
    let mut frames = FrameReader::default();
    // Reused across wakeups so the steady state allocates nothing to send.
    let mut out_batch: Vec<u8> = Vec::with_capacity(OUT_BATCH_KEEP_CAPACITY);
    let mut rate = cfg
        .security
        .enable_packet_rate_limit
        .then(|| PacketRateLimiter::new(cfg.security.max_packets_per_second));

    // Runs while packets gather (`OUT_GATHER`). The queue is not polled then,
    // so the game thread's sends wake nobody.
    let gather = tokio::time::sleep(Duration::ZERO);
    tokio::pin!(gather);
    let mut gathering = false;

    loop {
        tokio::select! {
            () = &mut gather, if gathering => gathering = false,
            frame = frames.next(stream, MAX_PAYLOAD) => {
                match frame {
                    Ok(Some(payload)) => {
                        // Counted before the rate limiter: this is "what
                        // arrived on the wire", not "what a handler saw" —
                        // `game_loop::net::packets_handled` is that number.
                        note_inbound_frame(&stats, payload.len());
                        // Charged before decryption: the cost this bounds is
                        // the work the frame is about to create, and a frame
                        // that fails to decode has already consumed a read.
                        if let Some(rate) = rate.as_mut()
                            && rate.is_over_limit(Instant::now())
                        {
                            warn!(
                                "GameServer: client {client_id} ({addr}) exceeded \
                                 {} packets/s — closing.",
                                cfg.security.max_packets_per_second
                            );
                            break Ok(());
                        }
                        let mut body = payload;
                        client.decrypt(&mut body);
                        if body.is_empty() {
                            continue;
                        }
                        match on_packet(&mut client, stream, &stats, net_tx, cfg, &in_flight, body).await {
                            Ok(true) => {}
                            Ok(false) => break Ok(()), // clean close requested by a handler
                            Err(e) => break Err(e),
                        }
                    }
                    Ok(None) => break Ok(()),          // clean EOF
                    Err(e) => break Err(e),            // framing/IO error
                }
            }
            out = out_rx.recv(), if !gathering => {
                match out {
                    Some(first) => {
                        queue.note_dequeued(first.len());
                        // Coalesce every packet already queued into one write.
                        // A game tick hands this task a burst (CharInfo +
                        // StatusUpdate + MoveToLocation + …), and with
                        // TCP_NODELAY each `write_frame` would be its own
                        // syscall and its own TCP segment. Draining with
                        // `try_recv` costs nothing when only one is waiting.
                        //
                        // Encryption stays strictly in queue order: the cipher
                        // rolls its key forward by the bytes processed, so the
                        // client's decrypt only lines up if we encrypt each
                        // body in the order it was sent.
                        out_batch.clear();
                        let mut body = first;
                        let mut batched: u64 = 0;
                        loop {
                            if append_packet(&mut client, &mut out_batch, &body) {
                                batched += 1;
                            }
                            // Bound the buffer so a pathological burst can't
                            // grow it without limit — flush and come back.
                            if out_batch.len() >= OUT_BATCH_SOFT_LIMIT {
                                break;
                            }
                            match out_rx.try_recv() {
                                Ok(next) => {
                                    queue.note_dequeued(next.len());
                                    body = next;
                                }
                                Err(_) => break,
                            }
                        }
                        if batched == 0 {
                            continue; // nothing but packets that do not fit
                        }
                        if let Err(e) = stream.write_all(&out_batch).await {
                            break Err(e);
                        }
                        if let Err(e) = stream.flush().await {
                            break Err(e);
                        }
                        // One add per socket write, not per packet: `batched`
                        // packets rode this one write_all.
                        note_outbound_batch(&stats, batched, out_batch.len());
                        // A batch cut short by the soft limit goes on at once.
                        if out_batch.len() < OUT_BATCH_SOFT_LIMIT {
                            gather.as_mut().reset(tokio::time::Instant::now() + OUT_GATHER);
                            gathering = true;
                        }
                        // Keep the steady-state buffer small: only a burst
                        // should hold a large allocation, and only until the
                        // next one.
                        if out_batch.capacity() > OUT_BATCH_KEEP_CAPACITY {
                            out_batch = Vec::with_capacity(OUT_BATCH_KEEP_CAPACITY);
                        }
                    }
                    None => break Ok(()),              // all senders dropped
                }
            }
        }
    }
}

/// Encrypts and frames one packet onto the end of `batch`.
///
/// The packet arrives as shared, immutable `Bytes` (one broadcast, many
/// recipients), so it is copied into the batch and encrypted *there* — the
/// cipher needs a mutable buffer, and this is the one copy that has to exist.
/// It happens on a tokio worker, rather than on the game thread.
///
/// A body too long for the 16-bit length is logged and left out, and returns
/// `false`. That is decided before the cipher sees it: its key rolls forward
/// with every byte, and the client would misread every later packet.
fn append_packet(client: &mut GameClient, batch: &mut Vec<u8>, body: &[u8]) -> bool {
    let Ok(total) = u16::try_from(body.len() + HEADER_SIZE) else {
        warn!(
            "GameServer: a packet of {} bytes (opcode {:02X?}) for client {} is too long, not sent.",
            body.len(),
            &body[..3],
            client.client_id
        );
        return false;
    };
    batch.extend_from_slice(&total.to_le_bytes());
    let body_at = batch.len();
    batch.extend_from_slice(body);
    client.encrypt(&mut batch[body_at..]);
    true
}

/// Dispatch one decrypted packet body (opcode + payload). Returns `Ok(false)`
/// when the connection should close. Mirrors `GamePacketHandler` for the
/// transport handshake; everything else is forwarded to the game thread.
async fn on_packet<W: AsyncWrite + Unpin>(
    client: &mut GameClient,
    write: &mut W,
    stats: &ConnectionStats,
    net_tx: &NetEventTx,
    cfg: &NetworkConfig,
    in_flight: &Arc<tokio::sync::Semaphore>,
    body: Vec<u8>,
) -> std::io::Result<bool> {
    let opcode = body[0];
    match (client.state, opcode) {
        // Port of clientpackets/ProtocolVersion.runImpl (never encrypted).
        (ConnectionState::Connected, cop::PROTOCOL_VERSION) => {
            let pv = ProtocolVersion::read(&body[1..]);
            if pv.version == -2 {
                // Ping attempt from the new C2 client — just disconnect.
                return Ok(false);
            }
            if !cfg.protocol_list.contains(&pv.version) {
                warn!(
                    "Wrong protocol version {} from client {}",
                    pv.version, client.client_id
                );
                // `LOGGER_ACCOUNTING.warning("Wrong protocol version " + …)`.
                commons::audit::record(
                    commons::audit::Category::Accounting,
                    serde_json::json!({
                        "event": "wrong_protocol",
                        "version": pv.version,
                        "client_id": client.client_id,
                    }),
                );
                client.protocol_ok = false;
                let key = client.enable_crypt();
                send(
                    client,
                    write,
                    stats,
                    key_packet(
                        key8(&key),
                        0,
                        cfg.packet_encryption,
                        cfg.server_id,
                        cfg.is_classic,
                    ),
                )
                .await?;
                return Ok(false); // Java: close(KeyPacket) → disconnect
            }
            client.protocol_version = pv.version;
            client.protocol_ok = true;
            // `client.setProtocolVersion(_version)`: the game thread's copy,
            // read by `//editchar` and the client monitor.
            if net_tx
                .send(NetEvent::ProtocolVersion {
                    client_id: client.client_id,
                    version: pv.version,
                })
                .is_err()
            {
                return Ok(false);
            }
            let key = client.enable_crypt();
            send(
                client,
                write,
                stats,
                key_packet(
                    key8(&key),
                    1,
                    cfg.packet_encryption,
                    cfg.server_id,
                    cfg.is_classic,
                ),
            )
            .await?;
            info!(
                "Client {} accepted protocol {}.",
                client.client_id, pv.version
            );
            Ok(true)
        }
        // Before an accepted `ProtocolVersion` only `AuthLogin` and
        // `ProtocolVersion` are valid (`ConnectionState.CONNECTED`), and
        // `AuthLogin` refuses a client whose protocol is not ok with
        // `closeNow()`. Anything else is not handled (`GamePacketHandler`
        // returns null).
        _ if !client.protocol_ok => Ok(opcode != cop::AUTH_LOGIN),
        // Past the handshake: hand the decrypted body to the game thread.
        _ => {
            // Waits when `MAX_PACKETS_IN_FLIGHT` packets are already queued —
            // which stops this task reading the socket, so the client is
            // backpressured by TCP instead of growing the game thread's
            // queue. The permit rides the event; the game thread releases it
            // by dropping the handled event.
            let permit = in_flight
                .clone()
                .acquire_owned()
                .await
                .expect("the in-flight semaphore is never closed");
            // A closed channel means the game thread is gone: stop reading.
            Ok(net_tx
                .send(NetEvent::Received {
                    client_id: client.client_id,
                    data: body,
                    permit,
                })
                .is_ok())
        }
    }
}

/// Encrypt (first call = pass-through) and frame one packet body.
async fn send<W: AsyncWrite + Unpin>(
    client: &mut GameClient,
    write: &mut W,
    stats: &ConnectionStats,
    mut body: Vec<u8>,
) -> std::io::Result<()> {
    client.encrypt(&mut body);
    write_frame(write, &body).await?;
    // The KeyPacket path — written here, not through the outbound arm's
    // batch, so it is counted here too.
    note_outbound_batch(stats, 1, body.len() + HEADER_SIZE);
    Ok(())
}

fn key8(key: &[u8; 16]) -> &[u8; 8] {
    key[..8].try_into().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, last])
    }

    fn cfg() -> SecurityConfig {
        SecurityConfig::default()
    }

    /// A first connection from an unseen address is always allowed, whatever
    /// the rules say — there is nothing to compare it against.
    #[test]
    fn the_first_connection_from_an_address_is_allowed() {
        let mut per_ip = FxHashMap::default();
        let t = Instant::now();
        assert!(!refuse_connection(&mut per_ip, ip(1), &cfg(), t));
        assert_eq!(per_ip[&ip(1)].connection_number, 1);
    }

    /// `FastConnectionTime`: two connections closer together than 350 ms are
    /// refused outright, and the refusal does not leak a connection slot.
    #[test]
    fn a_second_connection_within_the_fast_window_is_refused() {
        let mut per_ip = FxHashMap::default();
        let t = Instant::now();
        assert!(!refuse_connection(&mut per_ip, ip(1), &cfg(), t));
        assert!(refuse_connection(
            &mut per_ip,
            ip(1),
            &cfg(),
            t + Duration::from_millis(100)
        ));
        assert_eq!(
            per_ip[&ip(1)].connection_number,
            1,
            "a refused attempt must not count as a live connection"
        );
        // Past the window it is allowed again.
        assert!(!refuse_connection(
            &mut per_ip,
            ip(1),
            &cfg(),
            t + Duration::from_millis(1_000)
        ));
        assert_eq!(per_ip[&ip(1)].connection_number, 2);
    }

    /// `MaxConnectionsPerIP` is the hard ceiling: even perfectly paced
    /// connections stop at the cap.
    #[test]
    fn the_per_ip_ceiling_holds_however_slowly_they_arrive() {
        let mut per_ip = FxHashMap::default();
        let cfg = cfg();
        let mut t = Instant::now();
        for i in 0..cfg.max_connections_per_ip {
            assert!(
                !refuse_connection(&mut per_ip, ip(1), &cfg, t),
                "connection {i} is under the cap"
            );
            t += Duration::from_secs(10);
        }
        assert!(
            refuse_connection(&mut per_ip, ip(1), &cfg, t),
            "the 51st live connection is refused"
        );
    }

    /// `FastConnectionLimit` + `NormalConnectionTime`: past 15 live
    /// connections, an address must also slow down to one per 700 ms.
    #[test]
    fn past_the_fast_limit_the_pace_requirement_tightens() {
        let mut per_ip = FxHashMap::default();
        let cfg = cfg();
        let mut t = Instant::now();
        // Build up to exactly the fast limit, paced past the *fast* window
        // (350 ms) but inside the *normal* one (700 ms).
        for _ in 0..cfg.fast_connection_limit {
            assert!(!refuse_connection(&mut per_ip, ip(2), &cfg, t));
            t += Duration::from_millis(400);
        }
        assert!(
            refuse_connection(&mut per_ip, ip(2), &cfg, t),
            "over the fast limit, 400 ms apart is no longer fast enough"
        );
        assert!(
            !refuse_connection(&mut per_ip, ip(2), &cfg, t + Duration::from_millis(800)),
            "…but 800 ms apart is"
        );
    }

    /// Addresses are independent — one flooder must not lock anyone else out.
    #[test]
    fn addresses_do_not_share_a_budget() {
        let mut per_ip = FxHashMap::default();
        let t = Instant::now();
        assert!(!refuse_connection(&mut per_ip, ip(1), &cfg(), t));
        assert!(refuse_connection(&mut per_ip, ip(1), &cfg(), t));
        assert!(
            !refuse_connection(&mut per_ip, ip(2), &cfg(), t),
            "a different address is unaffected"
        );
    }

    /// A connection served by [`handle`]: the client's end of the socket, the
    /// game thread's sender and the events that reach the game thread.
    async fn served_connection() -> (
        tokio::net::TcpStream,
        crate::OutboundTx,
        std::sync::mpsc::Receiver<NetEvent>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("address");
        let client = tokio::net::TcpStream::connect(addr).await.expect("connect");
        let (stream, peer) = listener.accept().await.expect("accept");
        let (event_tx, events) = std::sync::mpsc::channel();
        let net_tx = NetEventTx(Arc::new(move |event| {
            event_tx
                .send(event)
                .map_err(|_| std::sync::mpsc::SendError(()))
        }));
        let cfg = Arc::new(NetworkConfig {
            tls: tls::ServerKey::generate().acceptor(),
            packet_encryption: false,
            protocol_list: vec![],
            server_id: 1,
            is_classic: false,
            security: cfg(),
            drop_packets: true,
            drop_packet_threshold: 2500,
        });
        tokio::spawn(handle(stream, peer, 1, net_tx, cfg));
        for _ in 0..1000 {
            if let Ok(NetEvent::Connected { out, .. }) = events.try_recv() {
                return (client, out, events);
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        panic!("the connection was never announced");
    }

    fn disconnected(events: &std::sync::mpsc::Receiver<NetEvent>) -> bool {
        events
            .try_iter()
            .any(|event| matches!(event, NetEvent::Disconnected { .. }))
    }

    /// About one MiB, in packets as large as they get.
    const ROUND: usize = 16;
    const LARGE_BODY: usize = 60_000;

    /// A client that stops reading is closed, and the game thread is told, even
    /// though the task sits in a socket write that never ends.
    #[tokio::test]
    async fn a_client_that_stops_reading_is_closed() {
        let (_client, out, events) = served_connection().await;
        let body = bytes::Bytes::from(vec![7; LARGE_BODY]);
        // Far more than the queue limit and any socket buffers together.
        for _ in 0..64 {
            for _ in 0..ROUND {
                out.send(body.clone());
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
            if disconnected(&events) {
                return;
            }
        }
        panic!("still connected with 60 MB unread");
    }

    /// One that reads stays, though it is sent several times the limit.
    #[tokio::test]
    async fn a_client_that_reads_is_never_closed() {
        use tokio::io::AsyncReadExt;

        let (mut client, out, events) = served_connection().await;
        let body = bytes::Bytes::from(vec![7; LARGE_BODY]);
        let mut received = vec![0; ROUND * (LARGE_BODY + HEADER_SIZE)];
        for _ in 0..3 * crate::MAX_QUEUED_BYTES / received.len() {
            for _ in 0..ROUND {
                out.send(body.clone());
            }
            tokio::time::timeout(Duration::from_secs(10), client.read_exact(&mut received))
                .await
                .expect("the packets arrive")
                .expect("the socket is open");
        }
        assert!(!disconnected(&events));
    }

    /// The longest packet a frame holds still goes out. One byte more is left
    /// out whole, and the cipher has not moved: the packets around it encrypt
    /// as if it had never been sent.
    #[test]
    fn a_packet_too_long_for_a_frame_is_left_out() {
        use commons::network::MAX_FRAME_PAYLOAD;

        let mut client = GameClient::new(1, true);
        let mut expected = crate::cipher::Encryption::new();
        expected.set_key(&client.enable_crypt());
        let mut frame = |body: &[u8]| {
            let mut body = body.to_vec();
            expected.encrypt(&mut body);
            let mut framed = Vec::new();
            commons::network::frame_into(&mut framed, &body).unwrap();
            framed
        };

        let longest = vec![9; MAX_FRAME_PAYLOAD];
        let mut batch = Vec::new();
        assert!(append_packet(&mut client, &mut batch, &[1, 2, 3]));
        assert!(!append_packet(
            &mut client,
            &mut batch,
            &vec![9; MAX_FRAME_PAYLOAD + 1]
        ));
        assert!(append_packet(&mut client, &mut batch, &longest));
        assert!(append_packet(&mut client, &mut batch, &[4, 5, 6]));

        let want = [frame(&[1, 2, 3]), frame(&longest), frame(&[4, 5, 6])].concat();
        assert!(batch == want, "the frames differ");
    }

    /// The packet limiter counts within a one-second window and resets after.
    #[test]
    fn the_packet_rate_limiter_trips_only_over_the_limit() {
        let mut rl = PacketRateLimiter::new(3);
        let t = rl.window_start;
        assert!(!rl.is_over_limit(t));
        assert!(!rl.is_over_limit(t));
        assert!(!rl.is_over_limit(t), "the third is still at the limit");
        assert!(rl.is_over_limit(t), "the fourth is over");
        assert!(
            !rl.is_over_limit(t + Duration::from_secs(1)),
            "a new window starts clean"
        );
    }
}
