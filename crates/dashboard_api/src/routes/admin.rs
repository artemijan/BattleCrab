//! Every handler starts with `require_admin`. `accessLevel` is only ever
//! written at or below 0, and a mutation is refused when the target's level is
//! at or above the admin's own (so also no self-ban).

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Json, Router};
use serde::Deserialize;

use crate::db::accounts::{self, Account};
use crate::db::admin::{
    self, AccessLevelTarget, GameAccountInfo, MasterSort, MasterSummary, SortDir,
};
use crate::db::characters::{self, CharacterSummary};
use crate::error::{ApiError, ApiResult};
use crate::routes::{audit_admin, require_admin, validate_password};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/accounts", axum::routing::get(list_accounts))
        .route("/accounts/{email}", axum::routing::get(account_detail))
        .route(
            "/accounts/{email}/verify",
            axum::routing::post(verify_master),
        )
        .route(
            "/accounts/{email}/access-level",
            axum::routing::post(set_master_access_level),
        )
        .route(
            "/game-accounts",
            axum::routing::get(search_game_accounts).post(create_game_account),
        )
        .route(
            "/game-accounts/{login}/access-level",
            axum::routing::post(set_game_account_access_level),
        )
        .route(
            "/game-accounts/{login}/password",
            axum::routing::post(set_game_account_password),
        )
}

fn assert_outranks(actor: &Account, target_level: i32) -> ApiResult<()> {
    if target_level >= actor.access_level {
        return Err(ApiError::Forbidden);
    }
    Ok(())
}

async fn outranked_game_account(
    app: &AppState,
    headers: &HeaderMap,
    login: &str,
) -> ApiResult<(Account, Account)> {
    let actor = require_admin(app, headers).await?;
    let target = accounts::find_by_login(&app.db, login)
        .await?
        .ok_or(ApiError::NotFound)?;
    assert_outranks(&actor, target.access_level)?;
    Ok((actor, target))
}

fn audit_access_level(event: &str, actor: &Account, target: &Account, level: i32) {
    audit_admin(
        event,
        actor,
        serde_json::json!({
            "target": target.login.as_deref().unwrap_or_else(|| target.subject()),
            "previous_level": target.access_level,
            "access_level": level,
        }),
    );
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub dir: String,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// This database is shared with the live game.
fn page_limit(requested: Option<i64>) -> i64 {
    requested.unwrap_or(50).clamp(1, 200)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterListResponse {
    pub total: i64,
    pub accounts: Vec<MasterSummary>,
}

async fn list_accounts(
    State(app): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<MasterListResponse>> {
    require_admin(&app, &headers).await?;

    let sort = MasterSort::parse(&query.sort)
        .ok_or_else(|| ApiError::BadRequest(format!("unknown sort column: {:?}", query.sort)))?;
    let dir = SortDir::parse(&query.dir)
        .ok_or_else(|| ApiError::BadRequest(format!("unknown sort direction: {:?}", query.dir)))?;

    let limit = page_limit(query.limit);
    let offset = query.offset.unwrap_or(0).max(0);
    let (accounts, total) =
        admin::list_masters(&app.db, query.q.trim(), sort, dir, limit, offset).await?;

    Ok(Json(MasterListResponse { total, accounts }))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDetailResponse {
    pub master: MasterSummary,
    pub game_accounts: Vec<GameAccountInfo>,
    pub characters: Vec<CharacterSummary>,
}

async fn account_detail(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(email): Path<String>,
) -> ApiResult<Json<AccountDetailResponse>> {
    require_admin(&app, &headers).await?;

    let master = admin::master_summary(&app.db, &email)
        .await?
        .ok_or(ApiError::NotFound)?;

    let game_accounts = admin::game_accounts_for_master(&app.db, &master.email).await?;
    let characters = characters::list_for_master(&app.db, &master.email).await?;

    Ok(Json(AccountDetailResponse {
        master,
        game_accounts,
        characters,
    }))
}

async fn verify_master(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(email): Path<String>,
) -> ApiResult<StatusCode> {
    let actor = require_admin(&app, &headers).await?;

    let target = accounts::find_master_by_email(&app.db, &email)
        .await?
        .ok_or(ApiError::NotFound)?;
    if target.is_verified() {
        return Err(ApiError::BadRequest(
            "this address is already confirmed".into(),
        ));
    }

    accounts::mark_verified(&app.db, target.subject()).await?;
    tracing::info!(
        admin = %actor.subject(),
        target = %target.subject(),
        "admin: marked master account verified"
    );
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct AccessLevelRequest {
    /// 0 restores a normal account, negative bans it; positive values are
    /// refused.
    pub level: i32,
}

async fn set_master_access_level(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(email): Path<String>,
    Json(body): Json<AccessLevelRequest>,
) -> ApiResult<StatusCode> {
    let actor = require_admin(&app, &headers).await?;

    let target = accounts::find_master_by_email(&app.db, &email)
        .await?
        .ok_or(ApiError::NotFound)?;
    assert_outranks(&actor, target.access_level)?;

    admin::set_access_level(
        &app.db,
        AccessLevelTarget::Master(target.subject()),
        body.level,
    )
    .await?;
    tracing::info!(
        admin = %actor.subject(),
        target = %target.subject(),
        level = body.level,
        "admin: set master account access level"
    );
    audit_access_level("set_master_access_level", &actor, &target, body.level);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct GameAccountSearchQuery {
    #[serde(default)]
    pub q: String,
    pub limit: Option<i64>,
}

async fn search_game_accounts(
    State(app): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<GameAccountSearchQuery>,
) -> ApiResult<Json<Vec<GameAccountInfo>>> {
    require_admin(&app, &headers).await?;
    let rows =
        admin::search_game_accounts(&app.db, query.q.trim(), page_limit(query.limit)).await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct CreateGameAccountRequest {
    pub login: String,
    pub password: String,
}

async fn create_game_account(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateGameAccountRequest>,
) -> ApiResult<StatusCode> {
    let actor = require_admin(&app, &headers).await?;

    let login = crate::routes::validate_login(&body.login, app.config.max_login_length)?;
    let password = validate_password(&body.password, app.config.password_length())?;

    let hash = crate::auth::hash_password(password).await;
    admin::create_gm_game_account(&app.db, &actor, &login, &hash).await?;
    tracing::info!(
        admin = %actor.subject(),
        login = %login,
        level = actor.access_level,
        "admin: created GM game account at own access level"
    );
    audit_admin(
        "create_gm_game_account",
        &actor,
        serde_json::json!({
            "target": login,
            "access_level": actor.access_level,
        }),
    );
    Ok(StatusCode::CREATED)
}

async fn set_game_account_access_level(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Json(body): Json<AccessLevelRequest>,
) -> ApiResult<StatusCode> {
    let (actor, target) = outranked_game_account(&app, &headers, &login).await?;

    let login = target.login.as_deref().unwrap_or_default();
    admin::set_access_level(&app.db, AccessLevelTarget::GameAccount(login), body.level).await?;
    tracing::info!(
        admin = %actor.subject(),
        target = %login,
        level = body.level,
        "admin: set game account access level"
    );
    audit_access_level("set_game_account_access_level", &actor, &target, body.level);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct SetPasswordRequest {
    pub password: String,
}

/// Game accounts only: an admin setting a master password would be a silent
/// takeover. Masters recover by email.
async fn set_game_account_password(
    State(app): State<AppState>,
    headers: HeaderMap,
    Path(login): Path<String>,
    Json(body): Json<SetPasswordRequest>,
) -> ApiResult<StatusCode> {
    let (actor, target) = outranked_game_account(&app, &headers, &login).await?;

    let password = validate_password(&body.password, app.config.password_length())?;

    let login = target.login.as_deref().unwrap_or_default();
    let hash = crate::auth::hash_password(password).await;
    accounts::set_game_account_password(&app.db, login, &hash).await?;
    tracing::info!(
        admin = %actor.subject(),
        target = %login,
        "admin: reset game account password"
    );
    audit_admin(
        "set_game_account_password",
        &actor,
        serde_json::json!({
            "target": login,
        }),
    );
    Ok(StatusCode::NO_CONTENT)
}
