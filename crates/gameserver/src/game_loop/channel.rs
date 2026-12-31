//! All services send into one channel because the game loop sleeps on it in
//! `recv_timeout`, and `std::sync::mpsc` can block on only one receiver.

use std::sync::Arc;
use std::sync::mpsc::SendError;

use db::DbEvent;
use geo::worker::{PathEvent, PathEventTx};
use network::loginlink::LoginLinkEvent;
use network::{NetEvent, NetEventTx};

pub enum GameEvent {
    Net(NetEvent),
    Login(LoginLinkEvent),
    Db(DbEvent),
    Path(PathEvent),
    Monitor(MonitorRequest),
}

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

/// An `Err` means the game thread is gone; every service treats it as shutdown.
pub type GameEventTx = std::sync::mpsc::Sender<GameEvent>;
pub type GameEventRx = std::sync::mpsc::Receiver<GameEvent>;

type Facade<E> = Arc<dyn Fn(E) -> Result<(), SendError<()>> + Send + Sync>;

fn into_game<E: 'static>(tx: GameEventTx, tag: fn(E) -> GameEvent) -> Facade<E> {
    Arc::new(move |event| tx.send(tag(event)).map_err(|_| SendError(())))
}

pub fn net_event_tx(tx: GameEventTx) -> NetEventTx {
    NetEventTx(into_game(tx, GameEvent::Net))
}

pub fn login_event_tx(tx: GameEventTx) -> network::loginlink::EventTx {
    network::loginlink::EventTx(into_game(tx, GameEvent::Login))
}

pub fn db_event_tx(tx: GameEventTx) -> db::EventTx {
    db::EventTx(into_game(tx, GameEvent::Db))
}

pub fn path_event_tx(tx: GameEventTx) -> PathEventTx {
    PathEventTx(into_game(tx, GameEvent::Path))
}
