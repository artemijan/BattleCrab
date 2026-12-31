//! Port of `FloodProtectedListener`/`GameServerListener`: accepts GS
//! connections with per-IP flood protection. The rules themselves live in
//! [`crate::net_flood`], shared with the client listener.

use std::sync::Arc;

use tracing::warn;

use crate::context::LoginContext;
use crate::gs_link::connection;
use crate::net_flood::ConnectionFloodGuard;

/// The address to listen on for `LoginHostname`, where `*` means every
/// interface. Anyone who can reach this port can try to register as a game
/// server, so it follows the rule of the internal channels: loopback or a
/// private address, or the login server does not start. Java listens anywhere.
///
/// # Errors
///
/// When the address is a public one, with a text for the log.
pub fn bind_host(configured: &str, port: u16) -> Result<&str, String> {
    let host = if configured == "*" {
        "0.0.0.0"
    } else {
        configured
    };
    commons::network::internal::check_bind(host, port)
        .map_err(|e| format!("LoginHostname = {configured} in Server.ini: {e}"))?;
    Ok(host)
}

pub async fn accept_loop(ctx: Arc<LoginContext>, listener: tokio::net::TcpListener) {
    let guard = ConnectionFloodGuard::new();

    loop {
        let Ok((stream, addr)) = listener.accept().await else {
            continue;
        };
        let ip = addr.ip().to_string();

        if !guard.accept(&ip, &ctx.config).await {
            drop(stream);
            continue;
        }

        let ctx = ctx.clone();
        let guard = guard.clone();
        tokio::spawn(async move {
            // In a task of its own, so that a panic in it still gives the slot
            // back.
            let link = tokio::spawn(connection::handle(ctx, stream, ip.clone()));
            if let Err(e) = link.await {
                warn!("GameServer connection from {ip} failed: {e}");
            }
            guard.release(&ip).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::bind_host;

    #[test]
    fn game_servers_are_only_listened_for_on_a_private_address() {
        for ok in ["127.0.0.1", "10.0.0.2", "192.168.1.10", "100.64.0.1"] {
            assert_eq!(bind_host(ok, 9014).unwrap(), ok);
        }
        for bad in ["*", "0.0.0.0", "203.0.113.9"] {
            let err = bind_host(bad, 9014).unwrap_err();
            assert!(err.contains("LoginHostname"), "{bad}: {err}");
        }
    }
}
