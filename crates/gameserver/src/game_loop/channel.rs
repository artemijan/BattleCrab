//! The unified service→game channel (`THREADING_MODEL` §1–2).
//!
//! Every service that reports to the game thread — the connection tasks, the
//! login-link task, the DB thread, the path worker — sends one [`GameEvent`]
//! variant into a single `std::sync::mpsc` channel. One channel instead of
//! four because the game loop *sleeps on it*: between tick boundaries the game
//! thread blocks in `recv_timeout` on this receiver, so any service event
//! wakes it and is handled the moment it arrives instead of waiting out the
//! tick sleep. Four separate channels would leave three of them able to sit
//! unnoticed until the boundary, since `std::sync::mpsc` can only block on one
//! receiver at a time.
//!
//! Services never see this type on the send side: each keeps its own typed
//! sender facade ([`network::NetEventTx`], [`db::EventTx`],
//! [`network::loginlink::EventTx`], [`geo::worker::PathEventTx`]),
//! which this module builds around a clone of the one sender ([`net_event_tx`]
//! and its siblings) so the facade itself never names `GameEvent`. A service
//! cannot send another service's events, and every send still lands on the
//! same channel in the order it was made.

use std::sync::Arc;
use std::sync::mpsc::SendError;

use db::DbEvent;
use geo::worker::{PathEvent, PathEventTx};
use network::loginlink::LoginLinkEvent;
use network::{NetEvent, NetEventTx};

/// One event from any service, tagged by source. Matched apart again in
/// `game_loop::net::handle_game_event`, which routes each variant to the same
/// handler the per-service drains used to call.
pub enum GameEvent {
    Net(NetEvent),
    Login(LoginLinkEvent),
    Db(DbEvent),
    Path(PathEvent),
    /// The monitor channel asking for the live client list, or to kick one
    /// client (`docs/MONITORING.md` §10). Answered from the game thread, which
    /// owns the sessions.
    Monitor(MonitorRequest),
}

/// What the monitor channel asks of the game thread.
pub enum MonitorRequest {
    Clients(tokio::sync::oneshot::Sender<Vec<commons::monitor::clients::ClientRecord>>),
    /// Close client `id` if it is the connection that opened at
    /// `connected_ms`; answers whether it did.
    Kick {
        id: u64,
        connected_ms: u64,
        reply: tokio::sync::oneshot::Sender<bool>,
    },
}

/// Sender side. Cloned into each service's typed facade; sends are
/// non-blocking (the channel is unbounded) and an `Err` means the game thread
/// is gone, which every service treats as shutdown.
pub type GameEventTx = std::sync::mpsc::Sender<GameEvent>;
/// Receiver side, owned by the game loop, which drains it at the tick
/// boundary and sleeps on it (`recv_timeout`) in between.
pub type GameEventRx = std::sync::mpsc::Receiver<GameEvent>;

/// A service's typed sender.
type Facade<E> = Arc<dyn Fn(E) -> Result<(), SendError<()>> + Send + Sync>;

/// The facade over `tx` that sends each event as `tag` makes it a [`GameEvent`].
fn into_game<E: 'static>(tx: GameEventTx, tag: fn(E) -> GameEvent) -> Facade<E> {
    Arc::new(move |event| tx.send(tag(event)).map_err(|_| SendError(())))
}

/// The network's facade over `tx`: each [`NetEvent`] goes in as
/// [`GameEvent::Net`].
pub fn net_event_tx(tx: GameEventTx) -> NetEventTx {
    NetEventTx(into_game(tx, GameEvent::Net))
}

/// The login-link's facade over `tx`: each [`LoginLinkEvent`] goes in as
/// [`GameEvent::Login`].
pub fn login_event_tx(tx: GameEventTx) -> network::loginlink::EventTx {
    network::loginlink::EventTx(into_game(tx, GameEvent::Login))
}

/// The DB thread's facade over `tx`: each [`DbEvent`] goes in as
/// [`GameEvent::Db`].
pub fn db_event_tx(tx: GameEventTx) -> db::EventTx {
    db::EventTx(into_game(tx, GameEvent::Db))
}

/// The path worker's facade over `tx`: each [`PathEvent`] goes in as
/// [`GameEvent::Path`].
pub fn path_event_tx(tx: GameEventTx) -> PathEventTx {
    PathEventTx(into_game(tx, GameEvent::Path))
}
