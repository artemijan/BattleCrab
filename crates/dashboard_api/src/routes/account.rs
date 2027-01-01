use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::{cookie, hash_password, verify_password};
use crate::db::{accounts, characters, items};
use crate::error::{ApiError, ApiResult};
use crate::routes::{SignedIn, validate_login, validate_password};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/password", axum::routing::post(change_password))
        .route("/email/verify", axum::routing::get(verify_email))
        .route(
            "/game-accounts",
            axum::routing::get(list_game_accounts).post(create_game_account),
        )
        .route("/characters", axum::routing::get(list_characters))
        .route(
            "/characters/{name}/items",
            axum::routing::get(character_items),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

async fn change_password(
    SignedIn { app, account }: SignedIn,
    Json(body): Json<ChangePasswordRequest>,
) -> ApiResult<impl IntoResponse> {
    if !verify_password(&body.current_password, &account.password).await {
        return Err(ApiError::InvalidCredentials);
    }
    let password = validate_password(&body.new_password, app.config.password_length())?;

    let hash = hash_password(password).await;
    let subject = account.subject().to_string();
    if !accounts::replace_master_password(&app.db, &subject, &account.password, &hash).await? {
        return Err(ApiError::InvalidCredentials);
    }
    tracing::info!("password changed for {subject}");

    // The old cookie signed over the old hash is now dead, so re-issue it for
    // this browser.
    let mut out = HeaderMap::new();
    out.insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&cookie::issue(
            &app.key,
            &subject,
            &hash,
            app.config.session_ttl_days,
            app.secure_cookies,
        ))
        .map_err(|_| ApiError::BadRequest("invalid session".into()))?,
    );

    Ok((out, StatusCode::NO_CONTENT))
}

#[derive(Deserialize)]
pub struct VerifyEmailQuery {
    pub token: String,
}

async fn verify_email(
    State(app): State<AppState>,
    Query(query): Query<VerifyEmailQuery>,
) -> ApiResult<StatusCode> {
    let subject =
        crate::auth::token::verify_email(&app.key, &query.token).ok_or(ApiError::InvalidToken)?;

    accounts::find_master_by_email(&app.db, &subject)
        .await?
        .ok_or(ApiError::InvalidToken)?;

    accounts::mark_verified(&app.db, &subject).await?;
    tracing::info!("email verified for {subject}");

    Ok(StatusCode::NO_CONTENT)
}

async fn list_game_accounts(me: SignedIn) -> ApiResult<Json<Vec<String>>> {
    let names = accounts::game_accounts_for_master(&me.app.db, me.account.subject()).await?;
    Ok(Json(names))
}

#[derive(Deserialize)]
pub struct CreateGameAccountRequest {
    pub login: String,
    pub password: String,
}

#[derive(serde::Serialize)]
pub struct CreateGameAccountResponse {
    pub login: String,
}

/// The address comes from the session, never the request body: it is the only
/// record of ownership.
async fn create_game_account(
    SignedIn { app, account }: SignedIn,
    Json(body): Json<CreateGameAccountRequest>,
) -> ApiResult<impl IntoResponse> {
    // An unconfirmed address must not own game accounts: whoever reads that
    // inbox could recover them.
    if !account.is_verified() {
        return Err(ApiError::EmailNotVerified);
    }

    let login = validate_login(&body.login, app.config.max_login_length)?;
    let password = validate_password(&body.password, app.config.password_length())?;

    let hash = hash_password(password).await;
    let subject = account.subject().to_string();

    accounts::create_game_account(
        &app.db,
        &subject,
        &login,
        &hash,
        app.config.max_game_accounts,
    )
    .await?;

    tracing::info!("created game account {login} for {subject}");
    Ok((
        StatusCode::CREATED,
        Json(CreateGameAccountResponse { login }),
    ))
}

async fn list_characters(me: SignedIn) -> ApiResult<Json<Vec<characters::CharacterSummary>>> {
    let characters = characters::list_for_master(&me.app.db, me.account.subject()).await?;
    Ok(Json(characters))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRow {
    pub object_id: i32,
    pub item_id: i32,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub icon: Option<String>,
    pub count: i64,
    pub enchant: i32,
    pub equipped: bool,
    pub slot: Option<i32>,
    pub quest: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterItemsResponse {
    pub inventory: Vec<ItemRow>,
    pub warehouse: Vec<ItemRow>,
}

/// A character outside the session's accounts answers 404, not 403, so as not
/// to confirm the name exists.
async fn character_items(
    SignedIn { app, account }: SignedIn,
    Path(name): Path<String>,
) -> ApiResult<Json<CharacterItemsResponse>> {
    let character = characters::find_by_name(&app.db, &name)
        .await?
        .ok_or(ApiError::NotFound)?;
    let owned = accounts::game_accounts_for_master(&app.db, account.subject())
        .await?
        .iter()
        .any(|login| login.eq_ignore_ascii_case(&character.account_name));
    if !owned {
        return Err(ApiError::NotFound);
    }

    let mut rows = items::for_character(&app.db, character.char_id).await?;
    rows.sort_by_key(|r| (r.loc != items::LOC_EQUIPPED, r.loc_data));

    let mut response = CharacterItemsResponse {
        inventory: Vec::new(),
        warehouse: Vec::new(),
    };
    for row in rows {
        let def = app.items.get(row.item_id);
        let out = ItemRow {
            object_id: row.object_id,
            item_id: row.item_id,
            name: def.map_or_else(|| format!("Item {}", row.item_id), |d| d.name.clone()),
            kind: def.map_or_else(|| "Unknown".to_string(), |d| d.kind.clone()),
            icon: def.and_then(|d| d.icon.clone()),
            count: row.count,
            enchant: row.enchant,
            equipped: row.loc == items::LOC_EQUIPPED,
            slot: (row.loc == items::LOC_EQUIPPED).then_some(row.loc_data),
            quest: def.is_some_and(|d| d.quest),
        };
        if row.loc == items::LOC_WAREHOUSE {
            response.warehouse.push(out);
        } else {
            response.inventory.push(out);
        }
    }
    Ok(Json(response))
}
