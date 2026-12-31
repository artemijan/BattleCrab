use std::cell::RefCell;
use std::net::SocketAddr;

use crate::game_loop::client::flood::FloodProtectors;
use crate::game_loop::client::probes::ProbeLog;
use data::model::char_data::CharData;
use network::OutboundTx;
use network::loginlink::SessionKey;

pub struct Connection {
    pub client_id: u32,
    pub out: OutboundTx,
    pub addr: SocketAddr,
    /// Lives on the connection so that bouncing to character select cannot
    /// clear the flood budget.
    pub flood: FloodProtectors,
    /// On the connection, like `flood`, so that the cap survives a bounce to
    /// character select.
    pub probes: ProbeLog,
}

pub struct Session<S> {
    pub conn: Connection,
    pub state: S,
}

impl<S> Session<S> {
    pub fn send(&self, body: impl Into<bytes::Bytes>) {
        let body = body.into();
        tracing::trace!(
            "client {} ← opcode 0x{:02x}{} ({} B)",
            self.conn.client_id,
            body.first().copied().unwrap_or(0),
            if body.first() == Some(&0xFE) && body.len() >= 3 {
                format!(":0x{:04x}", u16::from_le_bytes([body[1], body[2]]))
            } else {
                String::new()
            },
            body.len()
        );
        self.conn.out.send(body);
    }
}

pub struct Connecting;

pub struct Authenticated {
    pub account: String,
    pub session_key: SessionKey,
}

pub struct InLobby {
    pub account: String,
    pub session_key: SessionKey,
    /// Slot = list index. For the list only: a character enters the world from
    /// the row read back at its select, never from this copy, which later saves
    /// leave behind.
    pub chars: Vec<CharData>,
    /// -1 means the most recently played character; 0 is sent after a delete or
    /// restore.
    pub next_active_id: i32,
    pub pending_select: Option<PendingSelect>,
    pub select_requests: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingSelect {
    /// Repeated by the answer, so that the answer to a dropped select is not
    /// taken for the current one's.
    pub request: u32,
    /// By object id: a list reloaded meanwhile may have moved the slots.
    pub char_id: i32,
    /// Items were stored for the character after it was asked for, so the
    /// answer may lack them and it is asked for again.
    pub outdated: bool,
}

impl Session<Connecting> {
    pub fn new(client_id: u32, out: impl Into<OutboundTx>, addr: SocketAddr) -> Self {
        Self {
            conn: Connection {
                client_id,
                out: out.into(),
                addr,
                flood: FloodProtectors::new(),
                probes: ProbeLog::default(),
            },
            state: Connecting,
        }
    }

    #[must_use]
    pub fn into_authenticated(
        self,
        account: String,
        session_key: SessionKey,
    ) -> Session<Authenticated> {
        Session {
            conn: self.conn,
            state: Authenticated {
                account,
                session_key,
            },
        }
    }
}

impl Session<Authenticated> {
    #[must_use]
    pub fn account(&self) -> &str {
        &self.state.account
    }

    #[must_use]
    pub fn into_lobby(self, chars: Vec<CharData>) -> Session<InLobby> {
        Session {
            conn: self.conn,
            state: InLobby {
                account: self.state.account,
                session_key: self.state.session_key,
                chars,
                next_active_id: -1,
                pending_select: None,
                select_requests: 0,
            },
        }
    }
}

impl Session<InLobby> {
    #[must_use]
    pub fn account(&self) -> &str {
        &self.state.account
    }

    #[must_use]
    pub fn play_ok1(&self) -> i32 {
        self.state.session_key.play_ok1
    }

    #[must_use]
    pub fn char_at(&self, slot: i32) -> Option<&CharData> {
        usize::try_from(slot)
            .ok()
            .and_then(|i| self.state.chars.get(i))
    }

    pub fn set_chars(&mut self, chars: Vec<CharData>) {
        self.state.chars = chars;
    }

    #[must_use]
    pub fn into_entering(self, player: data::model::PlayerData) -> Session<Entering> {
        let selected = player.player.object_id;
        let account_chars = self
            .state
            .chars
            .iter()
            .filter(|c| c.object_id != selected)
            .map(|c| (c.object_id, c.name.clone()))
            .collect();
        Session {
            conn: self.conn,
            state: Entering {
                account: self.state.account,
                session_key: self.state.session_key,
                player,
                account_chars,
            },
        }
    }
}

pub struct Entering {
    pub account: String,
    pub session_key: SessionKey,
    pub player: data::model::PlayerData,
    pub account_chars: Vec<(i32, String)>,
}

pub struct InGame {
    pub account: String,
    pub session_key: SessionKey,
    pub player_object_id: i32,
    pub account_chars: Vec<(i32, String)>,
    pub pending_admin_confirm: Option<String>,
    /// In a `RefCell` because pages are recorded through the `&World` send
    /// path; boxed to keep the `InGame` variant small.
    pub html_actions: std::cell::RefCell<Box<network::html_actions::HtmlActionCache>>,
}

impl Session<Entering> {
    #[must_use]
    pub fn account(&self) -> &str {
        &self.state.account
    }
    #[must_use]
    pub fn play_ok1(&self) -> i32 {
        self.state.session_key.play_ok1
    }
    #[must_use]
    pub fn player(&self) -> &data::model::PlayerData {
        &self.state.player
    }

    #[must_use]
    pub fn into_ingame(self) -> (Session<InGame>, data::model::PlayerData) {
        let object_id = self.state.player.player.object_id;
        let session = Session {
            conn: self.conn,
            state: InGame {
                account: self.state.account,
                session_key: self.state.session_key,
                player_object_id: object_id,
                account_chars: self.state.account_chars,
                pending_admin_confirm: None,
                html_actions: RefCell::default(),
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

    pub fn account_chars(&self) -> &[(i32, String)] {
        &self.state.account_chars
    }

    pub fn set_admin_confirm(&mut self, command: String) {
        self.state.pending_admin_confirm = Some(command);
    }

    pub fn take_admin_confirm(&mut self) -> Option<String> {
        self.state.pending_admin_confirm.take()
    }

    pub fn into_authenticated(self) -> Session<Authenticated> {
        Session {
            conn: self.conn,
            state: Authenticated {
                account: self.state.account,
                session_key: self.state.session_key,
            },
        }
    }
}

/// `Entering` is boxed: it is far the largest state, and every entry of the
/// client table would pay its size.
pub enum ClientSession {
    Connecting(Session<Connecting>),
    Authenticated(Session<Authenticated>),
    InLobby(Session<InLobby>),
    Entering(Box<Session<Entering>>),
    InGame(Session<InGame>),
}

macro_rules! in_any_state {
    ($client:expr, $session:ident => $act:expr) => {
        match $client {
            ClientSession::Connecting($session) => $act,
            ClientSession::Authenticated($session) => $act,
            ClientSession::InLobby($session) => $act,
            ClientSession::Entering($session) => $act,
            ClientSession::InGame($session) => $act,
        }
    };
}

impl ClientSession {
    fn conn(&self) -> &Connection {
        in_any_state!(self, s => &s.conn)
    }

    fn conn_mut(&mut self) -> &mut Connection {
        in_any_state!(self, s => &mut s.conn)
    }

    pub fn client_id(&self) -> u32 {
        self.conn().client_id
    }

    pub fn addr(&self) -> SocketAddr {
        self.conn().addr
    }

    pub fn out(&self) -> &OutboundTx {
        &self.conn().out
    }

    pub fn flood_mut(&mut self) -> &mut FloodProtectors {
        &mut self.conn_mut().flood
    }

    pub fn probes_mut(&mut self) -> &mut ProbeLog {
        &mut self.conn_mut().probes
    }

    pub fn html_actions(
        &self,
    ) -> Option<&std::cell::RefCell<Box<network::html_actions::HtmlActionCache>>> {
        match self {
            ClientSession::InGame(s) => Some(&s.state.html_actions),
            _ => None,
        }
    }

    pub fn account(&self) -> Option<&str> {
        match self {
            ClientSession::Connecting(_) => None,
            ClientSession::Authenticated(s) => Some(s.account()),
            ClientSession::InLobby(s) => Some(s.account()),
            ClientSession::Entering(s) => Some(s.account()),
            ClientSession::InGame(s) => Some(s.account()),
        }
    }

    pub fn send(&self, body: impl Into<bytes::Bytes>) {
        let body = body.into();
        in_any_state!(self, s => s.send(body));
    }

    pub fn outbound(&self) -> OutboundTx {
        self.out().clone()
    }
}

/// The player-id index is maintained only by `insert` and `remove`, so the two
/// maps cannot drift.
#[derive(Default)]
pub struct ClientTable {
    by_client: rustc_hash::FxHashMap<u32, ClientSession>,
    by_player: rustc_hash::FxHashMap<i32, u32>,
}

impl ClientTable {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn player_of(session: &ClientSession) -> Option<i32> {
        match session {
            ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        }
    }

    #[must_use]
    pub fn client_of_player(&self, player_object_id: i32) -> Option<u32> {
        self.by_player.get(&player_object_id).copied()
    }

    #[must_use]
    pub fn session_of_player(&self, player_object_id: i32) -> Option<&ClientSession> {
        self.client_of_player(player_object_id)
            .and_then(|cid| self.get(&cid))
    }

    pub fn insert(&mut self, client_id: u32, session: ClientSession) -> Option<ClientSession> {
        let new_player = Self::player_of(&session);
        let previous = self.by_client.insert(client_id, session);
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

    /// Drops the reverse entry only while it still points at `client_id`: a
    /// relog can register the new connection before the old one is torn down.
    fn unindex(&mut self, player: i32, client_id: u32) {
        if self.by_player.get(&player) == Some(&client_id) {
            self.by_player.remove(&player);
        }
    }

    #[must_use]
    pub fn get(&self, client_id: &u32) -> Option<&ClientSession> {
        self.by_client.get(client_id)
    }

    /// Callers must not change which player the session drives; that goes
    /// through `remove` and `insert`.
    pub fn get_mut(&mut self, client_id: &u32) -> Option<&mut ClientSession> {
        self.by_client.get_mut(client_id)
    }

    #[must_use]
    pub fn contains_key(&self, client_id: &u32) -> bool {
        self.by_client.contains_key(client_id)
    }

    #[must_use]
    pub fn values(&self) -> std::collections::hash_map::Values<'_, u32, ClientSession> {
        self.by_client.values()
    }

    pub fn values_mut(&mut self) -> std::collections::hash_map::ValuesMut<'_, u32, ClientSession> {
        self.by_client.values_mut()
    }

    #[must_use]
    pub fn iter(&self) -> std::collections::hash_map::Iter<'_, u32, ClientSession> {
        self.by_client.iter()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_client.len()
    }

    #[must_use]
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
    use std::cell::RefCell;

    fn in_game(client_id: u32, player_object_id: i32) -> ClientSession {
        let (out, _rx) = tokio::sync::mpsc::unbounded_channel();
        ClientSession::InGame(Session {
            conn: Connection {
                client_id,
                out: out.into(),
                addr: "127.0.0.1:0".parse().unwrap(),
                flood: FloodProtectors::new(),
                probes: ProbeLog::default(),
            },
            state: InGame {
                account: String::new(),
                session_key: SessionKey::new(0, 0, 0, 0),
                player_object_id,
                account_chars: Vec::new(),
                pending_admin_confirm: None,
                html_actions: RefCell::default(),
            },
        })
    }

    fn connecting(client_id: u32) -> ClientSession {
        let (out, _rx) = tokio::sync::mpsc::unbounded_channel();
        ClientSession::Connecting(Session::new(client_id, out, "127.0.0.1:0".parse().unwrap()))
    }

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

    #[test]
    fn a_transition_on_one_connection_moves_the_index() {
        let mut t = ClientTable::new();
        t.insert(7, connecting(7));
        assert_eq!(t.client_of_player(100), None);
        t.insert(7, in_game(7, 100));
        assert_eq!(t.client_of_player(100), Some(7));
        t.insert(7, connecting(7));
        assert_eq!(t.client_of_player(100), None);
    }

    #[test]
    fn tearing_down_a_replaced_connection_keeps_the_live_mapping() {
        let mut t = ClientTable::new();
        t.insert(1, in_game(1, 100));
        t.insert(2, in_game(2, 100));
        assert_eq!(t.client_of_player(100), Some(2));

        t.remove(&1);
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
