use std::time::Duration;

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use tokio::io::AsyncReadExt;

use crate::error::ApiResult;
use crate::state::AppState;

const PROBE_TIMEOUT: Duration = Duration::from_millis(500);

/// Caps the body: a wedged process on that port could stream forever.
const MAX_PROBE_BYTES: u64 = 64 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub online: bool,
    /// The login server's live view, not `characters.online`, whose rows
    /// survive a crash.
    pub players_online: i64,
    pub servers: Vec<GameServerStatus>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameServerStatus {
    pub id: i64,
    pub name: String,
    pub up: bool,
    pub players: i64,
    pub max_players: i64,
}

/// # Errors
///
/// Never: a server that does not answer is shown as down.
pub async fn status(State(app): State<AppState>) -> ApiResult<Json<ServerStatus>> {
    let servers = probe(&app.config.status_channel_address).await;
    // `online` needs a linked game server: a reachable login server alone lets
    // nobody in.
    let online = servers.iter().any(|s| s.up);
    let players_online = servers.iter().filter(|s| s.up).map(|s| s.players).sum();
    Ok(Json(ServerStatus {
        online,
        players_online,
        servers,
    }))
}

/// Every failure reads as offline, never a 500.
async fn probe(address: &str) -> Vec<GameServerStatus> {
    if address.trim().is_empty() {
        return Vec::new();
    }
    let read = async {
        let stream = tokio::net::TcpStream::connect(address).await.ok()?;
        let mut buf = Vec::new();
        stream
            .take(MAX_PROBE_BYTES)
            .read_to_end(&mut buf)
            .await
            .ok()?;
        serde_json::from_slice::<serde_json::Value>(&buf).ok()
    };
    let Ok(Some(body)) = tokio::time::timeout(PROBE_TIMEOUT, read).await else {
        return Vec::new();
    };
    parse_servers(&body)
}

pub(crate) fn parse_servers(body: &serde_json::Value) -> Vec<GameServerStatus> {
    let Some(rows) = body.get("servers").and_then(|s| s.as_array()) else {
        return Vec::new();
    };
    rows.iter()
        .map(|r| GameServerStatus {
            id: r.get("id").and_then(serde_json::Value::as_i64).unwrap_or(0),
            name: r
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            up: r
                .get("up")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            players: r
                .get("players")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
            max_players: r
                .get("maxPlayers")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
        })
        .collect()
}

pub async fn health() -> &'static str {
    "ok"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every getter defaults, so a renamed field degrades to `up: false`
    /// instead of erroring; this test catches it.
    #[test]
    fn a_snapshot_line_parses_into_per_server_status() {
        let line = r#"{"login":"up","servers":[
            {"id":1,"name":"Bartz","up":true,"players":42,"maxPlayers":2000},
            {"id":2,"name":"Sieghardt","up":false,"players":7,"maxPlayers":1000}
        ]}"#;
        let body: serde_json::Value = serde_json::from_str(line).unwrap();
        let servers = parse_servers(&body);
        let read: Vec<_> = servers
            .iter()
            .map(|s| (s.id, s.name.as_str(), s.up, s.players, s.max_players))
            .collect();
        assert_eq!(
            read,
            [
                (1, "Bartz", true, 42, 2000),
                (2, "Sieghardt", false, 7, 1000)
            ]
        );
    }

    #[test]
    fn a_malformed_snapshot_reports_offline() {
        for line in [r"{}", r#"{"servers":"nope"}"#, r#"{"servers":[{}]}"#] {
            let body: serde_json::Value = serde_json::from_str(line).unwrap();
            let servers = parse_servers(&body);
            assert!(!servers.iter().any(|s| s.up), "{line} must not read as up");
        }
    }
}
