//! Port of `GameServerThread`: one task per connected game server.
//! State machine: CONNECTED → (`BlowFishKey`) → `BF_CONNECTED` →
//! (`GameServerAuth`) → AUTHED.

use std::sync::Arc;

use commons::crypt::NewCrypt;
use commons::network::{FrameReader, PacketReader};
use entities::entity::accounts::Column;
use entities::repo::accounts;
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::context::LoginContext;
use crate::controller::{Msg, record_ban};
use crate::gs_link::packets::{self, GS_STATIC_BLOWFISH_KEY};
use crate::gs_table::{GsCommand, login_server_fail};
use crate::send::{SEND_TIMEOUT, write_frame_within};
use crate::session::SessionKey;

/// `LoginServer.PROTOCOL_REV`.
const PROTOCOL_REV: i32 = 0x0106;
const MAX_PAYLOAD: usize = 65533;
/// The longest hexid a game server may register with. A generated one has 16
/// bytes.
const MAX_HEXID: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GameServerState {
    Connected,
    BfConnected,
    Authed,
}

pub async fn handle(ctx: Arc<LoginContext>, stream: TcpStream, ip: String) {
    let (mut read, mut write) = stream.into_split();

    let keypair = ctx.random_gs_keypair();
    let mut crypt = NewCrypt::new(GS_STATIC_BLOWFISH_KEY);
    let mut state = GameServerState::Connected;
    let mut server_id: Option<i32> = None;
    let auth_deadline = tokio::time::Instant::now() + ctx.timeouts.game_server_auth;

    let mut frames = FrameReader::default();

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<GsCommand>(32);

    // InitLS goes out immediately, under the static key.
    if send(
        &mut write,
        &crypt,
        packets::init_ls(PROTOCOL_REV, &keypair.modulus_java_bytes()),
    )
    .await
    .is_err()
    {
        return;
    }

    loop {
        tokio::select! {
            frame = frames.next(&mut read, MAX_PAYLOAD) => {
                let Ok(Some(mut payload)) = frame else { break };
                if !packets::gs_decrypt(&crypt, &mut payload) {
                    warn!("Incorrect packet checksum, closing connection (LS)");
                    break;
                }
                let mut r = PacketReader::new(&payload);
                let Some(opcode) = r.read_u8() else { break };

                match (state, opcode) {
                    // BlowFishKey
                    (GameServerState::Connected, 0x00) => {
                        let Some(size) = r.read_i32() else { break };
                        let Ok(size) = usize::try_from(size) else { break };
                        let Some(block) = r.read_bytes(size) else { break };
                        let decrypted = keypair.decrypt_raw(block);
                        let first = decrypted.iter().position(|&b| b != 0).unwrap_or(decrypted.len());
                        let Some(session_crypt) = NewCrypt::try_new(&decrypted[first..]) else {
                            warn!("GameServer {ip} sent a key of a bad length, closing connection.");
                            let _ = send(&mut write, &crypt, packets::login_server_fail(login_server_fail::NOT_AUTHED)).await;
                            break;
                        };
                        crypt = session_crypt;
                        state = GameServerState::BfConnected;
                    }
                    // GameServerAuth
                    (GameServerState::BfConnected, 0x01) => {
                        match handle_game_server_auth(&ctx, &mut r, cmd_tx.clone()).await {
                            Ok((id, name)) => {
                                info!("Game Server [{id}] {name} is connected.");
                                server_id = Some(id);
                                state = GameServerState::Authed;
                                if send(&mut write, &crypt, packets::auth_response(id, &name)).await.is_err() {
                                    break;
                                }
                            }
                            Err(reason) => {
                                // forceClose(reason)
                                let _ = send(&mut write, &crypt, packets::login_server_fail(reason)).await;
                                break;
                            }
                        }
                    }
                    // PlayerInGame
                    (GameServerState::Authed, 0x02) => {
                        let Some(count) = r.read_i16() else { break };
                        let Some(count) = line_count(&r, count.into(), 2) else { break };
                        let mut accounts = Vec::with_capacity(count);
                        for _ in 0..count {
                            match r.read_string() {
                                Some(account) => accounts.push(account),
                                None => break,
                            }
                        }
                        ctx.controller.tell(Msg::PlayerInGame { server_id: server_id.unwrap_or(-1), accounts }).await;
                    }
                    // PlayerLogout
                    (GameServerState::Authed, 0x03) => {
                        if let Some(account) = r.read_string() {
                            ctx.controller.tell(Msg::PlayerLogout { server_id: server_id.unwrap_or(-1), account }).await;
                        }
                    }
                    // ChangeAccessLevel
                    (GameServerState::Authed, 0x04) => {
                        if let (Some(level), Some(account)) = (r.read_i32(), r.read_string()) {
                            change_access_level(&ctx, server_id.unwrap_or(-1), &account, level)
                                .await;
                        }
                    }
                    // PlayerAuthRequest
                    (GameServerState::Authed, 0x05) => {
                        let (Some(account), Some(play1), Some(play2), Some(login1), Some(login2)) =
                            (r.read_string(), r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32())
                        else {
                            break;
                        };
                        let key = SessionKey { login_ok1: login1, login_ok2: login2, play_ok1: play1, play_ok2: play2 };
                        let ok = ctx
                            .controller
                            .ask(false, |reply| Msg::PlayerAuthRequest { account: account.clone(), key, reply })
                            .await;
                        if send(&mut write, &crypt, packets::player_auth_response(&account, &key, ok)).await.is_err() {
                            break;
                        }
                    }
                    // ServerStatus
                    (GameServerState::Authed, 0x06) => {
                        let Some(count) = r.read_i32() else { break };
                        let Some(count) = line_count(&r, count, 8) else { break };
                        let mut attributes = Vec::with_capacity(count);
                        for _ in 0..count {
                            if let (Some(kind), Some(value)) = (r.read_i32(), r.read_i32()) {
                                attributes.push((kind, value));
                            }
                        }
                        ctx.controller.tell(Msg::SetServerStatus { server_id: server_id.unwrap_or(-1), attributes }).await;
                    }
                    // PlayerTracert
                    (GameServerState::Authed, 0x07) => {
                        let (Some(account), Some(pc_ip), Some(hop1), Some(hop2), Some(hop3), Some(hop4)) = (
                            r.read_string(),
                            r.read_string(),
                            r.read_string(),
                            r.read_string(),
                            r.read_string(),
                            r.read_string(),
                        ) else {
                            break;
                        };
                        let _ = accounts::set_tracert(
                            &ctx.db,
                            &account,
                            &pc_ip,
                            [&hop1, &hop2, &hop3, &hop4],
                        )
                        .await;
                    }
                    // ReplyCharacters
                    (GameServerState::Authed, 0x08) => {
                        let (Some(account), Some(chars), Some(chars_to_del)) =
                            (r.read_string(), r.read_u8(), r.read_u8())
                        else {
                            break;
                        };
                        for _ in 0..chars_to_del {
                            let _ = r.read_i64(); // deletion timestamps — unused by Interlude ServerList
                        }
                        ctx.controller
                            .tell(Msg::SetCharactersOnServer { server_id: server_id.unwrap_or(-1), account, chars: chars.into() })
                            .await;
                    }
                    // RequestTempBan
                    (GameServerState::Authed, 0x0A) => {
                        let (Some(account), Some(ban_ip), Some(ban_time), Some(have_reason)) =
                            (r.read_string(), r.read_string(), r.read_i64(), r.read_u8())
                        else {
                            break;
                        };
                        if have_reason != 0 {
                            let _ = r.read_string(); // _banReason (unused in Java too)
                        }
                        ctx.controller.tell(Msg::TempBan { account, ip: ban_ip, ban_time }).await;
                    }
                    // ChangePassword
                    (GameServerState::Authed, 0x0B) => {
                        let (Some(account), Some(character), Some(current), Some(new)) =
                            (r.read_string(), r.read_string(), r.read_string(), r.read_string())
                        else {
                            break;
                        };
                        ctx.controller.change_password(account, character, current, new);
                    }
                    // RequestSendMail (0x09) — commented out in Java as well.
                    (GameServerState::Authed, 0x09) => {}
                    _ => {
                        warn!("Unknown Opcode (0x{opcode:02X}) in state {state:?} from GameServer, closing connection.");
                        let _ = send(&mut write, &crypt, packets::login_server_fail(login_server_fail::NOT_AUTHED)).await;
                        break;
                    }
                }
            }
            () = tokio::time::sleep_until(auth_deadline), if state != GameServerState::Authed => {
                warn!("GameServer {ip} did not register in time, closing connection.");
                break;
            }
            Some(cmd) = cmd_rx.recv() => {
                let body = match cmd {
                    GsCommand::KickPlayer { account } => packets::kick_player(&account),
                    GsCommand::RequestCharacters { account } => packets::request_characters(&account),
                    GsCommand::ChangePasswordResponse { character_name, message } => {
                        packets::change_password_response(&character_name, &message)
                    }
                };
                if send(&mut write, &crypt, body).await.is_err() {
                    break;
                }
            }
        }
    }

    if let Some(id) = server_id {
        ctx.controller
            .tell(Msg::GsDisconnected { server_id: id })
            .await;
    }
    info!("GameServer connection from {ip} closed.");
}

/// `ChangeAccessLevel.java`: a negative level bans the account, zero lifts the
/// ban.
async fn change_access_level(ctx: &LoginContext, server_id: i32, account: &str, level: i32) {
    match accounts::set(&ctx.db, account, [(Column::AccessLevel, level.into())]).await {
        Ok(()) => {
            info!("Changed {account:?} access level to {level}.");
            record_ban(serde_json::json!({
                "event": "access_level",
                "by": format!("game server {server_id}"),
                "affect": "ACCOUNT",
                "target": account,
                "level": level,
            }));
        }
        Err(e) => warn!("Could not change {account:?} access level to {level}: {e}"),
    }
}

/// A list's length as the peer sent it, or `None` when it is negative or the
/// bytes left cannot hold that many lines of at least `min_line` bytes. Java
/// allocates whatever the peer asks for.
fn line_count(r: &PacketReader<'_>, count: i32, min_line: usize) -> Option<usize> {
    let count = usize::try_from(count).ok()?;
    (count <= r.remaining() / min_line).then_some(count)
}

/// `GameServerAuth` parse + registration via the controller.
async fn handle_game_server_auth(
    ctx: &LoginContext,
    r: &mut PacketReader<'_>,
    link: mpsc::Sender<GsCommand>,
) -> Result<(i32, String), u8> {
    let desired_id = i32::from(r.read_u8().ok_or(login_server_fail::NOT_AUTHED)?);
    let accept_alternative = r.read_u8().ok_or(login_server_fail::NOT_AUTHED)? != 0;
    let _host_reserved = r.read_u8().ok_or(login_server_fail::NOT_AUTHED)?;
    let port = r
        .read_i16()
        .ok_or(login_server_fail::NOT_AUTHED)?
        .cast_unsigned();
    let max_players = r.read_i32().ok_or(login_server_fail::NOT_AUTHED)?;
    let hex_size = r.read_i32().ok_or(login_server_fail::NOT_AUTHED)?;
    let hex_size = line_count(r, hex_size, 1)
        .filter(|size| (1..=MAX_HEXID).contains(size))
        .ok_or(login_server_fail::NOT_AUTHED)?;
    let hex_id = r
        .read_bytes(hex_size)
        .ok_or(login_server_fail::NOT_AUTHED)?
        .to_vec();
    let pair_count = r.read_i32().ok_or(login_server_fail::NOT_AUTHED)?;
    // Two strings, each at least its terminator.
    let pair_count = line_count(r, pair_count, 4).ok_or(login_server_fail::NOT_AUTHED)?;
    let mut hosts = Vec::with_capacity(pair_count);
    for _ in 0..pair_count {
        let subnet = r.read_string().ok_or(login_server_fail::NOT_AUTHED)?;
        let host = r.read_string().ok_or(login_server_fail::NOT_AUTHED)?;
        hosts.push((subnet, host));
    }

    ctx.controller
        .register_game_server(
            desired_id,
            accept_alternative,
            port,
            max_players,
            hex_id,
            hosts,
            link,
        )
        .await
        .map(|reg| (reg.server_id, reg.server_name))
}

async fn send(write: &mut OwnedWriteHalf, crypt: &NewCrypt, body: Vec<u8>) -> std::io::Result<()> {
    let encrypted = packets::gs_encrypt(crypt, body);
    write_frame_within(write, &encrypted, SEND_TIMEOUT).await
}
