//! `/admin/ip-bans` — the IP ban list on the Audit page (`docs/MONITORING.md`
//! §10). Admin-only like the rest of `/admin`.
//!
//! A ban is enforced by the login server, which checks `ip_bans` on every new
//! connection: it stops new logins, not connections already open. That is
//! what `disconnect` on a new ban is for — it closes every connection the ban
//! covers, on both servers, through the monitor channel.
//!
//! Every change lands in the GM audit log with the acting admin.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::db::ip_bans::{self, BanFields, IpBan};
use crate::error::{ApiError, ApiResult};
use crate::routes::require_admin;
use crate::state::AppState;

/// The column's width.
const MAX_REASON_CHARS: usize = 255;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", axum::routing::get(list).post(create))
        .route("/{ip}", axum::routing::put(update).delete(remove))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListResponse {
    /// The dashboard's clock, so the page tells expired from active against
    /// the clock the login server uses rather than the viewer's.
    now_ms: i64,
    bans: Vec<IpBan>,
}

async fn list(State(app): State<AppState>, headers: HeaderMap) -> ApiResult<Json<ListResponse>> {
    require_admin(&app, &headers).await?;
    Ok(Json(ListResponse {
        now_ms: commons::util::now_millis(),
        bans: ip_bans::list(&app.db).await?,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BanRequest {
    pub ip: String,
    /// Epoch ms; absent or `null` bans for good.
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub reason: String,
}

/// Normalizes and checks what an admin typed. The address must be an IP —
/// a trailing `.0` octet widens it to a subnet — and
/// a timed ban must end in the future.
fn fields(body: &BanRequest, now: i64) -> ApiResult<BanFields> {
    let ip = body
        .ip
        .trim()
        .parse::<std::net::IpAddr>()
        .map_err(|_| ApiError::BadRequest(format!("{:?} is not an IP address", body.ip.trim())))?
        .to_string();
    let reason = body.reason.trim().to_string();
    if reason.chars().count() > MAX_REASON_CHARS {
        return Err(ApiError::BadRequest(format!(
            "the reason must be at most {MAX_REASON_CHARS} characters"
        )));
    }
    let expires_at = match body.expires_at {
        None | Some(0) => None,
        Some(at) if at <= now => {
            return Err(ApiError::BadRequest(
                "the ban would already have expired".into(),
            ));
        }
        Some(at) => Some(at),
    };
    Ok(BanFields {
        ip,
        expires_at,
        reason,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRequest {
    #[serde(flatten)]
    pub ban: BanRequest,
    /// Also close every connection the ban covers, right now.
    #[serde(default)]
    pub disconnect: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateResponse {
    ban: IpBan,
    /// Connections closed because of `disconnect`.
    disconnected: usize,
    /// Servers that could not be asked to disconnect, with why. Non-empty
    /// means someone the ban covers may still be connected.
    disconnect_errors: Vec<String>,
}

fn audit(event: &str, admin: &str, details: serde_json::Value) {
    let mut record = serde_json::json!({
        "event": event,
        "source": "dashboard",
        "admin": admin,
    });
    if let (Some(record), serde_json::Value::Object(details)) = (record.as_object_mut(), details) {
        record.extend(details);
    }
    commons::audit::record(commons::audit::Category::GmAudit, record);
}

async fn create(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateRequest>,
) -> ApiResult<(StatusCode, Json<CreateResponse>)> {
    let actor = require_admin(&app, &headers).await?;
    let now = commons::util::now_millis();
    let fields = fields(&body.ban, now)?;
    let ban = ip_bans::upsert(&app.db, &fields, actor.subject(), now).await?;

    let (mut disconnected, mut disconnect_errors) = (Vec::new(), Vec::new());
    if body.disconnect {
        match &app.monitor {
            Some(m) => {
                let summary = m.kick_covered(&ban.ip).await;
                disconnected = summary.kicked;
                disconnect_errors = summary.errors;
            }
            None => disconnect_errors
                .push("server monitoring is disabled, so nobody could be disconnected".into()),
        }
    }

    tracing::info!(
        admin = %actor.subject(),
        ip = %ban.ip,
        disconnected = disconnected.len(),
        "admin: banned an IP address"
    );
    audit(
        "ip_ban",
        actor.subject(),
        serde_json::json!({
            "ip": ban.ip,
            "expires_at": ban.expires_at,
            "reason": ban.reason,
            "disconnected": disconnected
                .iter()
                .map(|c| serde_json::json!({
                    "service": c.service,
                    "client_id": c.id,
                    "ip": c.ip,
                    "account": c.account,
                }))
                .collect::<Vec<_>>(),
        }),
    );
    Ok((
        StatusCode::CREATED,
        Json(CreateResponse {
            ban,
            disconnected: disconnected.len(),
            disconnect_errors,
        }),
    ))
}

async fn update(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(ip): Path<String>,
    Json(body): Json<BanRequest>,
) -> ApiResult<Json<IpBan>> {
    let actor = require_admin(&app, &headers).await?;
    let now = commons::util::now_millis();
    let fields = fields(&body, now)?;
    let ban = ip_bans::update(&app.db, &ip, &fields, actor.subject(), now).await?;
    tracing::info!(admin = %actor.subject(), ip = %ip, "admin: edited an IP ban");
    audit(
        "ip_ban_edit",
        actor.subject(),
        serde_json::json!({
            "ip": ip,
            "new_ip": ban.ip,
            "expires_at": ban.expires_at,
            "reason": ban.reason,
        }),
    );
    Ok(Json(ban))
}

async fn remove(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(ip): Path<String>,
) -> ApiResult<StatusCode> {
    let actor = require_admin(&app, &headers).await?;
    ip_bans::delete(&app.db, &ip).await?;
    tracing::info!(admin = %actor.subject(), ip = %ip, "admin: lifted an IP ban");
    audit("ip_unban", actor.subject(), serde_json::json!({ "ip": ip }));
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `body` as a browser sends it, checked at time `now`.
    fn check(body: serde_json::Value, now: i64) -> ApiResult<BanFields> {
        fields(&serde_json::from_value(body).unwrap(), now)
    }

    #[test]
    fn addresses_are_parsed_and_normalized() {
        for (typed, ip) in [
            (" 10.0.0.1 ", "10.0.0.1"),
            ("10.1.0.0", "10.1.0.0"),
            ("0:0:0:0:0:0:0:1", "::1"),
        ] {
            assert_eq!(
                check(json!({ "ip": typed }), 0).unwrap().ip,
                ip,
                "{typed:?}"
            );
        }
        for typed in ["10.1.*", ""] {
            assert!(check(json!({ "ip": typed }), 0).is_err(), "{typed:?}");
        }
    }

    #[test]
    fn a_timed_ban_must_end_in_the_future() {
        let ending = |at: i64| check(json!({ "ip": "1.2.3.4", "expiresAt": at }), 100);
        assert_eq!(ending(0).unwrap().expires_at, None);
        assert_eq!(ending(101).unwrap().expires_at, Some(101));
        assert!(ending(100).is_err());
    }

    #[test]
    fn the_reason_fits_its_column() {
        let because = |reason: String| check(json!({ "ip": "1.2.3.4", "reason": reason }), 0);
        assert!(because("é".repeat(255)).is_ok());
        assert!(because("a".repeat(256)).is_err());
    }
}
