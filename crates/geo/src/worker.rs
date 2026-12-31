//! The path-worker service (`THREADING_MODEL` §1): pathfinding runs off
//! the game thread on one dedicated worker that shares the read-only geodata
//! (`Arc<GeoEngine>`). Java calls `PathFinding.findPath` synchronously
//! inside `Creature.moveToLocation`; here the game thread sends a
//! [`PathRequest`] and picks the [`PathEvent`] up on a later tick — same
//! request → next-tick-result split as the DB thread (`db.rs`).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

use tracing::info;

use super::GeoEngine;
use super::path::find_path;
use data::config::geoengine::PathConfig;

/// One `findPath` call. `seq` pairs the reply with the newest request for an
/// object — the game thread bumps it per request and drops stale replies
/// (the player may have clicked elsewhere while the search ran).
#[derive(Debug)]
pub struct PathRequest {
    pub seq: u64,
    pub client_id: u32,
    pub object_id: i32,
    pub from: (i32, i32, i32),
    /// The original (pre-clamp) destination — Java passes
    /// `originalX/Y/Z` to `findPath`.
    pub to: (i32, i32, i32),
    /// Java `playable`: full postfilter for players, one pass for AI.
    pub playable: bool,
    /// The mover `isAttackable()`: with no path, Java searches a 500-unit
    /// grid around the way for the reachable point nearest the destination.
    pub attackable: bool,
    /// Whose doors block the way: the mover's instance, 0 the world.
    pub instance: i32,
}

/// The reply: the request context echoed back plus the route (world
/// coordinates), `None` when no path exists.
#[derive(Debug)]
pub struct PathEvent {
    pub seq: u64,
    pub client_id: u32,
    pub object_id: i32,
    pub to: (i32, i32, i32),
    pub path: Option<Vec<(i32, i32, i32)>>,
}

pub type PathReqTx = Sender<PathRequest>;
pub type PathReqRx = Receiver<PathRequest>;

/// Sender facade for the path worker's share of the unified service→game
/// channel (`events::GameEvent`); a send wakes the sleeping game
/// loop, so a route reply reaches its mover the moment the search finishes.
///
/// The field is the boot's push into that channel, built by
/// `events::path_event_tx`, which tags each event with its service.
#[derive(Clone)]
pub struct PathEventTx(
    pub  std::sync::Arc<
        dyn Fn(PathEvent) -> Result<(), std::sync::mpsc::SendError<()>> + Send + Sync,
    >,
);

impl PathEventTx {
    /// Hands an answer to the game thread.
    ///
    /// # Errors
    ///
    /// When the game thread is gone; the worker exits on it.
    pub fn send(&self, event: PathEvent) -> Result<(), std::sync::mpsc::SendError<()>> {
        self.0(event)
    }
}

/// `Creature.moveToLocation`'s no-path fallback for an `Attackable`: over a
/// 500-unit grid spanning the way (widened by the larger side, at most 500),
/// each point nearer the destination than the best so far is tried with a
/// one-pass search to the destination's z. The nearest reachable point and
/// its route, `None` when none is reachable. A search per grid point, on the
/// worker thread.
fn attackable_grid_search(
    geo: super::GeoView<'_>,
    cfg: &PathConfig,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
) -> Option<(Vec<(i32, i32, i32)>, i32, i32)> {
    let (cur_x, cur_y, _) = from;
    let (original_x, original_y, original_z) = to;
    let (mut x_min, mut x_max) = (cur_x.min(original_x), cur_x.max(original_x));
    let (mut y_min, mut y_max) = (cur_y.min(original_y), cur_y.max(original_y));
    let max_diff = (x_max - x_min).max(y_max - y_min).min(500);
    x_min -= max_diff;
    x_max += max_diff;
    y_min -= max_diff;
    y_max += max_diff;
    let mut best: Option<(Vec<(i32, i32, i32)>, i32, i32)> = None;
    let mut short_distance = f64::MAX;
    let mut sx = x_min;
    while sx < x_max {
        let mut sy = y_min;
        while sy < y_max {
            let distance = f64::from(sx - original_x).hypot(f64::from(sy - original_y));
            if distance < short_distance
                && let Some(path) = find_path(geo, cfg, from, (sx, sy, original_z), false)
                && path.len() > 1
            {
                short_distance = distance;
                best = Some((path, sx, sy));
            }
            sy += 500;
        }
        sx += 500;
    }
    best
}

/// Spawn the path-worker thread. It exits when every request sender is gone
/// (the game thread dropping `World` on shutdown closes the channel); replies
/// to an already-stopped game thread are silently dropped.
///
/// # Panics
///
/// When the system gives no thread for it.
pub fn spawn(
    geo: Arc<GeoEngine>,
    cfg: PathConfig,
    req_rx: PathReqRx,
    event_tx: PathEventTx,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("path-worker".to_string())
        .spawn(move || {
            info!("PathWorker: started.");
            while let Ok(req) = req_rx.recv() {
                let PathRequest {
                    seq,
                    client_id,
                    object_id,
                    from,
                    to,
                    playable,
                    attackable,
                    instance,
                } = req;
                let view = geo.within(instance);
                let mut path = find_path(view, &cfg, from, to, playable);
                let mut to = to;
                if attackable
                    && path.as_ref().is_none_or(|p| p.len() <= 1)
                    && let Some((grid_path, x, y)) = attackable_grid_search(view, &cfg, from, to)
                {
                    path = Some(grid_path);
                    to = (x, y, to.2);
                }
                if event_tx
                    .send(PathEvent {
                        seq,
                        client_id,
                        object_id,
                        to,
                        path,
                    })
                    .is_err()
                {
                    break;
                }
            }
            info!("PathWorker: stopped.");
        })
        .expect("failed to spawn path worker")
}
