use commons::number::ToNumber;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ApiResult};
use crate::monitor::store::{self, Buckets, Column};
use crate::monitor::{self, Monitor, TargetStatus};
use crate::routes::{audit_admin, require_admin};
use crate::state::AppState;

const DEFAULT_RANGE_MS: i64 = 3_600_000;
const DEFAULT_MAX_POINTS: i64 = 500;
const MAX_MAX_POINTS: i64 = 2000;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/services", axum::routing::get(services))
        .route("/series", axum::routing::get(series))
        .route("/clients", axum::routing::get(clients))
        .route("/clients/disconnect", axum::routing::post(disconnect))
}

async fn monitor(app: &AppState, headers: &HeaderMap) -> ApiResult<Arc<Monitor>> {
    require_admin(app, headers).await?;
    app.monitor
        .clone()
        .ok_or(ApiError::Unavailable("server monitoring is disabled"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ServicesResponse {
    services: Vec<ServiceView>,
    poll_seconds: u64,
    retention_days: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceView {
    #[serde(flatten)]
    status: TargetStatus,
    uptime_seconds: Option<i64>,
}

async fn services(
    State(app): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<ServicesResponse>> {
    let m = monitor(&app, &headers).await?;
    let now = commons::util::now_millis();
    let services = m
        .statuses()
        .into_iter()
        .map(|status| ServiceView {
            uptime_seconds: status
                .started_ms
                .filter(|_| status.up)
                .map(|s| (now - s).max(0) / 1000),
            status,
        })
        .collect();
    Ok(Json(ServicesResponse {
        services,
        poll_seconds: m.poll_seconds,
        retention_days: m.retention_days,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeQuery {
    pub service: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub metrics: Option<String>,
    pub max_points: Option<i64>,
}

#[derive(Debug, PartialEq)]
struct Window {
    from: i64,
    to: i64,
    bucket_ms: i64,
}

fn window(q: &RangeQuery, now: i64, retention_days: u64) -> ApiResult<Window> {
    let to = q.to.unwrap_or(now);
    let from = q.from.unwrap_or(to - DEFAULT_RANGE_MS);
    if from >= to {
        return Err(ApiError::BadRequest("`from` must be before `to`".into()));
    }
    let max_range = (retention_days.to_i64() + 1) * 86_400_000;
    if to - from > max_range {
        return Err(ApiError::BadRequest(format!(
            "range is limited to {} days",
            retention_days + 1
        )));
    }
    let max_points = q.max_points.unwrap_or(DEFAULT_MAX_POINTS);
    if !(2..=MAX_MAX_POINTS).contains(&max_points) {
        return Err(ApiError::BadRequest(format!(
            "`maxPoints` must be between 2 and {MAX_MAX_POINTS}"
        )));
    }
    Ok(Window {
        from,
        to,
        bucket_ms: monitor::bucket_ms(to - from, max_points),
    })
}

fn metrics(raw: Option<&str>) -> ApiResult<Vec<&'static Column>> {
    let Some(raw) = raw.filter(|r| !r.trim().is_empty()) else {
        return Ok(store::COLUMNS.iter().collect());
    };
    raw.split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|name| {
            store::column(name).ok_or_else(|| {
                let valid: Vec<&str> = store::COLUMNS.iter().map(|c| c.name).collect();
                ApiError::BadRequest(format!(
                    "unknown metric {name:?}; valid: {}",
                    valid.join(", ")
                ))
            })
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SeriesResponse {
    service: String,
    from: i64,
    to: i64,
    bucket_ms: i64,
    aggregation: std::collections::BTreeMap<&'static str, &'static str>,
    #[serde(flatten)]
    buckets: Buckets,
}

async fn series(
    State(app): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RangeQuery>,
) -> ApiResult<Json<SeriesResponse>> {
    let m = monitor(&app, &headers).await?;
    let service = q
        .service
        .as_deref()
        .ok_or_else(|| ApiError::BadRequest("`service` is required".into()))?;
    if !m.is_target(service) {
        return Err(ApiError::NotFound);
    }
    let w = window(&q, commons::util::now_millis(), m.retention_days)?;
    let cols = metrics(q.metrics.as_deref())?;
    let buckets =
        m.db.series(service, w.from, w.to, w.bucket_ms, &cols)
            .await?;
    Ok(Json(SeriesResponse {
        service: service.to_string(),
        from: w.from,
        to: w.to,
        bucket_ms: w.bucket_ms,
        aggregation: cols
            .iter()
            .map(|c| {
                (
                    c.name,
                    match c.agg {
                        store::Agg::Sum => "sum",
                        store::Agg::Max => "max",
                    },
                )
            })
            .collect(),
        buckets,
    }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientsResponse {
    now_ms: i64,
    clients: Vec<commons::monitor::clients::ClientRecord>,
    sources: Vec<monitor::TargetAnswer>,
}

/// No audit record: the page polls every few seconds and would bury the GM
/// audit log.
async fn clients(
    State(app): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<ClientsResponse>> {
    let m = monitor(&app, &headers).await?;
    let (clients, sources) = m.clients().await;
    Ok(Json(ClientsResponse {
        now_ms: commons::util::now_millis(),
        clients,
        sources,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectRequest {
    pub service: String,
    pub id: u64,
    /// Names the connection together with `id`: a list from before a server
    /// restart must not kick whoever holds that id now.
    pub connected_ms: u64,
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
}

/// 204 closed, 404 already gone, 502 when the server could not be asked.
async fn disconnect(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<DisconnectRequest>,
) -> ApiResult<StatusCode> {
    let actor = require_admin(&app, &headers).await?;
    let m = app
        .monitor
        .clone()
        .ok_or(ApiError::Unavailable("server monitoring is disabled"))?;
    let kicked = m
        .kick(&body.service, body.id, body.connected_ms)
        .await
        .ok_or(ApiError::NotFound)?
        .map_err(|e| ApiError::Upstream(format!("{} did not answer: {e}", body.service)))?;
    if !kicked {
        return Err(ApiError::NotFound);
    }
    tracing::info!(
        admin = %actor.subject(),
        service = %body.service,
        id = body.id,
        "admin: disconnected a client"
    );
    audit_admin(
        "disconnect_client",
        &actor,
        serde_json::json!({
            "service": body.service,
            "client_id": body.id,
            "ip": body.ip,
            "account": body.account,
        }),
    );
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(from: Option<i64>, to: Option<i64>, max_points: Option<i64>) -> RangeQuery {
        RangeQuery {
            service: None,
            from,
            to,
            metrics: None,
            max_points,
        }
    }

    #[test]
    fn window_defaults_to_the_last_hour() {
        let w = window(&q(None, None, None), 10_000_000, 7).unwrap();
        assert_eq!((w.from, w.to), (10_000_000 - 3_600_000, 10_000_000));
        assert_eq!(w.bucket_ms % monitor::SAMPLE_STEP_MS, 0);
    }

    #[test]
    fn window_rejects_inverted_oversized_and_silly_requests() {
        assert!(window(&q(Some(5), Some(5), None), 0, 7).is_err());
        assert!(window(&q(Some(0), Some(9 * 86_400_000), None), 0, 7).is_err());
        assert!(window(&q(Some(0), Some(8 * 86_400_000), None), 0, 7).is_ok());
        assert!(window(&q(Some(0), Some(1000), Some(1)), 0, 7).is_err());
        assert!(window(&q(Some(0), Some(1000), Some(MAX_MAX_POINTS + 1)), 0, 7).is_err());
    }

    #[test]
    fn metrics_are_whitelisted() {
        assert_eq!(metrics(None).unwrap().len(), store::COLUMNS.len());
        let picked = metrics(Some("packets_in, rss_bytes")).unwrap();
        assert_eq!(
            picked.iter().map(|c| c.name).collect::<Vec<_>>(),
            vec!["packets_in", "rss_bytes"]
        );
        assert!(metrics(Some("packets_in) FROM accounts --")).is_err());
        assert!(metrics(Some("extra")).is_err());
    }
}
