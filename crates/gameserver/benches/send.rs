//! What sending costs: the CPU time that a crowd's packets take between the
//! game thread's `send` and the sockets.
//!
//! The real accept loop and connection tasks serve loopback clients, which
//! live in a child process so that their reading is not counted. A thread in
//! the game thread's place hands out the packets of `benches/mass_pvp.rs`: the
//! same number and size per client and tick, each buffer shared by its
//! recipients. Two timings:
//!
//! - **spread**: about half the packets go out one by one through the tick, as
//!   the players' orders arrive and are handled; the rest at the boundary.
//!   This is what the server does.
//! - **grouped**: the whole tick's packets go out at once.
//!
//! Loopback TCP is not a network card: read the figures as proportions.
//!
//! Run: `cargo bench -p gameserver --bench send`. It needs two open files per
//! client; raise `ulimit -n` if connecting fails.
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use commons::monitor::process::cpu_micros;
use commons::network::traffic::packets_out;
use network::connection::{NetworkConfig, accept_loop};
use network::{NetEvent, NetEventTx, OutboundTx};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const TICK: Duration = Duration::from_millis(100);
const WARM_UP: u32 = 5;
const MEASURED: u32 = 30;
/// Mean packet body in the crowd.
const BODY: usize = 29;
const PROTOCOL: i32 = 1;

#[derive(Clone, Copy)]
struct Case {
    clients: usize,
    /// Packets to each client in a tick, by themselves and at the boundary.
    alone: u32,
    together: u32,
    encrypted: bool,
}

fn case(clients: usize, spread: bool, encrypted: bool) -> Case {
    // `mass_pvp`: 160, 457 and 745 packets a second to each player.
    let packets = (clients as u32 * 15).div_ceil(100);
    let alone = if spread { packets / 2 } else { 0 };
    Case {
        clients,
        alone,
        together: packets - alone,
        encrypted,
    }
}

/// The child: connect, say hello, then read and forget until the server closes.
async fn clients(port: u16, server_key: &str, count: usize) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tasks = Vec::new();
    for _ in 0..count {
        let mut socket = fake_client::tls::connect(("127.0.0.1", port), server_key)
            .await
            .expect("connect");
        let mut hello = vec![7, 0, 0x0E];
        hello.extend_from_slice(&PROTOCOL.to_le_bytes());
        socket.write_all(&hello).await.expect("hello");
        tasks.push(tokio::spawn(async move {
            let mut buf = vec![0u8; 16 * 1024];
            while socket.read(&mut buf).await.is_ok_and(|n| n > 0) {}
        }));
    }
    for task in tasks {
        let _ = task.await;
    }
}

struct Cost {
    /// CPU of the whole process and time inside `send`, per tick.
    cpu: Duration,
    sending: Duration,
}

fn run(case: Case) -> Cost {
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let (net_tx, net_rx) = std::sync::mpsc::channel();
    let key = commons::tls::ServerKey::generate();
    let cfg = Arc::new(NetworkConfig {
        tls: key.acceptor(),
        packet_encryption: case.encrypted,
        protocol_list: vec![PROTOCOL],
        server_id: 1,
        is_classic: false,
        security: data::config::SecurityConfig {
            enable_connection_flood_protection: false,
            ..Default::default()
        },
        drop_packets: false,
        drop_packet_threshold: 0,
    });
    let net_tx = NetEventTx(Arc::new(move |event| {
        net_tx
            .send(event)
            .map_err(|_| std::sync::mpsc::SendError(()))
    }));
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .expect("bind");
    let port = listener.local_addr().expect("address").port();
    runtime.spawn(accept_loop(listener, net_tx, cfg, None));
    let mut child = std::process::Command::new(std::env::current_exe().expect("own path"))
        .args(["--clients", &port.to_string(), &key.fingerprint()])
        .arg(case.clients.to_string())
        .spawn()
        .expect("client process");

    let mut outs: Vec<OutboundTx> = Vec::new();
    let mut ready = 0;
    while ready < case.clients {
        match net_rx
            .recv_timeout(Duration::from_secs(20))
            .expect("every client connects")
        {
            NetEvent::Connected { out, .. } => outs.push(out),
            NetEvent::ProtocolVersion { .. } => ready += 1,
            _ => {}
        }
    }
    std::thread::sleep(TICK);

    let send_all = |n: u32| {
        let start = Instant::now();
        for _ in 0..n {
            let packet = bytes::Bytes::from(vec![0x2F; BODY]);
            for out in &outs {
                out.send(packet.clone());
            }
        }
        start.elapsed()
    };
    let (mut cpu, mut sent_before) = (0, 0);
    let mut sending = Duration::ZERO;
    let begin = Instant::now();
    for tick in 0..WARM_UP + MEASURED {
        if tick == WARM_UP {
            cpu = cpu_micros();
            sent_before = packets_out().get();
            sending = Duration::ZERO;
        }
        let tick_start = begin + TICK * tick;
        for i in 0..case.alone {
            let due = tick_start + TICK * i / case.alone;
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            sending += send_all(1);
        }
        let boundary = tick_start + TICK;
        std::thread::sleep(boundary.saturating_duration_since(Instant::now()));
        sending += send_all(case.together);
    }
    // Let the last boundary's packets out.
    std::thread::sleep(TICK);
    let cpu = Duration::from_micros(cpu_micros() - cpu);
    let expected = u64::from((case.alone + case.together) * MEASURED) * case.clients as u64;
    let written = packets_out().get() - sent_before;
    assert!(
        written.abs_diff(expected) <= expected / 20,
        "{written} packets written of {expected}: the machine cannot keep up"
    );

    drop(outs);
    runtime.shutdown_timeout(Duration::from_secs(2));
    let _ = child.wait();
    Cost {
        cpu: cpu / MEASURED,
        sending: sending / MEASURED,
    }
}

/// The cipher by itself, for a packet of the crowd's mean size.
fn cipher() -> Duration {
    const PACKETS: u32 = 2_000_000;
    let mut cipher = network::cipher::Encryption::new();
    cipher.set_key(&network::cipher::Encryption::key_from_random(&[7; 8]));
    let mut body = [0x2F; BODY];
    cipher.encrypt(&mut body); // the first call only switches it on
    let start = Instant::now();
    for _ in 0..PACKETS {
        cipher.encrypt(std::hint::black_box(&mut body));
    }
    start.elapsed() / PACKETS
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(at) = args.iter().position(|a| a == "--clients") {
        let port = args[at + 1].parse().expect("port");
        let count = args[at + 3].parse().expect("count");
        tokio::runtime::Runtime::new()
            .expect("runtime")
            .block_on(clients(port, &args[at + 2], count));
        return;
    }
    println!("cipher alone: {:?} for a {BODY}-byte packet", cipher());
    println!("clients  timing   cipher  packets/tick  CPU ms/tick  cores  in send() ms/tick");
    for case in [
        case(100, true, true),
        case(300, true, true),
        case(500, true, true),
        case(500, true, false),
        case(500, false, true),
        case(500, false, false),
    ] {
        let cost = run(case);
        println!(
            "{:>7}  {:<7}  {:<6}  {:>12}  {:>11.1}  {:>5.2}  {:>17.2}",
            case.clients,
            if case.alone > 0 { "spread" } else { "grouped" },
            if case.encrypted { "on" } else { "off" },
            (case.alone + case.together) as usize * case.clients,
            cost.cpu.as_secs_f64() * 1e3,
            cost.cpu.as_secs_f64() / TICK.as_secs_f64(),
            cost.sending.as_secs_f64() * 1e3,
        );
        std::io::stdout().flush().ok();
    }
}
