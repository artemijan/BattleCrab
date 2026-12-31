//! A connection must authenticate within `UnauthenticatedTimeout` or it is
//! dropped and struck; enough strikes ban the IP. One still waiting on the
//! login server is dropped without a strike, so an outage cannot ban real
//! players.

use commons::number::ToNumber;
use std::net::IpAddr;

use tracing::{info, warn};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;
use db::DbCommand;

const SWEEP_ABOVE: usize = 1024;

pub(crate) fn arm(world: &mut World, client_id: u32) {
    let timeout = world.auth_guard.cfg.unauthenticated_timeout_ms;
    if timeout == 0 {
        return;
    }
    let at = world.tick + ms_to_ticks(timeout);
    world
        .scheduler
        .schedule(at, ScheduledTask::AuthDeadline { client_id });
}

/// Client ids are never reused within a process, so a late deadline cannot hit
/// another client.
pub(crate) fn on_deadline(world: &mut World, client_id: u32) {
    let Some(ClientSession::Connecting(session)) = world.clients.get(&client_id) else {
        return;
    };
    let ip = session.conn.addr.ip();
    let sent_credentials = world
        .login
        .waiting
        .values()
        .any(|w| w.client_id == client_id);
    crate::game_loop::helpers::kick_client(world, client_id);
    if sent_credentials {
        info!(
            "GameServer: client {client_id} ({ip}) still unconfirmed by the login server — dropped."
        );
        return;
    }
    info!("GameServer: client {client_id} ({ip}) did not authenticate in time — dropped.");
    strike(world, ip, commons::util::now_millis());
}

pub(crate) fn strike(world: &mut World, ip: IpAddr, now_ms: i64) {
    let cfg = &world.auth_guard.cfg;
    let limit = cfg.unauthenticated_strikes_before_ban.to_usize();
    if limit == 0 {
        return;
    }
    let since = now_ms - cfg.unauthenticated_strike_window_ms.to_i64();
    let ban_minutes = cfg.unauthenticated_ban_minutes;
    let window_ms = cfg.unauthenticated_strike_window_ms;

    let strikes = &mut world.auth_guard.strikes;
    if strikes.len() > SWEEP_ABOVE {
        strikes.retain(|_, at| at.last().is_some_and(|&t| t > since));
    }
    let at = strikes.entry(ip).or_default();
    at.retain(|&t| t > since);
    at.push(now_ms);
    if at.len() < limit {
        return;
    }
    let count = at.len();
    strikes.remove(&ip);

    let expires_at = if ban_minutes > 0 {
        now_ms + ban_minutes * 60_000
    } else {
        0
    };
    let reason = format!(
        "automatic: {count} connections without authenticating within {} minutes",
        window_ms / 60_000
    );
    warn!("GameServer: banning {ip} — {reason}");
    commons::audit::record(
        commons::audit::Category::GmAudit,
        serde_json::json!({
            "event": "ip_ban",
            "source": "game_server",
            "ip": ip.to_string(),
            "expires_at": (expires_at > 0).then_some(expires_at),
            "reason": reason,
        }),
    );
    let _ = world.db.send(DbCommand::BanIp {
        ip: ip.to_string(),
        expires_at,
        reason,
    });
}
