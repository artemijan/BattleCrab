//! Port of `security/SecondaryPasswordAuth` and its three client packets
//! (`RequestEx2ndPasswordCheck` / `Verify` / `Req`): the PIN a character
//! select asks for when `SecondaryAuth.xml` turns it on. Off on this dist.
//!
//! Java builds one `SecondaryPasswordAuth` per `GameClient` in
//! `setAccountName` and reads the account's `secauth_%` rows there; here the
//! state is keyed by client id in [`World::secondary_auth`], loaded by the DB
//! thread when the login server accepts the client (ahead of its character
//! list, so it is in place before the lobby is), and dropped with the
//! connection.

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use db::{DbCommand, SECAUTH_VAR_PWD, SECAUTH_VAR_WTE};
use network::client_packets as cp;
use network::loginlink::LoginLinkCommand;
use network::server_packets;

/// `Ex2ndPasswordCheck` window types.
const PASSWORD_NEW: i32 = 0;
const PASSWORD_PROMPT: i32 = 1;
const PASSWORD_OK: i32 = 2;
/// `Ex2ndPasswordVerify` modes.
const VERIFY_OK: i32 = 0;
const VERIFY_WRONG: i32 = 1;
const VERIFY_BAN: i32 = 2;

/// One client's `SecondaryPasswordAuth`.
#[derive(Debug, Clone, Default)]
pub(crate) struct SecondaryAuth {
    /// `_password`: the stored hash, `None` before one is set.
    pub password: Option<String>,
    /// `_wrongAttempts`.
    pub wrong_attempts: i32,
    /// `_authed`.
    pub authed: bool,
}

/// `GameClient.setAccountName`'s `new SecondaryPasswordAuth(this)`: with the
/// system on, ask the DB for the account's rows.
pub(crate) fn load_for(world: &World, client_id: u32, account: &str) {
    if world.cfg.secondary_auth.enabled {
        let _ = world.db.send(DbCommand::LoadSecondaryAuth {
            client_id,
            account: account.to_string(),
        });
    }
}

/// `loadPassword`'s result: the `secauth_pwd` and `secauth_wte` values.
pub(crate) fn on_loaded(
    world: &mut World,
    client_id: u32,
    password: Option<String>,
    wrong_attempts: Option<String>,
) {
    if world.clients.get(&client_id).is_none() {
        return;
    }
    world.secondary_auth.insert(
        client_id,
        SecondaryAuth {
            password,
            // `Integer.parseInt(value)`: Java's catch leaves 0 on junk.
            wrong_attempts: wrong_attempts.and_then(|v| v.parse().ok()).unwrap_or(0),
            authed: false,
        },
    );
    // A window asked for before the rows were in opens now.
    if world.secondary_auth_waiting.remove(&client_id) {
        open_dialog(world, client_id);
    }
}

/// `cryptPassword`: Base64 of the SHA-1 of the UTF-8 bytes.
fn crypt(password: &str) -> String {
    commons::crypt::sha1_password(password)
}

/// `validatePassword`: `StringUtil.isNumeric` (every UTF-16 unit a
/// `Character.isDigit`, the Unicode `Nd` category — so a character outside
/// the BMP, two surrogates, is none), six to eight units, not forbidden.
fn validate(world: &World, password: &str) -> bool {
    static DIGITS: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\p{Nd}+$").expect("a fixed pattern"));
    password.chars().all(|c| u32::from(c) <= 0xFFFF)
        && DIGITS.is_match(password)
        && (6..=8).contains(&password.encode_utf16().count())
        && !world.cfg.secondary_auth.is_forbidden_password(password)
}

fn account_of(world: &World, client_id: u32) -> Option<(String, String)> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InLobby(s)) => {
            Some((s.account().to_string(), s.conn.addr.ip().to_string()))
        }
        _ => None,
    }
}

fn store_var(world: &World, account: &str, var: &str, value: String) {
    let _ = world.db.send(DbCommand::StoreAccountVar {
        account_name: account.to_string(),
        var: var.to_string(),
        value,
    });
}

/// `insertWrongAttempt(attempts)`.
fn insert_wrong_attempt(world: &World, account: &str, attempts: i32) {
    store_var(world, account, SECAUTH_VAR_WTE, attempts.to_string());
}

/// `Disconnection.of(client).storeAndDeleteWith(LeaveWorld.STATIC_PACKET)`
/// for a lobby client.
fn force_out(world: &mut World, client_id: u32) {
    crate::game_loop::helpers::kick_client(world, client_id);
}

/// Whether `CharacterSelect` must stop for the PIN: the system on and this
/// client not yet authed. Opens the dialog when it must (`openDialog`).
pub(crate) fn gate_character_select(world: &mut World, client_id: u32) -> bool {
    if !world.cfg.secondary_auth.enabled {
        return false;
    }
    match world.secondary_auth.get(&client_id) {
        Some(state) if state.authed => false,
        Some(_) => {
            open_dialog(world, client_id);
            true
        }
        // Not loaded yet (the DB answers ahead of the character list, so
        // only a client racing its own lobby gets here): not authed, and the
        // window opens once the rows are in.
        None => {
            open_dialog(world, client_id);
            true
        }
    }
}

/// `openDialog`. Java has read the rows in `setAccountName`; while the DB
/// has not answered here, the window waits for [`on_loaded`].
fn open_dialog(world: &mut World, client_id: u32) {
    let Some(state) = world.secondary_auth.get(&client_id) else {
        world.secondary_auth_waiting.insert(client_id);
        return;
    };
    let window = if state.password.is_some() {
        PASSWORD_PROMPT
    } else {
        PASSWORD_NEW
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_2nd_password_check(window),
    );
}

/// `RequestEx2ndPasswordCheck`.
pub(crate) fn handle_check(world: &mut World, client_id: u32) {
    if account_of(world, client_id).is_none() {
        return;
    }
    let authed = world
        .secondary_auth
        .get(&client_id)
        .is_some_and(|s| s.authed);
    if !world.cfg.secondary_auth.enabled || authed {
        send_to_client(
            world,
            client_id,
            server_packets::ex_2nd_password_check(PASSWORD_OK),
        );
        return;
    }
    open_dialog(world, client_id);
}

/// `RequestEx2ndPasswordVerify`.
pub(crate) fn handle_verify(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(password) = cp::session::read_2nd_password_verify(ex_body) else {
        return;
    };
    if !world.cfg.secondary_auth.enabled || account_of(world, client_id).is_none() {
        return;
    }
    check_password(world, client_id, &password, false);
}

/// `RequestEx2ndPasswordReq`: set (0) or change (2) the PIN.
pub(crate) fn handle_req(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some((change, password, new_password)) = cp::session::read_2nd_password_req(ex_body) else {
        return;
    };
    if !world.cfg.secondary_auth.enabled || account_of(world, client_id).is_none() {
        return;
    }
    let Some(exists) = world
        .secondary_auth
        .get(&client_id)
        .map(|s| s.password.is_some())
    else {
        return;
    };
    let success = match (change, new_password) {
        (0, _) if !exists => save_password(world, client_id, &password),
        (2, Some(new_password)) if exists => {
            change_password(world, client_id, &password, &new_password)
        }
        _ => false,
    };
    if success {
        send_to_client(
            world,
            client_id,
            server_packets::ex_2nd_password_ack(change, false),
        );
    }
}

/// Stores a new PIN. One of a forbidden pattern is refused in the answer to
/// `request` (0 set, 2 change) instead, and the result is `false`.
fn store_password(
    world: &mut World,
    client_id: u32,
    account: &str,
    request: u8,
    value: &str,
) -> bool {
    if !validate(world, value) {
        send_to_client(
            world,
            client_id,
            server_packets::ex_2nd_password_ack(request, true),
        );
        return false;
    }
    let password = crypt(value);
    store_var(world, account, SECAUTH_VAR_PWD, password.clone());
    if let Some(state) = world.secondary_auth.get_mut(&client_id) {
        state.password = Some(password);
    }
    true
}

/// `savePassword`.
fn save_password(world: &mut World, client_id: u32, value: &str) -> bool {
    let Some((account, _)) = account_of(world, client_id) else {
        return false;
    };
    if world
        .secondary_auth
        .get(&client_id)
        .is_some_and(|s| s.password.is_some())
    {
        tracing::warn!("[SecondaryPasswordAuth]{account} forced savePassword");
        force_out(world, client_id);
        return false;
    }
    store_password(world, client_id, &account, 0, value)
}

/// `changePassword`.
fn change_password(world: &mut World, client_id: u32, old: &str, new: &str) -> bool {
    let Some((account, _)) = account_of(world, client_id) else {
        return false;
    };
    if world
        .secondary_auth
        .get(&client_id)
        .is_none_or(|s| s.password.is_none())
    {
        tracing::warn!("[SecondaryPasswordAuth]{account} forced changePassword");
        force_out(world, client_id);
        return false;
    }
    if !check_password(world, client_id, old, true) {
        return false;
    }
    if !store_password(world, client_id, &account, 2, new) {
        return false;
    }
    if let Some(state) = world.secondary_auth.get_mut(&client_id) {
        state.authed = false;
    }
    true
}

/// `checkPassword(value, skipAuth)`: a wrong PIN counts a try, and the
/// `maxAttempts`-th one bans the account and IP for `banTime` minutes at the
/// login server (`sendTempBan` + the `SATempBan` mail), then closes the
/// client with `PASSWORD_BAN`.
fn check_password(world: &mut World, client_id: u32, value: &str, skip_auth: bool) -> bool {
    let Some((account, ip)) = account_of(world, client_id) else {
        return false;
    };
    let Some(state) = world.secondary_auth.get_mut(&client_id) else {
        return false;
    };
    let password = crypt(value);
    if state.password.as_deref() != Some(password.as_str()) {
        state.wrong_attempts += 1;
        let attempts = state.wrong_attempts;
        let cfg = &world.cfg.secondary_auth;
        let (max_attempts, ban_time) = (cfg.max_attempts, cfg.ban_time);
        if attempts < max_attempts {
            send_to_client(
                world,
                client_id,
                server_packets::ex_2nd_password_verify(VERIFY_WRONG, attempts),
            );
            insert_wrong_attempt(world, &account, attempts);
        } else {
            let link = &world.login.link;
            let _ = link.send(LoginLinkCommand::TempBan {
                account: account.clone(),
                ip: ip.clone(),
                until_millis: world.now_millis() + i64::from(ban_time.max(0)) * 60_000,
            });
            let _ = link.send(LoginLinkCommand::SendMail {
                account: account.clone(),
                mail_id: "SATempBan".to_string(),
                args: vec![
                    ip.clone(),
                    max_attempts.to_string(),
                    ban_time.to_string(),
                    world.cfg.secondary_auth.recovery_link.clone(),
                ],
            });
            tracing::warn!(
                "{account} - ({ip}) has inputted the wrong password {attempts} times in row."
            );
            insert_wrong_attempt(world, &account, 0);
            // `_activeClient.close(new Ex2ndPasswordVerify(PASSWORD_BAN, …))`.
            if let Some(session) = world.clients.remove(&client_id) {
                session.send(server_packets::ex_2nd_password_verify(
                    VERIFY_BAN,
                    max_attempts,
                ));
            }
        }
        return false;
    }
    if !skip_auth {
        state.authed = true;
        let attempts = state.wrong_attempts;
        send_to_client(
            world,
            client_id,
            server_packets::ex_2nd_password_verify(VERIFY_OK, attempts),
        );
    }
    insert_wrong_attempt(world, &account, 0);
    true
}
