//! Single owner of the mutable login state. Password hashing is slow on
//! purpose, so it runs in the caller's task, not in the actor.

use crate::gs_table;
use commons::number::ToNumber;
use std::collections::HashMap;
use std::sync::Arc;

use crate::dao;
use crate::enums::LoginFailReason;
use crate::failed_logins::FailedLogins;

use crate::session::{AccountInfo, SessionKey};
use commons::crypt::{
    hash_password, password_needs_upgrade, run_password_hashing, trim_credential, verify_password,
};
use commons::util;
use entities::sea_orm::DatabaseConnection;
use tokio::sync::{Semaphore, mpsc, oneshot};
use tracing::{info, warn};

#[derive(Debug)]
pub enum AuthOutcome {
    Success {
        key: SessionKey,
        access_level: i32,
        last_server: i32,
    },
    AccessFailed,
    /// The check-in failed (ipauth lists or a DB error), not necessarily a
    /// wrong password.
    InvalidPassword,
    AccountBanned,
    AlreadyOnLs,
    AlreadyOnGs,
}

struct AuthedEntry {
    key: SessionKey,
    kick: mpsc::Sender<LoginFailReason>,
    /// `server_id` to character count, only for servers with characters; `None`
    /// until a reply arrives.
    chars_on_servers: Option<HashMap<i32, i32>>,
    /// The `ServerList` waits for all replies: the map alone cannot tell "no
    /// characters" from "not replied".
    chars_expected: usize,
    chars_received: usize,
}

#[derive(Debug, Clone)]
pub struct ServerListEntry {
    pub server_id: u8,
    pub ip: [u8; 4],
    pub port: i32,
    pub age_limit: u8,
    pub pvp: bool,
    pub current_players: u16,
    pub max_players: u16,
    pub up: bool,
    pub server_type: i32,
    pub brackets: bool,
}

/// Unlike `ServerListEntry`, no client visibility rules apply: this is what the
/// login server actually knows.
#[derive(Debug, Clone)]
pub struct GameServerStatus {
    pub id: i32,
    pub name: String,
    /// Registered, authenticated and holding a live link.
    pub up: bool,
    pub players: u16,
    pub max_players: u16,
}

pub struct GsRegistration {
    pub server_id: i32,
    pub server_name: String,
}

pub struct CheckedPassword {
    /// `None` when there was no such account.
    stored: Option<String>,
    matches: bool,
    /// The hash to store now: for an account to create, or in place of a
    /// verified hash of the old kind.
    new_hash: Option<String>,
}

impl CheckedPassword {
    async fn new(typed: &str, stored: Option<String>, may_create: bool) -> Self {
        let typed = typed.to_string();
        run_password_hashing(move || {
            let matches = verify_password(&typed, stored.as_deref().unwrap_or_default());
            let store = match &stored {
                Some(stored) => matches && password_needs_upgrade(stored),
                None => may_create,
            };
            let new_hash = store.then(|| hash_password(&typed));
            Self {
                stored,
                matches,
                new_hash,
            }
        })
        .await
    }
}

pub enum Msg {
    IsBanned {
        ip: String,
        reply: oneshot::Sender<bool>,
    },
    /// Answers `None` when the stored password is no longer the one `password`
    /// was compared with.
    TryAuthLogin {
        login: String,
        password: CheckedPassword,
        ip: String,
        kick: mpsc::Sender<LoginFailReason>,
        reply: oneshot::Sender<Option<AuthOutcome>>,
    },
    RemoveAuthedClient {
        account: String,
        key: SessionKey,
    },
    GetSessionKey {
        account: String,
        reply: oneshot::Sender<Option<SessionKey>>,
    },
    RegisterGameServer {
        desired_id: i32,
        accept_alternative: bool,
        port: u16,
        max_players: i32,
        hex_id: Vec<u8>,
        hosts: Vec<(String, String)>,
        link: mpsc::Sender<gs_table::GsCommand>,
        reply: oneshot::Sender<Result<GsRegistration, u8>>,
    },
    GsDisconnected {
        server_id: i32,
    },
    SetServerStatus {
        server_id: i32,
        attributes: Vec<(i32, i32)>,
    },
    PlayerInGame {
        server_id: i32,
        accounts: Vec<String>,
    },
    PlayerLogout {
        server_id: i32,
        account: String,
    },
    PlayerAuthRequest {
        account: String,
        key: SessionKey,
        reply: oneshot::Sender<bool>,
    },
    StatusSnapshot {
        reply: oneshot::Sender<Vec<GameServerStatus>>,
    },
    ServerListData {
        client_ip: String,
        access_level: i32,
        reply: oneshot::Sender<Vec<ServerListEntry>>,
    },
    IsLoginPossible {
        server_id: i32,
        access_level: i32,
        account: String,
        last_server: i32,
        reply: oneshot::Sender<bool>,
    },
    SetCharactersOnServer {
        server_id: i32,
        account: String,
        chars: i32,
    },
    /// Returns `(all_replied, counts)`.
    GetCharsOnServers {
        account: String,
        reply: oneshot::Sender<(bool, Option<HashMap<i32, i32>>)>,
    },
    TempBan {
        account: String,
        ip: String,
        ban_time: i64,
    },
    ChangePassword {
        account: String,
        character_name: String,
        /// `(old hash, new hash)`; `None` for a wrong password.
        hashes: Option<(String, String)>,
    },
}

pub struct ControllerSettings {
    pub auto_create_accounts: bool,
    pub login_try_before_ban: i32,
    pub login_block_after_ban_ms: i64,
    pub show_licence: bool,
    pub accept_new_gameserver: bool,
}

struct Controller {
    settings: ControllerSettings,
    db: DatabaseConnection,
    authed_clients: HashMap<String, AuthedEntry>,
    failed_logins: FailedLogins,
    gs: gs_table::GameServerTable,
    login_status: i32,
}

#[derive(Clone)]
pub struct ControllerHandle {
    tx: mpsc::Sender<Msg>,
    db: DatabaseConnection,
    auto_create_accounts: bool,
    /// One `.changepassword` at a time, so that they cannot take every hashing
    /// slot from the logins.
    password_changes: Arc<Semaphore>,
}

#[must_use]
pub fn spawn(
    settings: ControllerSettings,
    db: DatabaseConnection,
    gs: gs_table::GameServerTable,
) -> ControllerHandle {
    let (tx, mut rx) = mpsc::channel(256);
    let handle = ControllerHandle {
        tx,
        db: db.clone(),
        auto_create_accounts: settings.auto_create_accounts,
        password_changes: Arc::new(Semaphore::new(1)),
    };
    let mut controller = Controller {
        failed_logins: FailedLogins::new(settings.login_block_after_ban_ms),
        settings,
        db,
        authed_clients: HashMap::new(),
        gs,
        login_status: gs_table::server_status::STATUS_NORMAL,
    };
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            controller.handle(msg).await;
        }
    });
    handle
}

impl ControllerHandle {
    pub(crate) async fn tell(&self, msg: Msg) {
        let _ = self.tx.send(msg).await;
    }

    pub(crate) async fn ask<T>(&self, gone: T, msg: impl FnOnce(oneshot::Sender<T>) -> Msg) -> T {
        let (reply, answer) = oneshot::channel();
        self.tell(msg(reply)).await;
        answer.await.unwrap_or(gone)
    }

    pub async fn is_banned(&self, ip: &str) -> bool {
        let ip = ip.to_string();
        self.ask(false, |reply| Msg::IsBanned { ip, reply }).await
    }

    /// Every attempt's outcome is recorded here, once, so that no exit path
    /// escapes the audit.
    pub async fn try_auth_login(
        &self,
        login: String,
        password: String,
        ip: String,
        kick: mpsc::Sender<LoginFailReason>,
    ) -> AuthOutcome {
        // Accounts are lowercased, as the game server does in `AuthLogin`;
        // otherwise its `PlayerAuthRequest` misses `authed_clients`.
        let account = login.to_lowercase();
        let outcome = self.check_and_log_in(&account, &password, &ip, &kick).await;
        let result = match &outcome {
            AuthOutcome::Success { .. } => "success",
            AuthOutcome::AccessFailed => "access_failed",
            AuthOutcome::InvalidPassword => "invalid_password",
            AuthOutcome::AccountBanned => "account_banned",
            AuthOutcome::AlreadyOnLs => "already_on_ls",
            AuthOutcome::AlreadyOnGs => "already_on_gs",
        };
        commons::audit::record(
            commons::audit::Category::Accounting,
            serde_json::json!({
                "event": "login_attempt",
                "account": account,
                "ip": ip,
                "result": result,
            }),
        );
        outcome
    }

    async fn check_and_log_in(
        &self,
        login: &str,
        password: &str,
        ip: &str,
        kick: &mpsc::Sender<LoginFailReason>,
    ) -> AuthOutcome {
        if self.is_banned(ip).await {
            return AuthOutcome::AccessFailed;
        }
        // A new name is one word: the GM pages pass it as a command argument,
        // which ends at a space.
        let may_create = self.auto_create_accounts && !login.contains(char::is_whitespace);
        // The stored password can change while this one is hashed; check again,
        // but not forever.
        for _ in 0..3 {
            let stored = match entities::repo::accounts::find(&self.db, login).await {
                Ok(row) => row.map(|row| row.password.unwrap_or_default()),
                Err(e) => {
                    warn!("Could not look up account '{login}': {e}");
                    return AuthOutcome::AccessFailed;
                }
            };
            let password = CheckedPassword::new(password, stored, may_create).await;
            let outcome = self
                .ask(Some(AuthOutcome::InvalidPassword), |reply| {
                    Msg::TryAuthLogin {
                        login: login.to_string(),
                        password,
                        ip: ip.to_string(),
                        kick: kick.clone(),
                        reply,
                    }
                })
                .await;
            if let Some(outcome) = outcome {
                return outcome;
            }
        }
        AuthOutcome::AccessFailed
    }

    /// Only the login with `key` is removed: a newer login on the account has
    /// another key and stays.
    pub async fn remove_authed_client(&self, account: &str, key: SessionKey) {
        self.tell(Msg::RemoveAuthedClient {
            account: account.to_string(),
            key,
        })
        .await;
    }

    pub async fn session_key(&self, account: &str) -> Option<SessionKey> {
        let account = account.to_string();
        self.ask(None, |reply| Msg::GetSessionKey { account, reply })
            .await
    }

    /// # Errors
    ///
    /// With a `login_server_fail` reason when the server is refused, and with
    /// `NOT_AUTHED` when the controller is gone.
    #[allow(clippy::too_many_arguments)]
    pub async fn register_game_server(
        &self,
        desired_id: i32,
        accept_alternative: bool,
        port: u16,
        max_players: i32,
        hex_id: Vec<u8>,
        hosts: Vec<(String, String)>,
        link: mpsc::Sender<gs_table::GsCommand>,
    ) -> Result<GsRegistration, u8> {
        self.ask(Err(gs_table::login_server_fail::NOT_AUTHED), |reply| {
            Msg::RegisterGameServer {
                desired_id,
                accept_alternative,
                port,
                max_players,
                hex_id,
                hosts,
                link,
                reply,
            }
        })
        .await
    }

    pub async fn status_snapshot(&self) -> Vec<GameServerStatus> {
        self.ask(Vec::new(), |reply| Msg::StatusSnapshot { reply })
            .await
    }

    pub async fn server_list_data(
        &self,
        client_ip: String,
        access_level: i32,
    ) -> Vec<ServerListEntry> {
        self.ask(Vec::new(), |reply| Msg::ServerListData {
            client_ip,
            access_level,
            reply,
        })
        .await
    }

    pub async fn is_login_possible(
        &self,
        server_id: i32,
        access_level: i32,
        account: String,
        last_server: i32,
    ) -> bool {
        self.ask(false, |reply| Msg::IsLoginPossible {
            server_id,
            access_level,
            account,
            last_server,
            reply,
        })
        .await
    }

    /// Returns `(all_replied, counts)`; the caller polls until all replied or
    /// it times out.
    pub async fn chars_on_servers(&self, account: &str) -> (bool, Option<HashMap<i32, i32>>) {
        let account = account.to_string();
        self.ask((true, None), |reply| Msg::GetCharsOnServers {
            account,
            reply,
        })
        .await
    }

    /// Runs in its own task: the caller is the game server's link, whose other
    /// packets would wait for the hashing.
    pub fn change_password(
        &self,
        account: String,
        character_name: String,
        current: String,
        new: String,
    ) {
        let controller = self.clone();
        tokio::spawn(async move {
            let _turn = controller.password_changes.acquire().await;
            let stored = entities::repo::accounts::find(&controller.db, &account)
                .await
                .ok()
                .flatten()
                .and_then(|row| row.password)
                .unwrap_or_default();
            let hashes = run_password_hashing(move || {
                // Trimmed as at the login, or the new password could not be
                // typed there.
                verify_password(trim_credential(&current), &stored)
                    .then(|| (stored, hash_password(trim_credential(&new))))
            })
            .await;
            let _ = controller
                .tx
                .send(Msg::ChangePassword {
                    account,
                    character_name,
                    hashes,
                })
                .await;
        });
    }
}

pub(crate) fn record_ban(mut record: serde_json::Value) {
    record["source"] = "login_server".into();
    commons::audit::record(commons::audit::Category::GmAudit, record);
}

fn resolve_host(host: &str) -> Option<[u8; 4]> {
    use std::net::ToSocketAddrs;

    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return Some(ip.octets());
    }
    (host, 0)
        .to_socket_addrs()
        .ok()?
        .find_map(|addr| match addr.ip() {
            std::net::IpAddr::V4(v4) => Some(v4.octets()),
            std::net::IpAddr::V6(_) => None,
        })
}

impl Controller {
    async fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::IsBanned { ip, reply } => {
                let _ = reply.send(self.is_banned_address(&ip).await);
            }
            Msg::TryAuthLogin {
                login,
                password,
                ip,
                kick,
                reply,
            } => {
                let outcome = self.try_auth_login(&login, password, &ip, kick).await;
                let _ = reply.send(outcome);
            }
            Msg::RemoveAuthedClient { account, key } => {
                if self
                    .authed_clients
                    .get(&account)
                    .is_some_and(|e| e.key == key)
                {
                    self.authed_clients.remove(&account);
                }
            }
            Msg::GetSessionKey { account, reply } => {
                let _ = reply.send(self.authed_clients.get(&account).map(|e| e.key));
            }
            Msg::RegisterGameServer {
                desired_id,
                accept_alternative,
                port,
                max_players,
                hex_id,
                hosts,
                link,
                reply,
            } => {
                let result = self
                    .register_game_server(
                        desired_id,
                        accept_alternative,
                        port,
                        max_players,
                        hex_id,
                        hosts,
                        link,
                    )
                    .await;
                let _ = reply.send(result);
            }
            Msg::GsDisconnected { server_id } => {
                if let Some(entry) = self.gs.servers.get_mut(&server_id) {
                    if entry.authed {
                        info!(
                            "Server [{server_id}] {} is now set as disconnected.",
                            self.gs
                                .server_names
                                .get(&server_id)
                                .cloned()
                                .unwrap_or_default()
                        );
                    }
                    entry.set_down();
                }
            }
            Msg::SetServerStatus {
                server_id,
                attributes,
            } => self.set_server_status(server_id, attributes),
            Msg::PlayerInGame {
                server_id,
                accounts,
            } => {
                if let Some(entry) = self.gs.servers.get_mut(&server_id) {
                    for account in accounts {
                        self.authed_clients.remove(&account);
                        entry.accounts.insert(account);
                    }
                }
            }
            Msg::PlayerLogout { server_id, account } => {
                if let Some(entry) = self.gs.servers.get_mut(&server_id) {
                    entry.accounts.remove(&account);
                }
                // `authed_clients` is left alone: an entry here is somebody
                // else's, and this also comes for a turned-away client, who may
                // have named any account.
            }
            Msg::PlayerAuthRequest {
                account,
                key,
                reply,
            } => {
                let matches = match self.authed_clients.get(&account) {
                    Some(entry) => {
                        // With the license screen skipped only the playOk pair
                        // is compared.
                        if self.settings.show_licence {
                            entry.key == key
                        } else {
                            entry.key.play_ok1 == key.play_ok1 && entry.key.play_ok2 == key.play_ok2
                        }
                    }
                    None => false,
                };
                if matches {
                    self.authed_clients.remove(&account);
                }
                let _ = reply.send(matches);
            }
            Msg::ServerListData {
                client_ip,
                access_level,
                reply,
            } => {
                let _ = reply.send(self.server_list_data(&client_ip, access_level));
            }
            Msg::SetCharactersOnServer {
                server_id,
                account,
                chars,
            } => {
                if let Some(entry) = self.authed_clients.get_mut(&account) {
                    entry.chars_received += 1;
                    if chars > 0 {
                        entry
                            .chars_on_servers
                            .get_or_insert_with(HashMap::new)
                            .insert(server_id, chars);
                    }
                }
            }
            Msg::GetCharsOnServers { account, reply } => {
                // An unknown account counts as ready, so the caller never
                // blocks on it.
                let status = match self.authed_clients.get(&account) {
                    Some(e) => (
                        e.chars_received >= e.chars_expected,
                        e.chars_on_servers.clone(),
                    ),
                    None => (true, None),
                };
                let _ = reply.send(status);
            }
            Msg::TempBan {
                account,
                ip,
                ban_time,
            } => {
                match entities::repo::account_data::set(
                    &self.db,
                    &account,
                    "ban_temp",
                    &ban_time.to_string(),
                )
                .await
                {
                    Ok(()) => record_ban(serde_json::json!({
                        "event": "account_temp_ban",
                        "by": "game_server",
                        "target": account,
                        "ip": ip,
                        "expires_at": ban_time,
                    })),
                    Err(e) => warn!("Could not ban account '{account}': {e}"),
                }
                // An end already past bans nothing.
                let now = util::now_millis();
                if ban_time <= 0 || ban_time > now {
                    let reason = format!("temp ban of account {account} from a game server");
                    self.add_ban_for_address(&ip, ban_time.max(0), &reason)
                        .await;
                }
            }
            Msg::ChangePassword {
                account,
                character_name,
                hashes,
            } => {
                self.change_password(account, character_name, hashes).await;
            }
            Msg::StatusSnapshot { reply } => {
                let mut out: Vec<GameServerStatus> = self
                    .gs
                    .servers
                    .values()
                    .map(|gsi| GameServerStatus {
                        id: gsi.id,
                        name: self
                            .gs
                            .server_names
                            .get(&gsi.id)
                            .cloned()
                            .unwrap_or_else(|| format!("server{}", gsi.id)),
                        up: gsi.authed && gsi.link.is_some(),
                        players: gsi.accounts.len().to_u16(),
                        max_players: gsi.max_players.to_u16(),
                    })
                    .collect();
                out.sort_by_key(|s| s.id);
                let _ = reply.send(out);
            }
            Msg::IsLoginPossible {
                server_id,
                access_level,
                account,
                last_server,
                reply,
            } => {
                let possible = match self.gs.servers.get(&server_id) {
                    Some(entry) if entry.authed => entry.can_login(access_level),
                    _ => false,
                };
                if possible && last_server != server_id {
                    let columns = [(
                        entities::entity::accounts::Column::LastServer,
                        server_id.into(),
                    )];
                    let _ = entities::repo::accounts::set(&self.db, &account, columns).await;
                }
                let _ = reply.send(possible);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn register_game_server(
        &mut self,
        desired_id: i32,
        accept_alternative: bool,
        port: u16,
        max_players: i32,
        hex_id: Vec<u8>,
        hosts: Vec<(String, String)>,
        link: mpsc::Sender<gs_table::GsCommand>,
    ) -> Result<GsRegistration, u8> {
        let assigned_id = match self.gs.servers.get(&desired_id) {
            Some(existing) if existing.hex_id == hex_id => {
                if existing.authed {
                    return Err(gs_table::login_server_fail::REASON_ALREADY_LOGGED_IN);
                }
                desired_id
            }
            Some(_) => {
                if !(self.settings.accept_new_gameserver && accept_alternative) {
                    return Err(gs_table::login_server_fail::REASON_WRONG_HEXID);
                }
                let free = self
                    .gs
                    .server_names
                    .keys()
                    .copied()
                    .find(|id| !self.gs.servers.contains_key(id))
                    .ok_or(gs_table::login_server_fail::REASON_NO_FREE_ID)?;
                self.gs
                    .servers
                    .insert(free, gs_table::GameServerEntry::new(free, hex_id.clone()));
                self.register_server_on_db(free, &hex_id, &hosts).await;
                free
            }
            None => {
                if !self.settings.accept_new_gameserver {
                    warn!(
                        "Refused game server {desired_id}: it is not in the gameservers table \
                         and AcceptNewGameServer is off (docs/RUNNING.md, \"Start the servers\")."
                    );
                    return Err(gs_table::login_server_fail::REASON_WRONG_HEXID);
                }
                self.gs.servers.insert(
                    desired_id,
                    gs_table::GameServerEntry::new(desired_id, hex_id.clone()),
                );
                self.register_server_on_db(desired_id, &hex_id, &hosts)
                    .await;
                desired_id
            }
        };

        let entry = self.gs.servers.get_mut(&assigned_id).expect("just ensured");
        entry.port = port;
        entry.max_players = max_players;
        entry.addresses = hosts
            .iter()
            .filter_map(|(subnet, host)| gs_table::Subnet::parse(subnet).map(|s| (s, host.clone())))
            .collect();
        entry.link = Some(link);
        entry.authed = true;

        let server_name = self
            .gs
            .server_names
            .get(&assigned_id)
            .cloned()
            .unwrap_or_default();
        info!("Updated Gameserver [{assigned_id}] {server_name} IP's:");
        for (_, host) in &hosts {
            info!("{host}");
        }
        Ok(GsRegistration {
            server_id: assigned_id,
            server_name,
        })
    }

    async fn change_password(
        &mut self,
        account: String,
        character_name: String,
        hashes: Option<(String, String)>,
    ) {
        let Some(link) = self
            .gs
            .servers
            .values()
            .find(|e| e.accounts.contains(&account))
            .and_then(|e| e.link.clone())
        else {
            return;
        };
        let respond = |message: &str| gs_table::GsCommand::ChangePasswordResponse {
            character_name: character_name.clone(),
            message: message.to_string(),
        };

        let Some((old, new)) = hashes else {
            let _ = link.try_send(respond(
                "The typed current password doesn't match with your current one.",
            ));
            return;
        };

        let updated = entities::repo::accounts::replace_password(&self.db, &account, &old, &new)
            .await
            .unwrap_or_else(|e| {
                warn!("Could not change the password of '{account}': {e}");
                false
            });
        if updated {
            info!("The password for account {account} has been changed.");
            let _ = link.try_send(respond("You have successfully changed your password!"));
        } else {
            let _ = link.try_send(respond("The password change was unsuccessful!"));
        }
    }

    async fn register_server_on_db(&self, id: i32, hex_id: &[u8], hosts: &[(String, String)]) {
        let external_host = hosts.first().map_or_default(|(_, host)| host.clone());
        if let Err(e) = entities::repo::gameservers::register(
            &self.db,
            id,
            &gs_table::hexid_to_string(hex_id),
            &external_host,
        )
        .await
        {
            warn!("Could not save game server {id}: {e}");
        }
    }

    fn set_server_status(&mut self, server_id: i32, attributes: Vec<(i32, i32)>) {
        let login_status = self.login_status;
        let Some(entry) = self.gs.servers.get_mut(&server_id) else {
            return;
        };
        for (kind, value) in attributes {
            match kind {
                gs_table::server_status::SERVER_LIST_STATUS => {
                    entry.status = match login_status {
                        gs_table::server_status::STATUS_DOWN => {
                            gs_table::server_status::STATUS_DOWN
                        }
                        gs_table::server_status::STATUS_GM_ONLY => {
                            gs_table::server_status::STATUS_GM_ONLY
                        }
                        _ => value,
                    };
                }
                gs_table::server_status::SERVER_TYPE => entry.server_type = value,
                gs_table::server_status::SERVER_LIST_SQUARE_BRACKET => {
                    entry.showing_brackets = value == 1;
                }
                gs_table::server_status::MAX_PLAYERS => entry.max_players = value,
                gs_table::server_status::SERVER_AGE => entry.age_limit = value,
                _ => {}
            }
        }
    }

    fn server_list_data(&self, client_ip: &str, access_level: i32) -> Vec<ServerListEntry> {
        let client_addr: std::net::Ipv4Addr =
            client_ip.parse().unwrap_or(std::net::Ipv4Addr::LOCALHOST);
        let mut entries: Vec<ServerListEntry> = self
            .gs
            .servers
            .values()
            .filter_map(|gsi| {
                // The list has one byte for the id: a server past it cannot be
                // chosen, and truncating would name another server.
                let server_id = u8::try_from(gsi.id).ok()?;
                let ip = gsi
                    .address_for(client_addr)
                    .and_then(resolve_host)
                    .unwrap_or([127, 0, 0, 1]);
                let status = if access_level < 0
                    || (gsi.status == gs_table::server_status::STATUS_GM_ONLY && access_level <= 0)
                {
                    gs_table::server_status::STATUS_DOWN
                } else {
                    gsi.status
                };
                Some(ServerListEntry {
                    server_id,
                    ip,
                    port: i32::from(gsi.port),
                    age_limit: 0,
                    pvp: true,
                    current_players: gsi.accounts.len().to_u16(),
                    max_players: gsi.max_players.to_u16(),
                    up: status != gs_table::server_status::STATUS_DOWN,
                    server_type: gsi.server_type,
                    brackets: gsi.showing_brackets,
                })
            })
            .collect();
        entries.sort_by_key(|e| e.server_id);
        entries
    }

    /// `None` when the stored password is no longer the one `password` was
    /// compared with.
    async fn try_auth_login(
        &mut self,
        login: &str,
        password: CheckedPassword,
        ip: &str,
        kick: mpsc::Sender<LoginFailReason>,
    ) -> Option<AuthOutcome> {
        let now = util::now_millis();
        let info = dao::select_account_info(&self.db, login, now).await;
        if info.as_ref().map(|acc| &acc.pass_hash) != password.stored.as_ref() {
            return None;
        }

        let info = match info {
            Some(_) if !password.matches => {
                self.record_failed_login_attempt(ip, login).await;
                return Some(AuthOutcome::AccessFailed);
            }
            Some(acc) => {
                self.failed_logins.logged_in(ip, login);
                if let Some(new_hash) = &password.new_hash {
                    self.upgrade_password(&acc, new_hash).await;
                }
                acc
            }
            None => {
                let Some(hash) = &password.new_hash else {
                    self.record_failed_login_attempt(ip, login).await;
                    return Some(AuthOutcome::AccessFailed);
                };
                if let Err(e) =
                    entities::repo::accounts::create(&self.db, login, hash, now, ip).await
                {
                    warn!("Exception while auto creating account for '{login}': {e}");
                    return Some(AuthOutcome::AccessFailed);
                }
                info!("Auto created account '{login}'.");
                match dao::select_account_info(&self.db, login, now).await {
                    Some(acc) => acc,
                    None => return Some(AuthOutcome::AccessFailed),
                }
            }
        };
        Some(self.check_in(info, ip, now, kick).await)
    }

    async fn upgrade_password(&self, account: &AccountInfo, new_hash: &str) {
        let login = &account.login;
        match entities::repo::accounts::replace_password(
            &self.db,
            login,
            &account.pass_hash,
            new_hash,
        )
        .await
        {
            Ok(_) => info!("Account '{login}' now has a salted password hash."),
            Err(e) => warn!("Could not store the salted password hash of '{login}': {e}"),
        }
    }

    async fn check_in(
        &mut self,
        info: AccountInfo,
        ip: &str,
        now: i64,
        kick: mpsc::Sender<LoginFailReason>,
    ) -> AuthOutcome {
        if info.access_level < 0 {
            return AuthOutcome::AccountBanned;
        }

        let (white, black) = dao::select_ipauth(&self.db, &info.login).await;
        let listed = |list: &[String]| list.iter().any(|listed| listed == ip);
        if (!white.is_empty() && !listed(&white)) || listed(&black) {
            warn!(
                "Account checkin attempt from address({ip}) blocked by ipauth for account '{}'.",
                info.login
            );
            return AuthOutcome::InvalidPassword;
        }
        dao::update_account_info(&self.db, &info.login, ip, now).await;

        if let Some(entry) = self
            .gs
            .servers
            .values()
            .find(|e| e.accounts.contains(&info.login))
        {
            if entry.authed
                && let Some(link) = &entry.link
            {
                let _ = link.try_send(gs_table::GsCommand::KickPlayer {
                    account: info.login.clone(),
                });
            }
            return AuthOutcome::AlreadyOnGs;
        }

        if let Some(old) = self.authed_clients.remove(&info.login) {
            let _ = old.kick.try_send(LoginFailReason::ReasonAccountInUse);
            return AuthOutcome::AlreadyOnLs;
        }

        let key = SessionKey::random();
        self.authed_clients.insert(
            info.login.clone(),
            AuthedEntry {
                key,
                kick,
                chars_on_servers: None,
                chars_expected: 0,
                chars_received: 0,
            },
        );

        let mut expected = 0;
        for entry in self.gs.servers.values() {
            if entry.authed
                && let Some(link) = &entry.link
            {
                let _ = link.try_send(gs_table::GsCommand::RequestCharacters {
                    account: info.login.clone(),
                });
                expected += 1;
            }
        }
        if let Some(entry) = self.authed_clients.get_mut(&info.login) {
            entry.chars_expected = expected;
        }

        AuthOutcome::Success {
            key,
            access_level: info.access_level,
            last_server: info.last_server,
        }
    }

    async fn record_failed_login_attempt(&mut self, ip: &str, account: &str) {
        let now = util::now_millis();
        let count = self.failed_logins.record(ip, account, now);
        if count.to_i64() >= i64::from(self.settings.login_try_before_ban) {
            self.failed_logins.forget(ip);
            let block = self.settings.login_block_after_ban_ms;
            let expires_at = if block > 0 { now + block } else { 0 };
            let reason = format!("automatic: {count} wrong passwords");
            self.add_ban_for_address(ip, expires_at, &reason).await;
            warn!("Added banned address {ip}! Too many login attempts.");
        }
    }

    /// `expires_at` is epoch ms, 0 permanent. Never shortens a ban already in
    /// force.
    async fn add_ban_for_address(&self, ip: &str, expires_at: i64, reason: &str) {
        let now = util::now_millis();
        match entities::repo::ip_bans::ban_at_least(
            &self.db,
            ip,
            expires_at,
            reason,
            "login_server",
            now,
        )
        .await
        {
            Ok(true) => record_ban(serde_json::json!({
                "event": "ip_ban",
                "by": "login_server",
                "ip": ip,
                "expires_at": (expires_at > 0).then_some(expires_at),
                "reason": reason,
            })),
            Ok(false) => {}
            Err(e) => warn!("Could not ban {ip}: {e}"),
        }
    }

    /// Exact match, then the .0, .0.0 and .0.0.0 ranges. A database error lets
    /// the client through.
    async fn is_banned_address(&self, ip: &str) -> bool {
        match entities::repo::ip_bans::active_for(&self.db, ip, util::now_millis()).await {
            Ok(ban) => ban.is_some(),
            Err(e) => {
                warn!("Could not check {ip} against ip_bans: {e}");
                false
            }
        }
    }
}
