//! The second password at character select: Java's `SecondaryPasswordAuth`
//! and its requests `RequestEx2ndPasswordCheck` (0xD0:0xA9),
//! `RequestEx2ndPasswordVerify` (0xAA) and `RequestEx2ndPasswordReq`
//! (0xAB), over `data::secondary_auth_data`.
//!
//! With the setting on, a client gets its state when its account name is
//! set (`AuthLogin`), loaded from the account's `secauth_pwd` and
//! `secauth_wte` variables. Character select opens the dialog until the
//! password is verified. The dist has the setting off, so the check answers
//! "OK" and the other two requests return.
//!
//! As Java writes them:
//! - A client that logged in while the setting was off has no state. If a
//!   reload turns it on, the check, a character select and the set or
//!   change request throw, so nothing happens. The verify does the same.
//! - The password is Base64(SHA-1) of its UTF-8 bytes. A new one must be
//!   six to eight digits and not on the forbidden list.
//! - Saving when a password exists, or changing when none does, is logged
//!   and ends the session with `LeaveWorld`.
//! - The wrong attempts carry over between logins. At the limit the account
//!   and address are banned at the login server for `banTime` minutes, the
//!   login server is sent a "SATempBan" mail it drops, the count is stored
//!   as 0, and the client is closed with the ban answer.
//! - A changed password has to be verified again.

use std::collections::HashMap;

use commons::network::PacketReader;

use crate::loginlink::LoginLinkCommand;
use crate::network::server_packets as sp;
use crate::world::World;

const VAR_PWD: &str = "secauth_pwd";
const VAR_WTE: &str = "secauth_wte";

/// One client's `SecondaryPasswordAuth`.
#[derive(Debug, Default, Clone)]
pub struct SecondaryAuth {
    pub password: Option<String>,
    pub wrong_attempts: i32,
    pub authed: bool,
}

/// The states by client id, which die with the connection.
pub type SecondaryAuths = HashMap<u32, SecondaryAuth>;

fn account_of(world: &World, client_id: u32) -> String {
    world
        .clients
        .get(&client_id)
        .and_then(|s| s.account())
        .unwrap_or_default()
        .to_string()
}

fn send(world: &World, client_id: u32, pkt: Vec<u8>) {
    crate::game_loop::helpers::send_to_client(world, client_id, pkt);
}

fn store_var(world: &World, client_id: u32, var: &str, value: String) {
    let _ = world.db.send(crate::db::DbCommand::StoreAccountVar {
        account_name: account_of(world, client_id),
        var: var.to_string(),
        value,
    });
}

/// `GameClient.setAccountName`: with the setting on, a fresh state whose
/// rows load from the database.
pub(crate) fn on_account_set(world: &mut World, client_id: u32, account: &str) {
    if !world.data.secondary_auth.enabled {
        return;
    }
    world
        .secondary_auth
        .insert(client_id, SecondaryAuth::default());
    let _ = world.db.send(crate::db::DbCommand::LoadSecondaryAuth {
        client_id,
        account: account.to_string(),
    });
}

/// The `loadPassword` rows arrived.
pub(crate) fn on_loaded(
    world: &mut World,
    client_id: u32,
    password: Option<String>,
    wrong_attempts: Option<i32>,
) {
    if let Some(state) = world.secondary_auth.get_mut(&client_id) {
        if password.is_some() {
            state.password = password;
        }
        if let Some(n) = wrong_attempts {
            state.wrong_attempts = n;
        }
    }
}

/// `openDialog`.
fn open_dialog(world: &World, client_id: u32, state: &SecondaryAuth) {
    let window = if state.password.is_some() {
        sp::PASSWORD_CHECK_PROMPT
    } else {
        sp::PASSWORD_CHECK_NEW
    };
    send(world, client_id, sp::ex_2nd_password_check(window));
}

/// `CharacterSelect`'s gate: `true` (after the dialog) while the setting
/// is on and the password is not verified.
pub(crate) fn blocks_character_select(world: &World, client_id: u32) -> bool {
    if !world.data.secondary_auth.enabled {
        return false;
    }
    match world.secondary_auth.get(&client_id) {
        Some(state) if state.authed => false,
        Some(state) => {
            open_dialog(world, client_id, state);
            true
        }
        // `getSecondaryAuth()` is null: the select throws.
        None => true,
    }
}

/// `RequestEx2ndPasswordCheck`.
pub(crate) fn handle_check(world: &mut World, client_id: u32) {
    let data = &world.data.secondary_auth;
    let state = world.secondary_auth.get(&client_id);
    if !data.enabled || state.is_some_and(|s| s.authed) {
        send(
            world,
            client_id,
            sp::ex_2nd_password_check(sp::PASSWORD_CHECK_OK),
        );
        return;
    }
    if let Some(state) = state {
        open_dialog(world, client_id, state);
    }
}

/// `RequestEx2ndPasswordVerify`: the password typed.
pub(crate) fn handle_verify(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(password) = PacketReader::new(body).read_string() else {
        return;
    };
    if !world.data.secondary_auth.enabled {
        return;
    }
    check_password(world, client_id, &password, false);
}

/// `RequestEx2ndPasswordReq`: 0 sets a first password, 2 changes it (the
/// old one, then the new).
pub(crate) fn handle_req(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(change), Some(password)) = (r.read_u8(), r.read_string()) else {
        return;
    };
    let new_password = if change == 2 {
        let Some(p) = r.read_string() else {
            return;
        };
        Some(p)
    } else {
        None
    };
    if !world.data.secondary_auth.enabled {
        return;
    }
    let Some(exists) = world
        .secondary_auth
        .get(&client_id)
        .map(|s| s.password.is_some())
    else {
        return;
    };
    let success = match (change, exists, new_password) {
        (0, false, _) => save_password(world, client_id, &password),
        (2, true, Some(new)) => change_password(world, client_id, &password, &new),
        _ => false,
    };
    if success {
        send(
            world,
            client_id,
            sp::ex_2nd_password_ack(change, sp::PASSWORD_ACK_SUCCESS),
        );
    }
}

fn exists(world: &World, client_id: u32) -> bool {
    world
        .secondary_auth
        .get(&client_id)
        .is_some_and(|s| s.password.is_some())
}

/// `Disconnection.of(client).storeAndDeleteWith(LeaveWorld)` in the lobby.
fn leave(world: &mut World, client_id: u32, what: &str) {
    tracing::warn!(
        "[SecondaryPasswordAuth]{} forced {what}",
        account_of(world, client_id)
    );
    if let Some(s) = world.clients.remove(&client_id) {
        s.send(sp::leave_world());
    }
}

/// `validatePassword`.
fn valid(world: &World, password: &str) -> bool {
    !password.is_empty()
        && password.chars().all(|c| c.is_ascii_digit())
        && (6..=8).contains(&password.len())
        && !world.data.secondary_auth.is_forbidden_password(password)
}

/// `savePassword`.
fn save_password(world: &mut World, client_id: u32, value: &str) -> bool {
    if exists(world, client_id) {
        leave(world, client_id, "savePassword");
        return false;
    }
    if !valid(world, value) {
        send(
            world,
            client_id,
            sp::ex_2nd_password_ack(0, sp::PASSWORD_ACK_WRONG_PATTERN),
        );
        return false;
    }
    let hash = commons::crypt::hash_password(value);
    store_var(world, client_id, VAR_PWD, hash.clone());
    if let Some(state) = world.secondary_auth.get_mut(&client_id) {
        state.password = Some(hash);
    }
    true
}

/// `changePassword`.
fn change_password(world: &mut World, client_id: u32, old: &str, new: &str) -> bool {
    if !exists(world, client_id) {
        leave(world, client_id, "changePassword");
        return false;
    }
    if !check_password(world, client_id, old, true) {
        return false;
    }
    if !valid(world, new) {
        send(
            world,
            client_id,
            sp::ex_2nd_password_ack(2, sp::PASSWORD_ACK_WRONG_PATTERN),
        );
        return false;
    }
    let hash = commons::crypt::hash_password(new);
    store_var(world, client_id, VAR_PWD, hash.clone());
    if let Some(state) = world.secondary_auth.get_mut(&client_id) {
        state.password = Some(hash);
        state.authed = false;
    }
    true
}

/// `checkPassword`: a wrong one counts, and bans at the limit; a right one
/// clears the count and, unless `skip_auth`, verifies the client.
fn check_password(world: &mut World, client_id: u32, value: &str, skip_auth: bool) -> bool {
    let hash = commons::crypt::hash_password(value);
    let max = world.data.secondary_auth.max_attempts;
    let Some(state) = world.secondary_auth.get_mut(&client_id) else {
        return false;
    };
    if state.password.as_deref() != Some(hash.as_str()) {
        state.wrong_attempts += 1;
        let wrong = state.wrong_attempts;
        if wrong < max {
            send(
                world,
                client_id,
                sp::ex_2nd_password_verify(sp::PASSWORD_VERIFY_WRONG, wrong),
            );
            store_var(world, client_id, VAR_WTE, wrong.to_string());
        } else {
            ban(world, client_id, wrong);
        }
        return false;
    }
    let wrong = state.wrong_attempts;
    if !skip_auth {
        state.authed = true;
        send(
            world,
            client_id,
            sp::ex_2nd_password_verify(sp::PASSWORD_VERIFY_OK, wrong),
        );
    }
    store_var(world, client_id, VAR_WTE, "0".to_string());
    true
}

/// The limit reached: the login server bans the account and address, the
/// count is stored as 0, and the client closes on the ban answer.
fn ban(world: &mut World, client_id: u32, wrong: i32) {
    let data = &world.data.secondary_auth;
    let (max, ban_time, link) = (data.max_attempts, data.ban_time, data.recovery_link.clone());
    let account = account_of(world, client_id);
    let ip = world
        .clients
        .get(&client_id)
        .map(|s| s.addr().ip().to_string())
        .unwrap_or_default();
    let minutes = i64::from(ban_time.max(0));
    let _ = world.login.link.send(LoginLinkCommand::TempBan {
        account: account.clone(),
        ip: ip.clone(),
        expires_at: world.now_millis() + minutes * 60_000,
    });
    let _ = world.login.link.send(LoginLinkCommand::SendMail {
        account: account.clone(),
        mail_id: "SATempBan".to_string(),
        args: vec![ip.clone(), max.to_string(), ban_time.to_string(), link],
    });
    tracing::warn!("{account} - ({ip}) has inputted the wrong password {wrong} times in row.");
    store_var(world, client_id, VAR_WTE, "0".to_string());
    if let Some(s) = world.clients.remove(&client_id) {
        s.send(sp::ex_2nd_password_verify(sp::PASSWORD_VERIFY_BAN, max));
    }
}
