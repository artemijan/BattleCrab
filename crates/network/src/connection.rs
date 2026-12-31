use rustc_hash::FxHashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use commons::monitor::clients::ConnectionStats;
use commons::network::traffic::note_inbound_frame;
use commons::network::{FrameReader, HEADER_SIZE, write_frame};
use commons::number::ToNumber;
use commons::tls::{self, TlsAcceptor};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tracing::{debug, info, warn};

use data::config::SecurityConfig;

use super::client_packets::opcodes as cop;
use super::client_packets::session::ProtocolVersion;
use super::server_packets::key_packet;
use super::{ConnectionState, NetEvent, NetEventTx, note_connection_opened, note_outbound_batch};

const MAX_PAYLOAD: usize = u16::MAX as usize;

const OUT_BATCH_SOFT_LIMIT: usize = 32 * 1024;

const OUT_BATCH_KEEP_CAPACITY: usize = 8 * 1024;

/// After a write, packets gather this long: in a crowd each would otherwise
/// cost a wakeup and a socket write. A lone packet still goes out at once.
const OUT_GATHER: Duration = Duration::from_millis(10);

const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

pub struct NetworkConfig {
    pub tls: TlsAcceptor,
    pub protocol_list: Vec<i32>,
    pub server_id: i32,
    pub is_classic: bool,
    pub security: SecurityConfig,
    pub drop_packets: bool,
    pub drop_packet_threshold: usize,
}

/// Inbound packets one connection may have queued at the game thread before its
/// socket stops being read, so a stall cannot grow the backlog.
const MAX_PACKETS_IN_FLIGHT: usize = 256;

struct ForeignConnection {
    connection_number: i32,
    last_connection: Instant,
    is_flooding: bool,
}

/// The per-address table is owned by this task alone and closes are reported
/// over a channel: do not add a lock. `bans` of `None` skips the IP ban check.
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
                        continue;
                    }
                    let client_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                    let net_tx = net_tx.clone();
                    let cfg = cfg.clone();
                    let closed_tx = closed_tx.clone();
                    let bans = bans.clone();
                    tokio::spawn(async move {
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

/// A database error lets the client through.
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
        && since_last < Duration::from_millis(cfg.normal_connection_time.to_u64());
    let too_fast = since_last < Duration::from_millis(cfg.fast_connection_time.to_u64());
    let too_many = entry.connection_number > cfg.max_connections_per_ip;

    if too_many_too_fast || too_fast || too_many {
        // A refused attempt also sets `last_connection`, so a hammering client
        // keeps pushing its own window out.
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

/// A one-second window. Over the limit the connection closes: dropping packets
/// instead would desync the client.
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

    fn is_over_limit(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window_start) >= Duration::from_secs(1) {
            self.window_start = now;
            self.count = 0;
        }
        self.count += 1;
        self.count > self.max_per_second
    }
}

struct Outbound {
    rx: super::OutboundRx,
    queue: Arc<super::OutboundQueue>,
    stats: Arc<ConnectionStats>,
}

async fn handle<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    addr: SocketAddr,
    client_id: u32,
    net_tx: NetEventTx,
    cfg: Arc<NetworkConfig>,
) -> std::io::Result<()> {
    let (out_tx, rx) = tokio::sync::mpsc::unbounded_channel::<bytes::Bytes>();
    let out = super::OutboundTx::new(out_tx, cfg.drop_packets, cfg.drop_packet_threshold);
    let queue = out.queue_handle();
    let outbound = Outbound {
        rx,
        queue: queue.clone(),
        stats: out.stats_handle(),
    };
    if net_tx
        .send(NetEvent::Connected {
            client_id,
            out,
            addr,
        })
        .is_err()
    {
        return Ok(());
    }

    // A client that stops reading leaves `serve` waiting inside a socket write,
    // so the overflow is watched from outside and cancels it.
    let result = tokio::select! {
        result = serve(&mut stream, addr, client_id, &net_tx, &cfg, outbound) => {
            // Shuts TLS down properly, so that the client can tell the end from
            // a cut line.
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

struct Transport {
    client_id: u32,
    state: ConnectionState,
    protocol_ok: bool,
}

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
    let in_flight = Arc::new(tokio::sync::Semaphore::new(MAX_PACKETS_IN_FLIGHT));

    let mut client = Transport {
        client_id,
        state: ConnectionState::Connected,
        protocol_ok: false,
    };
    let mut frames = FrameReader::default();
    let mut out_batch: Vec<u8> = Vec::with_capacity(OUT_BATCH_KEEP_CAPACITY);
    let mut rate = cfg
        .security
        .enable_packet_rate_limit
        .then(|| PacketRateLimiter::new(cfg.security.max_packets_per_second));

    let gather = tokio::time::sleep(Duration::ZERO);
    tokio::pin!(gather);
    let mut gathering = false;

    loop {
        tokio::select! {
            () = &mut gather, if gathering => gathering = false,
            frame = frames.next(stream, MAX_PAYLOAD) => {
                match frame {
                    Ok(Some(payload)) => {
                        note_inbound_frame(&stats, payload.len());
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
                        if payload.is_empty() {
                            continue;
                        }
                        match on_packet(&mut client, stream, &stats, net_tx, cfg, &in_flight, payload).await {
                            Ok(true) => {}
                            Ok(false) => break Ok(()),
                            Err(e) => break Err(e),
                        }
                    }
                    Ok(None) => break Ok(()),
                    Err(e) => break Err(e),
                }
            }
            out = out_rx.recv(), if !gathering => {
                match out {
                    Some(first) => {
                        queue.note_dequeued(first.len());
                        out_batch.clear();
                        let mut body = first;
                        let mut batched: u64 = 0;
                        loop {
                            if append_packet(client_id, &mut out_batch, &body) {
                                batched += 1;
                            }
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
                            continue;
                        }
                        if let Err(e) = stream.write_all(&out_batch).await {
                            break Err(e);
                        }
                        if let Err(e) = stream.flush().await {
                            break Err(e);
                        }
                        note_outbound_batch(&stats, batched, out_batch.len());
                        if out_batch.len() < OUT_BATCH_SOFT_LIMIT {
                            gather.as_mut().reset(tokio::time::Instant::now() + OUT_GATHER);
                            gathering = true;
                        }
                        if out_batch.capacity() > OUT_BATCH_KEEP_CAPACITY {
                            out_batch = Vec::with_capacity(OUT_BATCH_KEEP_CAPACITY);
                        }
                    }
                    None => break Ok(()),
                }
            }
        }
    }
}

/// `false` for a body too long for the 16-bit length; it is logged and left
/// out.
fn append_packet(client_id: u32, batch: &mut Vec<u8>, body: &[u8]) -> bool {
    let Ok(total) = u16::try_from(body.len() + HEADER_SIZE) else {
        warn!(
            "GameServer: a packet of {} bytes (opcode {:02X?}) for client {client_id} is too long, not sent.",
            body.len(),
            &body[..3],
        );
        return false;
    };
    batch.extend_from_slice(&total.to_le_bytes());
    batch.extend_from_slice(body);
    true
}

async fn on_packet<W: AsyncWrite + Unpin>(
    client: &mut Transport,
    write: &mut W,
    stats: &ConnectionStats,
    net_tx: &NetEventTx,
    cfg: &NetworkConfig,
    in_flight: &Arc<tokio::sync::Semaphore>,
    body: Vec<u8>,
) -> std::io::Result<bool> {
    let opcode = body[0];
    match (client.state, opcode) {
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
                commons::audit::record(
                    commons::audit::Category::Accounting,
                    serde_json::json!({
                        "event": "wrong_protocol",
                        "version": pv.version,
                        "client_id": client.client_id,
                    }),
                );
                client.protocol_ok = false;
                let refusal = key_packet(0, cfg.server_id, cfg.is_classic);
                send(write, stats, &refusal).await?;
                return Ok(false);
            }
            client.protocol_ok = true;
            if net_tx
                .send(NetEvent::ProtocolVersion {
                    client_id: client.client_id,
                    version: pv.version,
                })
                .is_err()
            {
                return Ok(false);
            }
            let accepted = key_packet(1, cfg.server_id, cfg.is_classic);
            send(write, stats, &accepted).await?;
            info!(
                "Client {} accepted protocol {}.",
                client.client_id, pv.version
            );
            Ok(true)
        }
        // Before an accepted `ProtocolVersion`, `AuthLogin` closes the
        // connection and other packets are ignored.
        _ if !client.protocol_ok => Ok(opcode != cop::AUTH_LOGIN),
        _ => {
            // Waits while `MAX_PACKETS_IN_FLIGHT` packets are queued, so TCP
            // pushes back on the client. The game thread releases the permit by
            // dropping the event.
            let permit = in_flight
                .clone()
                .acquire_owned()
                .await
                .expect("the in-flight semaphore is never closed");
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

async fn send<W: AsyncWrite + Unpin>(
    write: &mut W,
    stats: &ConnectionStats,
    body: &[u8],
) -> std::io::Result<()> {
    write_frame(write, body).await?;
    note_outbound_batch(stats, 1, body.len() + HEADER_SIZE);
    Ok(())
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

    #[test]
    fn the_first_connection_from_an_address_is_allowed() {
        let mut per_ip = FxHashMap::default();
        let t = Instant::now();
        assert!(!refuse_connection(&mut per_ip, ip(1), &cfg(), t));
        assert_eq!(per_ip[&ip(1)].connection_number, 1);
    }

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
        assert!(!refuse_connection(
            &mut per_ip,
            ip(1),
            &cfg(),
            t + Duration::from_millis(1_000)
        ));
        assert_eq!(per_ip[&ip(1)].connection_number, 2);
    }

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

    #[test]
    fn past_the_fast_limit_the_pace_requirement_tightens() {
        let mut per_ip = FxHashMap::default();
        let cfg = cfg();
        let mut t = Instant::now();
        // Paced past the 350 ms fast window but inside the 700 ms normal one.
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

    #[tokio::test]
    async fn a_client_that_stops_reading_is_closed() {
        let (_client, out, events) = served_connection().await;
        let body = bytes::Bytes::from(vec![7; LARGE_BODY]);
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

    #[test]
    fn a_packet_too_long_for_a_frame_is_left_out() {
        use commons::network::MAX_FRAME_PAYLOAD;

        let longest = vec![9; MAX_FRAME_PAYLOAD];
        let mut batch = Vec::new();
        assert!(append_packet(1, &mut batch, &[1, 2, 3]));
        assert!(!append_packet(
            1,
            &mut batch,
            &vec![9; MAX_FRAME_PAYLOAD + 1]
        ));
        assert!(append_packet(1, &mut batch, &longest));
        assert!(append_packet(1, &mut batch, &[4, 5, 6]));

        let mut want = Vec::new();
        for body in [&[1, 2, 3][..], &longest, &[4, 5, 6]] {
            commons::network::frame_into(&mut want, body).unwrap();
        }
        assert!(batch == want, "the frames differ");
    }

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
