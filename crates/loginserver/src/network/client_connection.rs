//! Per-client connection task: the LoginClient lifecycle
//! (`LoginClient.java` + `ReadHandler` dispatch + `LoginClientPackets` state
//! checks), sequential per connection. Kicks (account-in-use) arrive over a
//! channel the read loop selects on.

use std::sync::Arc;
use std::time::Duration;

use commons::crypt::ScrambledKeyPair;
use commons::network::{FrameReader, PacketReader};
use commons::tls::{self, ServerStream};
use commons::util::rnd;
use tokio::io::{AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tracing::{debug, info};

use crate::context::LoginContext;
use crate::controller::AuthOutcome;
use crate::enums::{AccountKickedReason, ConnectionState, LoginFailReason, PlayFailReason};
use crate::network::encryption::LoginEncryption;
use crate::network::server_packets;
use crate::send::{SEND_TIMEOUT, write_frame_within};
use crate::session::SessionKey;
use commons::network::traffic::note_inbound_frame;

type Writer = WriteHalf<ServerStream>;

/// `LoginController.LOGIN_TIMEOUT` — 5 minutes.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// The longest packet a client may send. A login, the longest there is, takes
/// about 300 bytes. Not in Java, whose clients may send 64 KB.
const MAX_PAYLOAD: usize = 1024;
/// How many packets a client may send at once, and how long one more takes to
/// earn. Logging in and choosing a server takes five.
const PACKET_BURST: u32 = 20;
const PACKET_REFILL: Duration = Duration::from_millis(500);

/// What is left of a connection's packets. Not in Java, where one connection
/// can keep the server answering for as long as it likes.
struct PacketBudget {
    left: u32,
    refilled_at: tokio::time::Instant,
}

impl PacketBudget {
    fn new(now: tokio::time::Instant) -> Self {
        Self {
            left: PACKET_BURST,
            refilled_at: now,
        }
    }

    /// Takes one packet off. `false` when there is none left.
    fn take(&mut self, now: tokio::time::Instant) -> bool {
        while self.left < PACKET_BURST && now >= self.refilled_at + PACKET_REFILL {
            self.left += 1;
            self.refilled_at += PACKET_REFILL;
        }
        if self.left == PACKET_BURST {
            self.refilled_at = now; // a full budget earns nothing
        }
        let allowed = self.left > 0;
        self.left = self.left.saturating_sub(1);
        allowed
    }
}

pub struct ClientSession {
    pub session_id: i32,
    pub keypair: Arc<ScrambledKeyPair>,
    pub blowfish_key: [u8; 16],
    pub state: ConnectionState,
    pub ip: String,
    pub account: Option<String>,
    pub session_key: Option<SessionKey>,
    pub access_level: i32,
    pub last_server: i32,
    pub joined_gs: bool,
    /// This connection's slot in the `sessions_*` stage gauges.
    pub stage: crate::metrics::LoginStage,
    /// This connection's row in the dashboard's client list.
    pub conn: crate::clients::Conn,
}

async fn handle(ctx: Arc<LoginContext>, stream: TcpStream, ip: String) {
    let stream = match tls::accept(&ctx.tls, stream).await {
        Ok(stream) => stream,
        Err(e) => {
            debug!("{ip} did not get through the TLS handshake: {e}");
            return;
        }
    };
    // Listed for the dashboard (`docs/MONITORING.md` §10) until this returns.
    let addr = stream
        .get_ref()
        .0
        .peer_addr()
        .unwrap_or_else(|_| std::net::SocketAddr::from(([0, 0, 0, 0], 0)));
    let registration = crate::clients::Registration::new(addr);
    let conn = registration.conn();
    let (read, mut write) = tokio::io::split(stream);
    registration
        .scope(serve(ctx, read, &mut write, ip, conn))
        .await;
    // Says goodbye, so that the client can tell the end from a cut line.
    let _ = tokio::time::timeout(SEND_TIMEOUT, write.shutdown()).await;
}

async fn serve(
    ctx: Arc<LoginContext>,
    mut read: ReadHalf<ServerStream>,
    write: &mut Writer,
    ip: String,
    conn: crate::clients::Conn,
) {
    let mut session = ClientSession {
        session_id: rnd::next_int(),
        keypair: ctx.random_keypair(),
        blowfish_key: ctx.random_blowfish_key(),
        state: ConnectionState::Connected,
        ip,
        account: None,
        session_key: None,
        access_level: 0,
        last_server: 1,
        joined_gs: false,
        stage: crate::metrics::LoginStage::handshaking(),
        conn,
    };
    let mut encryption = LoginEncryption::new(&session.blowfish_key);
    // LoginController.purge: the whole login session may last at most
    // LOGIN_TIMEOUT before the client is dropped.
    let connected_at = tokio::time::Instant::now();
    let session_deadline = connected_at + LOGIN_TIMEOUT;
    let login_deadline = connected_at + ctx.timeouts.client_login;
    let mut budget = PacketBudget::new(connected_at);
    let mut frames = FrameReader::default();

    // LoginClient constructor: banned address → LoginFail(REASON_NOT_AUTHED),
    // no Init.
    if ctx.controller.is_banned(&session.ip).await {
        let _ = send(
            write,
            &mut encryption,
            server_packets::login_fail(LoginFailReason::ReasonNotAuthed),
        )
        .await;
        return;
    }

    // Kick channel: the controller uses it when another login steals the account.
    let (kick_tx, mut kick_rx) = mpsc::channel::<LoginFailReason>(1);

    // onConnected: send Init (goes out under the static key + XOR pass).
    let init = server_packets::init(
        session.session_id,
        session.keypair.scrambled_modulus(),
        &session.blowfish_key,
    );
    if send(write, &mut encryption, init).await.is_err() {
        return;
    }

    loop {
        let deadline = if session.state == ConnectionState::AuthedLogin {
            session_deadline
        } else {
            login_deadline
        };
        let mut payload = tokio::select! {
            frame = tokio::time::timeout_at(deadline, frames.next(&mut read, MAX_PAYLOAD)) => {
                match frame {
                    Ok(Ok(Some(payload))) => {
                        note_inbound_frame(session.conn.stats(), payload.len());
                        payload
                    }
                    _ => break, // EOF, IO error, or login timeout
                }
            }
            Some(reason) = kick_rx.recv() => {
                let _ = send(write, &mut encryption, server_packets::login_fail(reason)).await;
                // The controller already removed us from the authed map.
                session.account = None;
                break;
            }
            // The dashboard's disconnect. The account, if any, is freed below
            // like on any other hang-up.
            () = session.conn.kicked() => {
                info!("Client {} disconnected from the dashboard", session.ip);
                let _ = send(
                    write,
                    &mut encryption,
                    server_packets::login_fail(LoginFailReason::ReasonAccessFailed),
                )
                .await;
                break;
            }
        };

        if !budget.take(tokio::time::Instant::now()) {
            info!("Client {} sent too many packets, disconnected.", session.ip);
            let _ = close(write, &mut encryption, LoginFailReason::ReasonAccessFailed).await;
            break;
        }
        if !encryption.decrypt(&mut payload) {
            debug!("Checksum/decrypt failure from {}", session.ip);
            break;
        }

        match dispatch(
            &ctx,
            &mut session,
            &payload,
            write,
            &mut encryption,
            &kick_tx,
        )
        .await
        {
            Ok(true) => {}
            _ => break,
        }
    }

    // onDisconnection: not joined a GS yet → free the account on the LS.
    if let (Some(account), Some(key)) = (session.account.take(), session.session_key)
        && !session.joined_gs
    {
        ctx.controller.remove_authed_client(&account, key).await;
    }
    debug!("Client {} disconnected", session.ip);
}

/// Returns Ok(false) to close the connection; unknown packets are ignored
/// like Java's null from `handlePacket`.
async fn dispatch(
    ctx: &LoginContext,
    session: &mut ClientSession,
    payload: &[u8],
    write: &mut Writer,
    encryption: &mut LoginEncryption,
    kick_tx: &mpsc::Sender<LoginFailReason>,
) -> std::io::Result<bool> {
    let mut r = PacketReader::new(payload);
    let Some(opcode) = r.read_u8() else {
        return Ok(false);
    };

    match (session.state, opcode) {
        // AUTH_GAME_GUARD(0x07, ConnectionState.CONNECTED)
        (ConnectionState::Connected, 0x07) => {
            if r.remaining() < 20 {
                return Ok(false);
            }
            let session_id = r.read_i32().unwrap();
            if session_id == session.session_id {
                session.state = ConnectionState::AuthedGg;
                send(
                    write,
                    encryption,
                    server_packets::gg_auth(session.session_id),
                )
                .await?;
                Ok(true)
            } else {
                close(write, encryption, LoginFailReason::ReasonAccessFailed).await
            }
        }
        // REQUEST_AUTH_LOGIN(0x00, ConnectionState.AUTHED_GG)
        (ConnectionState::AuthedGg, 0x00) => {
            request_auth_login(ctx, session, r, write, encryption, kick_tx).await
        }
        // REQUEST_SERVER_LIST(0x05, ConnectionState.AUTHED_LOGIN)
        (ConnectionState::AuthedLogin, 0x05) => {
            if r.remaining() < 8 {
                return Ok(false);
            }
            let skey1 = r.read_i32().unwrap();
            let skey2 = r.read_i32().unwrap();
            let key = session.session_key.expect("authed implies session key");
            if key.login_ok1 == skey1 && key.login_ok2 == skey2 {
                let servers = ctx
                    .controller
                    .server_list_data(session.ip.clone(), session.access_level)
                    .await;
                // ServerList constructor: wait up to 500 ms for every connected
                // game server's ReplyCharacters before sending.
                let account = session.account.clone().unwrap_or_default();
                let chars = wait_for_char_counts(ctx, &account).await;
                send(
                    write,
                    encryption,
                    server_packets::server_list(&servers, session.last_server, chars.as_ref()),
                )
                .await?;
                Ok(true)
            } else {
                close(write, encryption, LoginFailReason::ReasonAccessFailed).await
            }
        }
        // REQUEST_LOGIN / RequestCmdLogin (0x0B, ConnectionState.AUTHED_GG)
        (ConnectionState::AuthedGg, 0x0B) => {
            if !ctx.config.enable_cmd_line_login {
                return Ok(true);
            }
            if r.remaining() < 132 {
                return Ok(false); // readImpl: int + 128-byte block
            }
            let _ = r.read_i32();
            let raw: [u8; 0x80] = r.read_bytes(0x80).unwrap().try_into().unwrap();
            let decrypted = session.keypair.decrypt_raw(&raw);
            let user = credential(&decrypted[0x40..0x40 + 14]);
            let password = credential(&decrypted[0x60..0x60 + 16]);
            finish_auth(ctx, session, user, password, write, encryption, kick_tx).await
        }
        // REQUEST_PI_AGREEMENT_CHECK(0x0E, ConnectionState.AUTHED_LOGIN)
        (ConnectionState::AuthedLogin, 0x0E) => {
            let Some(account_id) = r.read_i32() else {
                return Ok(false);
            };
            let status = if ctx.config.show_pi_agreement {
                0x01
            } else {
                0x00
            };
            send(
                write,
                encryption,
                server_packets::pi_agreement_check(account_id, status),
            )
            .await?;
            Ok(true)
        }
        // REQUEST_PI_AGREEMENT(0x0F, ConnectionState.AUTHED_LOGIN)
        (ConnectionState::AuthedLogin, 0x0F) => {
            let (Some(account_id), Some(status)) = (r.read_i32(), r.read_u8()) else {
                return Ok(false);
            };
            send(
                write,
                encryption,
                server_packets::pi_agreement_ack(account_id, status),
            )
            .await?;
            Ok(true)
        }
        // REQUEST_SERVER_LOGIN(0x02, ConnectionState.AUTHED_LOGIN)
        (ConnectionState::AuthedLogin, 0x02) => {
            if r.remaining() < 9 {
                return Ok(false);
            }
            let skey1 = r.read_i32().unwrap();
            let skey2 = r.read_i32().unwrap();
            let server_id = r.read_u8().unwrap() as i32;
            let key = session.session_key.expect("authed implies session key");
            // If the license screen was skipped, the client never got the
            // loginOk pair, so it can't be checked.
            if !ctx.config.show_licence || (key.login_ok1 == skey1 && key.login_ok2 == skey2) {
                let account = session.account.clone().unwrap_or_default();
                if ctx
                    .controller
                    .is_login_possible(
                        server_id,
                        session.access_level,
                        account,
                        session.last_server,
                    )
                    .await
                {
                    session.joined_gs = true;
                    session.conn.joining_game(server_id);
                    send(write, encryption, server_packets::play_ok(&key)).await?;
                    Ok(true)
                } else {
                    send(
                        write,
                        encryption,
                        server_packets::play_fail(PlayFailReason::ReasonServerOverloaded),
                    )
                    .await?;
                    Ok(false)
                }
            } else {
                close(write, encryption, LoginFailReason::ReasonAccessFailed).await
            }
        }
        _ => {
            debug!(
                "Ignored packet 0x{opcode:02x} in state {:?} from {}",
                session.state, session.ip
            );
            Ok(true)
        }
    }
}

/// `RequestAuthLogin.java`: RSA-decrypt the credential block(s), then run the
/// controller's `retriveAccountInfo` + `tryCheckinAccount` flow.
async fn request_auth_login(
    ctx: &LoginContext,
    session: &mut ClientSession,
    mut r: PacketReader<'_>,
    write: &mut Writer,
    encryption: &mut LoginEncryption,
    kick_tx: &mpsc::Sender<LoginFailReason>,
) -> std::io::Result<bool> {
    if ctx.config.enable_cmd_line_login && ctx.config.only_cmd_line_login {
        return Ok(true);
    }

    // readImpl: >= 256 bytes = new auth method (two blocks), >= 128 = old.
    let new_auth_method = r.remaining() >= 256;
    let decrypted: Vec<u8> = if new_auth_method {
        let raw1: [u8; 0x80] = r.read_bytes(0x80).unwrap().try_into().unwrap();
        let raw2: [u8; 0x80] = r.read_bytes(0x80).unwrap().try_into().unwrap();
        let mut d = session.keypair.decrypt_raw(&raw1).to_vec();
        d.extend_from_slice(&session.keypair.decrypt_raw(&raw2));
        d
    } else if r.remaining() >= 128 {
        let raw1: [u8; 0x80] = r.read_bytes(0x80).unwrap().try_into().unwrap();
        session.keypair.decrypt_raw(&raw1).to_vec()
    } else {
        return Ok(false); // readImpl false → packet dropped, connection stays
    };

    let (user, password) = if new_auth_method {
        (
            format!(
                "{}{}",
                credential(&decrypted[0x4E..0x4E + 50]),
                credential(&decrypted[0xCE..0xCE + 14])
            ),
            credential(&decrypted[0xDC..0xDC + 16]),
        )
    } else {
        (
            credential(&decrypted[0x5E..0x5E + 14]),
            credential(&decrypted[0x6C..0x6C + 16]),
        )
    };

    finish_auth(ctx, session, user, password, write, encryption, kick_tx).await
}

/// Shared tail of `RequestAuthLogin`/`RequestCmdLogin`: controller check-in
/// and the outcome packet.
async fn finish_auth(
    ctx: &LoginContext,
    session: &mut ClientSession,
    user: String,
    password: String,
    write: &mut Writer,
    encryption: &mut LoginEncryption,
    kick_tx: &mpsc::Sender<LoginFailReason>,
) -> std::io::Result<bool> {
    // Case-insensitive accounts: work in lowercase from here on so `session.account`
    // (used for the session-key lookup at server-select) matches the controller's
    // lowercase `authed_clients` and the game server's lowercase `PlayerAuthRequest`.
    let user = user.to_lowercase();
    // The game server refuses such a name too (`AuthLogin::read`).
    if !commons::crypt::is_account_name(&user) {
        return close(write, encryption, LoginFailReason::ReasonAccessFailed).await;
    }
    let outcome = ctx
        .controller
        .try_auth_login(user.clone(), password, session.ip.clone(), kick_tx.clone())
        .await;

    match outcome {
        AuthOutcome::Success {
            key,
            access_level,
            last_server,
        } => {
            session.account = Some(user.clone());
            session.session_key = Some(key);
            session.access_level = access_level;
            session.last_server = last_server;
            session.state = ConnectionState::AuthedLogin;
            session.stage = crate::metrics::LoginStage::logged_in();
            session.conn.logged_in(&user, access_level, last_server);
            if ctx.config.show_licence {
                send(write, encryption, server_packets::login_ok(&key)).await?;
            } else {
                let servers = ctx
                    .controller
                    .server_list_data(session.ip.clone(), session.access_level)
                    .await;
                let chars = wait_for_char_counts(ctx, &user).await;
                send(
                    write,
                    encryption,
                    server_packets::server_list(&servers, session.last_server, chars.as_ref()),
                )
                .await?;
            }
            Ok(true)
        }
        AuthOutcome::AccessFailed => {
            close(write, encryption, LoginFailReason::ReasonAccessFailed).await
        }
        AuthOutcome::InvalidPassword => {
            close(write, encryption, LoginFailReason::ReasonUserOrPassWrong).await
        }
        AuthOutcome::AccountBanned => {
            info!("Banned account {user} tried to login from {}", session.ip);
            send(
                write,
                encryption,
                server_packets::account_kicked(AccountKickedReason::ReasonPermanentlyBanned),
            )
            .await?;
            Ok(false)
        }
        AuthOutcome::AlreadyOnLs | AuthOutcome::AlreadyOnGs => {
            close(write, encryption, LoginFailReason::ReasonAccountInUse).await
        }
    }
}

/// `new String(bytes, off, len).trim()`: drops the NUL padding and the blanks
/// around the text, more kinds of them than Java (see `trim_credential`).
fn credential(bytes: &[u8]) -> String {
    commons::crypt::trim_credential(&String::from_utf8_lossy(bytes)).to_string()
}

pub async fn send(
    write: &mut Writer,
    encryption: &mut LoginEncryption,
    body: Vec<u8>,
) -> std::io::Result<()> {
    let encrypted = encryption.encrypt(body);
    crate::metrics::note_outbound_frame(encrypted.len());
    write_frame_within(write, &encrypted, SEND_TIMEOUT).await
}

/// Java `ServerList`'s char-count wait: poll the controller until every game
/// server that was asked has replied with this account's count (or 500 ms
/// elapses — 10 × 50 ms), then return whatever counts arrived. Waiting on the
/// reply *count* rather than "map is non-null" stops a fast first server from
/// short-circuiting a slower second one (the map alone can't distinguish
/// "0 characters" from "hasn't replied yet").
async fn wait_for_char_counts(
    ctx: &LoginContext,
    account: &str,
) -> Option<std::collections::HashMap<i32, i32>> {
    let (mut ready, mut chars) = ctx.controller.chars_on_servers(account).await;
    let mut tries = 0;
    while !ready && tries < 10 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        (ready, chars) = ctx.controller.chars_on_servers(account).await;
        tries += 1;
    }
    chars
}

/// Java `close(LoginFailReason)`: send the failure packet, then disconnect.
async fn close(
    write: &mut Writer,
    encryption: &mut LoginEncryption,
    reason: LoginFailReason,
) -> std::io::Result<bool> {
    send(write, encryption, server_packets::login_fail(reason)).await?;
    Ok(false)
}

pub async fn accept_loop(ctx: Arc<LoginContext>, listener: tokio::net::TcpListener) {
    // Java leaves this listener unprotected — `FloodProtectedListener` is wired
    // only to `GameServerListener`, so the player-facing port's sole defence is
    // `LoginTryBeforeBan`, which an attacker reaches only after completing a
    // full RSA handshake. Same rules, same login `Server.ini` keys, applied here
    // too (see `crate::net_flood`).
    let guard = crate::net_flood::ConnectionFloodGuard::new();
    loop {
        match listener.accept().await {
            Ok((stream, addr)) => {
                let ip = addr.ip().to_string();
                if !guard.accept(&ip, &ctx.config).await {
                    drop(stream);
                    continue;
                }
                let _ = stream.set_nodelay(true); // Java: TCP_NODELAY unless UseNagle
                let ctx = ctx.clone();
                let guard = guard.clone();
                let open_slot = crate::metrics::note_connection_opened();
                tokio::spawn(async move {
                    let _open_slot = open_slot;
                    handle(ctx, stream, ip.clone()).await;
                    guard.release(&ip).await;
                });
            }
            Err(e) => {
                debug!("accept failed: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_budget_runs_out_and_refills_with_time() {
        let start = tokio::time::Instant::now();
        let mut budget = PacketBudget::new(start);
        for _ in 0..PACKET_BURST {
            assert!(budget.take(start));
        }
        assert!(!budget.take(start), "the burst is spent");
        assert!(budget.take(start + PACKET_REFILL), "one was earned");
        assert!(!budget.take(start + PACKET_REFILL));

        // A long silence earns one burst, not more.
        let later = start + PACKET_REFILL * 1000;
        let allowed = (0..100).filter(|_| budget.take(later)).count();
        assert_eq!(allowed, PACKET_BURST as usize);
    }
}
