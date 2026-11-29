//! Client session lifecycle as a **type-state machine** (plan §3.1).
//!
//! `Session<S>` is the game-thread's view of one connected client; the state
//! parameter `S` decides which methods exist, so out-of-state actions are
//! compile errors. Transitions consume `self`. The storage/dispatch boundary
//! wraps the typed sessions in [`ClientSession`], whose variant is the runtime
//! tag matched during packet dispatch (Java's per-`ConnectionState` gating).
//!
//! G2 introduces `Connecting` and `Authenticated`; `InLobby`/`Entering`/`InGame`
//! arrive in G3/G4.

use std::net::SocketAddr;

use crate::db::CharData;
use crate::game_loop::client::flood::FloodProtectors;
use crate::game_loop::client::probes::ProbeLog;
use crate::network::OutboundTx;

/// Java `LoginServerThread.SessionKey`: the two 2×int keys agreed with the login
/// server, echoed by the client in `AuthLogin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionKey {
    pub login_ok1: i32,
    pub login_ok2: i32,
    pub play_ok1: i32,
    pub play_ok2: i32,
}

impl SessionKey {
    pub fn new(login_ok1: i32, login_ok2: i32, play_ok1: i32, play_ok2: i32) -> Self {
        Self {
            login_ok1,
            login_ok2,
            play_ok1,
            play_ok2,
        }
    }
}

/// Common per-connection data, present in every state.
pub struct Session<S> {
    pub client_id: u32,
    pub out: OutboundTx,
    pub addr: SocketAddr,
    /// Java `GameClient._floodProtectors`. Lives on the connection, not on the
    /// player: it must **survive every state transition**, or a client could
    /// clear its flood budget by bouncing to character select and back — which
    /// is exactly the `CharacterSelect` protector's own flood surface.
    pub flood: FloodProtectors,
    /// Which unrecognised opcodes / bypasses this connection has already been
    /// logged for. On the connection for the same reason `flood` is: the cap
    /// must survive a bounce to character select and back, or it is not a cap.
    pub probes: ProbeLog,
    /// The player's language when it is not `en`, with the tables its
    /// packets are rewritten through on the way out — Java's
    /// `client.getPlayer().getLang()` in `writeImpl`. Set at `EnterWorld` and
    /// by `.lang`; `None` outside the game.
    pub recipient: Option<crate::data::localisation::Recipient>,
    pub state: S,
}

impl<S> Session<S> {
    /// Queue a serialized packet body for this client (the connection task
    /// encrypts + frames it). Silently dropped if the connection is gone.
    ///
    /// Takes `impl Into<Bytes>` so a freshly built `Vec<u8>` still works
    /// unchanged, while a broadcast can build the packet once and hand every
    /// recipient a cheap `Bytes` clone.
    pub fn send(&self, body: impl Into<bytes::Bytes>) {
        let body = body.into();
        let body = match &self.recipient {
            Some(r) => r.localise(body),
            None => body,
        };
        self.send_as_is(body);
    }

    /// [`send`](Self::send) without the language rewrite: for a broadcast's
    /// shared bytes, which Java writes once, for the first recipient, and
    /// hands every other one as they are (`sendInBroadcast`).
    pub fn send_as_is(&self, body: bytes::Bytes) {
        tracing::trace!(
            "client {} ← opcode 0x{:02x}{} ({} B)",
            self.client_id,
            body.first().copied().unwrap_or(0),
            if body.first() == Some(&0xFE) && body.len() >= 3 {
                format!(":0x{:04x}", u16::from_le_bytes([body[1], body[2]]))
            } else {
                String::new()
            },
            body.len()
        );
        self.out.send(body);
    }
}

/// State: just connected (post-`ProtocolVersion`); no account yet.
pub struct Connecting;

/// State: `AuthLogin` session key validated; character list not yet loaded.
pub struct Authenticated {
    pub account: String,
    pub session_key: SessionKey,
}

/// State: character-selection screen — the character list is loaded and the
/// player may create/delete/restore/select (Java `AUTHENTICATED`).
pub struct InLobby {
    pub account: String,
    pub session_key: SessionKey,
    /// The characters as last sent in `CharSelectionInfo`; slot = list index.
    pub chars: Vec<CharData>,
}

impl Session<Connecting> {
    /// `impl Into<OutboundTx>` so tests can pass a bare channel sender (the
    /// `#[cfg(test)]` `From` impl wraps it without a drop policy); production
    /// passes the connection task's policy-carrying `OutboundTx` through.
    pub fn new(client_id: u32, out: impl Into<OutboundTx>, addr: SocketAddr) -> Self {
        Self {
            client_id,
            out: out.into(),
            addr,
            flood: FloodProtectors::new(),
            probes: ProbeLog::default(),
            recipient: None,
            state: Connecting,
        }
    }

    /// `PlayerAuthResponse` authed → move to the character-selection lifecycle.
    pub fn into_authenticated(
        self,
        account: String,
        session_key: SessionKey,
    ) -> Session<Authenticated> {
        Session {
            client_id: self.client_id,
            out: self.out,
            addr: self.addr,
            flood: self.flood,
            probes: self.probes,
            recipient: None,
            state: Authenticated {
                account,
                session_key,
            },
        }
    }
}

impl Session<Authenticated> {
    pub fn account(&self) -> &str {
        &self.state.account
    }

    /// Character list loaded → move to the selection screen.
    pub fn into_lobby(self, chars: Vec<CharData>) -> Session<InLobby> {
        Session {
            client_id: self.client_id,
            out: self.out,
            addr: self.addr,
            flood: self.flood,
            probes: self.probes,
            recipient: None,
            state: InLobby {
                account: self.state.account,
                session_key: self.state.session_key,
                chars,
            },
        }
    }
}

impl Session<InLobby> {
    pub fn account(&self) -> &str {
        &self.state.account
    }

    /// `getSessionId().playOkID1` — the session id sent in `CharSelectionInfo`.
    pub fn play_ok1(&self) -> i32 {
        self.state.session_key.play_ok1
    }

    /// The character at a client-supplied slot (list index).
    pub fn char_at(&self, slot: i32) -> Option<&CharData> {
        usize::try_from(slot)
            .ok()
            .and_then(|i| self.state.chars.get(i))
    }

    /// Replace the cached character list after a reload.
    pub fn set_chars(&mut self, chars: Vec<CharData>) {
        self.state.chars = chars;
    }

    /// `CharacterSelect`: a character is chosen and its `Player` built; move to
    /// the loading screen (Java `ConnectionState.ENTERING`).
    pub fn into_entering(self, player: crate::model::PlayerData) -> Session<Entering> {
        // Java `Player.restore` reads the account's *other* characters into
        // `_chars` — the freight's "send to" list. The lobby already holds them.
        let selected = player.player.object_id;
        let account_chars = self
            .state
            .chars
            .iter()
            .filter(|c| c.object_id != selected)
            .map(|c| (c.object_id, c.name.clone()))
            .collect();
        Session {
            client_id: self.client_id,
            out: self.out,
            addr: self.addr,
            flood: self.flood,
            probes: self.probes,
            recipient: None,
            state: Entering {
                account: self.state.account,
                session_key: self.state.session_key,
                player,
                account_chars,
            },
        }
    }
}

/// State: character selected, entering the world (Java `ENTERING`). Holds the
/// built `Player` (as its full component bundle — the player is outside the
/// ECS world until `EnterWorld` spawns it into the `World` registry).
pub struct Entering {
    pub account: String,
    pub session_key: SessionKey,
    pub player: crate::model::PlayerData,
    /// The account's *other* characters (id, name) — Java `Player._chars`,
    /// the freight "send to" list.
    pub account_chars: Vec<(i32, String)>,
}

/// State: in the world. The `Player` lives in the `World` object registry; this
/// links to it by id (plan §3.1).
pub struct InGame {
    pub account: String,
    pub session_key: SessionKey,
    pub player_object_id: i32,
    /// The account's other characters (id, name) — Java `Player.getAccountChars()`,
    /// which the freight send validates its recipient against.
    pub account_chars: Vec<(i32, String)>,
    /// Java `Player._adminConfirmCmd` + `PlayerAction.ADMIN_COMMAND`: the full
    /// admin command awaiting a `ConfirmDlg` "yes" (`None` = no pending
    /// confirm). Consumed by the `DlgAnswer` reply.
    pub pending_admin_confirm: Option<String>,
    /// Java `Player._htmlActionCaches` and its origin ids, filled as html
    /// packets go out (see [`crate::game_loop::client::html_actions`]). Behind
    /// a lock because every send holds the world only by shared reference,
    /// and boxed to keep every `ClientSession` small.
    pub(crate) html_actions:
        Box<std::sync::Mutex<crate::game_loop::client::html_actions::HtmlActions>>,
}

impl Session<Entering> {
    pub fn account(&self) -> &str {
        &self.state.account
    }
    pub fn play_ok1(&self) -> i32 {
        self.state.session_key.play_ok1
    }
    pub fn player(&self) -> &crate::model::PlayerData {
        &self.state.player
    }

    /// `EnterWorld`: hand the `Player` to the world and move to `InGame`.
    pub fn into_ingame(self) -> (Session<InGame>, crate::model::PlayerData) {
        let object_id = self.state.player.player.object_id;
        let session = Session {
            client_id: self.client_id,
            out: self.out,
            addr: self.addr,
            flood: self.flood,
            probes: self.probes,
            recipient: None,
            state: InGame {
                account: self.state.account,
                session_key: self.state.session_key,
                player_object_id: object_id,
                account_chars: self.state.account_chars,
                pending_admin_confirm: None,
                html_actions: Default::default(),
            },
        };
        (session, self.state.player)
    }
}

impl Session<InGame> {
    pub fn account(&self) -> &str {
        &self.state.account
    }
    pub fn player_object_id(&self) -> i32 {
        self.state.player_object_id
    }

    /// Java `Player.getAccountChars()` — the account's other characters.
    pub fn account_chars(&self) -> &[(i32, String)] {
        &self.state.account_chars
    }

    /// Java `Player.setAdminConfirmCmd` — stash a command awaiting confirm.
    pub fn set_admin_confirm(&mut self, command: String) {
        self.state.pending_admin_confirm = Some(command);
    }

    /// `hasAction(PlayerAction.ADMIN_COMMAND)`.
    pub fn has_admin_confirm(&self) -> bool {
        self.state.pending_admin_confirm.is_some()
    }

    /// Take the pending confirm command (clears it), like Java
    /// `removeAction(ADMIN_COMMAND)` + `getAdminConfirmCmd()`.
    pub fn take_admin_confirm(&mut self) -> Option<String> {
        self.state.pending_admin_confirm.take()
    }

    /// A session with no client behind it, for a player Java holds with
    /// `_client == null` that must still act through the client-id paths (an
    /// offline player restored at boot). Its queue has no reader, so every
    /// send is dropped. The id counts down from `u32::MAX`, apart from the
    /// connection ids, which count up from 1.
    pub fn without_client(account: String, player_object_id: i32) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT_ID: AtomicU32 = AtomicU32::new(u32::MAX);
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        Session {
            client_id: NEXT_ID.fetch_sub(1, Ordering::Relaxed),
            out: OutboundTx::new(tx, false, 0),
            addr: SocketAddr::from(([0, 0, 0, 0], 0)),
            flood: FloodProtectors::new(),
            probes: ProbeLog::default(),
            recipient: None,
            state: InGame {
                account,
                session_key: SessionKey::new(0, 0, 0, 0),
                player_object_id,
                account_chars: Vec::new(),
                pending_admin_confirm: None,
                html_actions: Default::default(),
            },
        }
    }

    /// `RequestRestart`: back to the character-selection lifecycle (Java
    /// `client.setConnectionState(ConnectionState.AUTHENTICATED)`); the
    /// character list is re-loaded through the normal `Authenticated → InLobby`
    /// path, same as after login.
    pub fn into_authenticated(self) -> Session<Authenticated> {
        Session {
            client_id: self.client_id,
            out: self.out,
            addr: self.addr,
            flood: self.flood,
            probes: self.probes,
            recipient: None,
            state: Authenticated {
                account: self.state.account,
                session_key: self.state.session_key,
            },
        }
    }
}

/// Runtime-tagged wrapper stored in the client registry.
///
/// `Entering` is boxed because it is by far the largest state (it carries the
/// whole loaded character bundle) *and* by far the shortest-lived: a client is
/// `Entering` only between the enter-world request and the spawn, then spends
/// the rest of the session `InGame`. Unboxed, every entry in
/// `World::clients` — one per connected client, overwhelmingly `InGame` — paid
/// the `Entering` size. The box moves that cost to one allocation per login.
pub enum ClientSession {
    Connecting(Session<Connecting>),
    Authenticated(Session<Authenticated>),
    InLobby(Session<InLobby>),
    Entering(Box<Session<Entering>>),
    InGame(Session<InGame>),
}

impl ClientSession {
    pub fn client_id(&self) -> u32 {
        match self {
            ClientSession::Connecting(s) => s.client_id,
            ClientSession::Authenticated(s) => s.client_id,
            ClientSession::InLobby(s) => s.client_id,
            ClientSession::Entering(s) => s.client_id,
            ClientSession::InGame(s) => s.client_id,
        }
    }

    pub fn addr(&self) -> SocketAddr {
        match self {
            ClientSession::Connecting(s) => s.addr,
            ClientSession::Authenticated(s) => s.addr,
            ClientSession::InLobby(s) => s.addr,
            ClientSession::Entering(s) => s.addr,
            ClientSession::InGame(s) => s.addr,
        }
    }

    /// The connection's outbound handle, which also carries its traffic
    /// counters.
    pub fn out(&self) -> &OutboundTx {
        match self {
            ClientSession::Connecting(s) => &s.out,
            ClientSession::Authenticated(s) => &s.out,
            ClientSession::InLobby(s) => &s.out,
            ClientSession::Entering(s) => &s.out,
            ClientSession::InGame(s) => &s.out,
        }
    }

    /// The connection's flood protectors (Java `GameClient.getFloodProtectors`),
    /// available in every state — `CharacterSelect` is rate-limited from the
    /// lobby, long before a player exists.
    pub fn flood_mut(&mut self) -> &mut FloodProtectors {
        match self {
            ClientSession::Connecting(s) => &mut s.flood,
            ClientSession::Authenticated(s) => &mut s.flood,
            ClientSession::InLobby(s) => &mut s.flood,
            ClientSession::Entering(s) => &mut s.flood,
            ClientSession::InGame(s) => &mut s.flood,
        }
    }

    /// The connection's unknown-input log (see
    /// `game_loop::client::probes`), available in every state — an
    /// unrecognised opcode can arrive before a player exists, and does.
    pub fn probes_mut(&mut self) -> &mut ProbeLog {
        match self {
            ClientSession::Connecting(s) => &mut s.probes,
            ClientSession::Authenticated(s) => &mut s.probes,
            ClientSession::InLobby(s) => &mut s.probes,
            ClientSession::Entering(s) => &mut s.probes,
            ClientSession::InGame(s) => &mut s.probes,
        }
    }

    /// Java `GameClient.getAccountName()` — `None` before authentication.
    pub fn account(&self) -> Option<&str> {
        match self {
            ClientSession::Connecting(_) => None,
            ClientSession::Authenticated(s) => Some(s.account()),
            ClientSession::InLobby(s) => Some(s.account()),
            ClientSession::Entering(s) => Some(s.account()),
            ClientSession::InGame(s) => Some(s.account()),
        }
    }

    /// The html action cache; only an in-game client has one.
    pub(crate) fn html_actions(
        &self,
    ) -> Option<&std::sync::Mutex<crate::game_loop::client::html_actions::HtmlActions>> {
        match self {
            ClientSession::InGame(s) => Some(&*s.state.html_actions),
            _ => None,
        }
    }

    /// Queue a packet regardless of state.
    pub fn send(&self, body: impl Into<bytes::Bytes>) {
        let body = body.into();
        match self {
            ClientSession::Connecting(s) => s.send(body),
            ClientSession::Authenticated(s) => s.send(body),
            ClientSession::InLobby(s) => s.send(body),
            ClientSession::Entering(s) => s.send(body),
            ClientSession::InGame(s) => s.send(body),
        }
    }

    /// [`Session::send_as_is`] regardless of state.
    pub fn send_as_is(&self, body: bytes::Bytes) {
        match self {
            ClientSession::Connecting(s) => s.send_as_is(body),
            ClientSession::Authenticated(s) => s.send_as_is(body),
            ClientSession::InLobby(s) => s.send_as_is(body),
            ClientSession::Entering(s) => s.send_as_is(body),
            ClientSession::InGame(s) => s.send_as_is(body),
        }
    }

    /// The client's language rewrite, if its player's language is not `en`.
    pub fn recipient(&self) -> Option<&crate::data::localisation::Recipient> {
        match self {
            ClientSession::Connecting(s) => s.recipient.as_ref(),
            ClientSession::Authenticated(s) => s.recipient.as_ref(),
            ClientSession::InLobby(s) => s.recipient.as_ref(),
            ClientSession::Entering(s) => s.recipient.as_ref(),
            ClientSession::InGame(s) => s.recipient.as_ref(),
        }
    }

    /// The packet as this client would be written it: what a broadcast
    /// shares with the rest once its first recipient has it.
    pub fn localise(&self, body: bytes::Bytes) -> bytes::Bytes {
        match self.recipient() {
            Some(r) => r.localise(body),
            None => body,
        }
    }

    /// A clone of this client's outbound queue, for the rare job that has to
    /// keep talking to one client from a worker thread (`//geosaveall`). The
    /// queue is unbounded and its receiver lives in the connection task, so a
    /// disconnect just drops the sends.
    pub fn outbound(&self) -> OutboundTx {
        match self {
            ClientSession::Connecting(s) => s.out.clone(),
            ClientSession::Authenticated(s) => s.out.clone(),
            ClientSession::InLobby(s) => s.out.clone(),
            ClientSession::Entering(s) => s.out.clone(),
            ClientSession::InGame(s) => s.out.clone(),
        }
    }
}

/// The connected-client table: `client id → session`, plus the reverse
/// `player object id → client id` index for in-game sessions.
///
/// Java reaches a player's `GameClient` through the `Player` object itself, so
/// "which connection drives this object id?" is a field read there. The port
/// keys sessions by network id, and answering the same question used to mean a
/// linear scan of every connected client — on a path that ~340 call sites take
/// (`helpers::send_to_player`, `send_sm_to_player`, `broadcast_including_self`,
/// every scheduled task that resolves a target by object id).
///
/// The index is maintained **here** rather than at the two dozen
/// `clients.insert`/`clients.remove` sites, because an index kept by hand at
/// call sites fails open: a missed site does not fail to compile, it silently
/// sends packets to nobody. Mutation only happens through [`insert`](Self::insert)
/// and [`remove`](Self::remove), so the two maps cannot drift.
#[derive(Default)]
pub struct ClientTable {
    // FxHash, not SipHash: both keys are internal ids (never
    // attacker-chosen), and `by_player` is probed once per broadcast
    // recipient — the hasher is the hot part of that lookup.
    by_client: rustc_hash::FxHashMap<u32, ClientSession>,
    by_player: rustc_hash::FxHashMap<i32, u32>,
}

impl ClientTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// The player object id an in-game session drives; `None` for every other
    /// state (no player is attached yet).
    fn player_of(session: &ClientSession) -> Option<i32> {
        match session {
            ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        }
    }

    /// The client id driving `player_object_id` in O(1) — Java
    /// `Player.getClient()`. `None` once that player has disconnected.
    pub fn client_of_player(&self, player_object_id: i32) -> Option<u32> {
        self.by_player.get(&player_object_id).copied()
    }

    /// The session driving `player_object_id` — [`client_of_player`] followed
    /// by [`get`], which is what every "send to this player" site wants.
    ///
    /// [`client_of_player`]: Self::client_of_player
    /// [`get`]: Self::get
    pub fn session_of_player(&self, player_object_id: i32) -> Option<&ClientSession> {
        self.client_of_player(player_object_id)
            .and_then(|cid| self.get(&cid))
    }

    pub fn insert(&mut self, client_id: u32, session: ClientSession) -> Option<ClientSession> {
        let new_player = Self::player_of(&session);
        let previous = self.by_client.insert(client_id, session);
        // Drop the outgoing session's reverse entry before adding the new one,
        // so a state transition on the same connection (Entering → InGame) or
        // a session swap can't strand a stale mapping.
        if let Some(old_player) = previous.as_ref().and_then(Self::player_of)
            && Some(old_player) != new_player
        {
            self.unindex(old_player, client_id);
        }
        if let Some(player) = new_player {
            self.by_player.insert(player, client_id);
        }
        previous
    }

    pub fn remove(&mut self, client_id: &u32) -> Option<ClientSession> {
        let removed = self.by_client.remove(client_id);
        if let Some(player) = removed.as_ref().and_then(Self::player_of) {
            self.unindex(player, *client_id);
        }
        removed
    }

    /// Drop `player`'s reverse entry, but only while it still points at
    /// `client_id`. A relog can register the new connection before the old one
    /// is torn down; without this guard, cleaning up the dead session would
    /// delete the live client's mapping and leave the player unreachable.
    fn unindex(&mut self, player: i32, client_id: u32) {
        if self.by_player.get(&player) == Some(&client_id) {
            self.by_player.remove(&player);
        }
    }

    pub fn get(&self, client_id: &u32) -> Option<&ClientSession> {
        self.by_client.get(client_id)
    }

    /// Mutable access to a session's own state (the pending admin confirm).
    /// Callers must not change which player the session drives — that is a
    /// state transition, which goes through `remove` + `insert`.
    pub fn get_mut(&mut self, client_id: &u32) -> Option<&mut ClientSession> {
        self.by_client.get_mut(client_id)
    }

    pub fn contains_key(&self, client_id: &u32) -> bool {
        self.by_client.contains_key(client_id)
    }

    pub fn values(&self) -> std::collections::hash_map::Values<'_, u32, ClientSession> {
        self.by_client.values()
    }

    pub fn iter(&self) -> std::collections::hash_map::Iter<'_, u32, ClientSession> {
        self.by_client.iter()
    }

    pub fn len(&self) -> usize {
        self.by_client.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_client.is_empty()
    }

    pub fn clear(&mut self) {
        self.by_client.clear();
        self.by_player.clear();
    }
}

impl<'a> IntoIterator for &'a ClientTable {
    type Item = (&'a u32, &'a ClientSession);
    type IntoIter = std::collections::hash_map::Iter<'a, u32, ClientSession>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod client_table_tests {
    use super::*;

    fn in_game(client_id: u32, player_object_id: i32) -> ClientSession {
        let (out, _rx) = tokio::sync::mpsc::unbounded_channel();
        ClientSession::InGame(Session {
            client_id,
            out: out.into(),
            addr: "127.0.0.1:0".parse().unwrap(),
            flood: FloodProtectors::new(),
            probes: ProbeLog::default(),
            recipient: None,
            state: InGame {
                account: String::new(),
                session_key: SessionKey::new(0, 0, 0, 0),
                player_object_id,
                account_chars: Vec::new(),
                pending_admin_confirm: None,
                html_actions: Default::default(),
            },
        })
    }

    fn connecting(client_id: u32) -> ClientSession {
        let (out, _rx) = tokio::sync::mpsc::unbounded_channel();
        ClientSession::Connecting(Session::new(client_id, out, "127.0.0.1:0".parse().unwrap()))
    }

    /// The reverse index tracks in-game sessions and only in-game sessions —
    /// a connection that has not reached `InGame` drives no player yet.
    #[test]
    fn indexes_in_game_sessions_and_clears_on_remove() {
        let mut t = ClientTable::new();
        t.insert(1, in_game(1, 100));
        t.insert(2, connecting(2));
        assert_eq!(t.client_of_player(100), Some(1));
        assert_eq!(t.client_of_player(999), None);
        assert_eq!(t.len(), 2);

        t.remove(&1);
        assert_eq!(
            t.client_of_player(100),
            None,
            "index drops with the session"
        );
        assert!(t.get(&1).is_none());
    }

    /// A state transition on the same connection replaces the entry rather
    /// than stranding the old player id.
    #[test]
    fn a_transition_on_one_connection_moves_the_index() {
        let mut t = ClientTable::new();
        t.insert(7, connecting(7));
        assert_eq!(t.client_of_player(100), None);
        t.insert(7, in_game(7, 100));
        assert_eq!(t.client_of_player(100), Some(7));
        // Back out of the world: the player id must not survive.
        t.insert(7, connecting(7));
        assert_eq!(t.client_of_player(100), None);
    }

    /// The relog race: the new connection registers before the dead one is
    /// torn down. Cleaning up the *old* client must not delete the *live*
    /// client's mapping, or the player becomes unreachable for the rest of
    /// their session.
    #[test]
    fn tearing_down_a_replaced_connection_keeps_the_live_mapping() {
        let mut t = ClientTable::new();
        t.insert(1, in_game(1, 100)); // original connection
        t.insert(2, in_game(2, 100)); // relog, same character
        assert_eq!(t.client_of_player(100), Some(2));

        t.remove(&1); // the old connection finally drops
        assert_eq!(
            t.client_of_player(100),
            Some(2),
            "the live connection keeps the mapping"
        );

        t.remove(&2);
        assert_eq!(t.client_of_player(100), None);
    }
}

#[cfg(test)]
mod size_guards {
    use super::*;

    /// `World::clients` holds one [`ClientSession`] per connected client, and
    /// an enum is as big as its largest variant — so every entry used to be
    /// sized for `Entering` (3496 B) even though almost all of them are
    /// `InGame` (408 B). Boxing `Entering` brought the whole enum to 408 B.
    ///
    /// The bound is deliberately loose: it is here to catch a *new* unboxed
    /// bundle-sized field, not to pin the exact layout.
    #[test]
    fn client_session_stays_small() {
        let size = size_of::<ClientSession>();
        assert!(
            size <= 512,
            "ClientSession grew to {size} B — an enum costs its largest \
             variant on every entry in `World::clients`. If a state gained a \
             big field, box that variant like `Entering`."
        );
    }
}
