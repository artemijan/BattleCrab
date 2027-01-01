use commons::config::IniSection;
use commons::number::ToNumber;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use dashboard_api::config::DashboardConfig;
use dashboard_api::state::App;
use http_body_util::BodyExt;
use tower::ServiceExt;

mod sql;
use sql::{TestPool, q, scalar};

fn test_config() -> DashboardConfig {
    DashboardConfig {
        status_channel_address: String::new(),
        monitor_targets: String::new(),
        metrics_database: String::new(),
        metrics_poll_seconds: 5,
        metrics_retention_days: 7,
        log_search_enabled: false,
        log_search_max_bytes: 256 * 1024 * 1024,
        log_search_timeout_ms: 3000,
        log_search_concurrency: 2,
        bind_address: "127.0.0.1".into(),
        port: 0,
        public_base_url: "http://localhost".into(),
        site_base_url: "https://battlecrab.com".into(),
        allowed_origins: "battlecrab.com".into(),
        game_data_dir: String::new(),
        database_url: String::new(),
        database_max_connections: 1,
        session_secret: "test-secret".into(),
        session_ttl_days: 7,
        registration_enabled: true,
        min_password_length: 8,
        max_password_length: 45,
        max_login_length: 45,
        max_game_accounts: 3,
        login_rate_limit: 5,
        login_rate_window_secs: 300,
        admin_access_level: 100,
        smtp_host: String::new(),
        email_off: false,
        smtp_port: 587,
        smtp_from: "BattleCrab <no-reply@battlecrab.com>".into(),
        smtp_username: String::new(),
        smtp_password: String::new(),
        turnstile_secret: String::new(),
        captcha_off: false,
        alert_webhook: String::new(),
    }
}

async fn test_app() -> (axum::Router, TestPool) {
    test_app_with(test_config(), |app| app).await
}

async fn test_app_with(
    config: DashboardConfig,
    attach: impl FnOnce(App) -> App,
) -> (axum::Router, TestPool) {
    let pool = TestPool::migrated().await;
    let state = Arc::new(attach(App::new(pool.db.clone(), config)));
    (dashboard_api::app(state), pool)
}

async fn test_app_with_status_channel(channel: &str) -> (axum::Router, TestPool) {
    let mut config = test_config();
    config.status_channel_address = channel.to_string();
    test_app_with(config, |app| app).await
}

async fn fake_status_channel(line: &'static str) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            use tokio::io::AsyncWriteExt;
            let _ = stream.write_all(line.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    });
    addr
}

async fn add_game_account(pool: &TestPool, email: &str, login: &str) {
    q(
        "INSERT INTO accounts (login, password, email, is_verified, lastactive, \"accessLevel\")
         VALUES (?, 'x', ?, NULL, 0, 0)",
    )
    .bind(login)
    .bind(email)
    .execute(pool)
    .await
    .unwrap();
}

async fn add_character(
    pool: &TestPool,
    account: &str,
    id: i32,
    name: &str,
    level: i32,
    last_access: i64,
) {
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\")
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(account)
    .bind(id)
    .bind(name)
    .bind(level)
    .bind(last_access)
    .execute(pool)
    .await
    .unwrap();
}

fn with_peer(mut req: Request<Body>) -> Request<Body> {
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(SocketAddr::from((
            [127, 0, 0, 1],
            1234,
        ))));
    req
}

fn request(
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<serde_json::Value>,
) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .header("X-Requested-With", "XMLHttpRequest");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    with_peer(request.body(body).unwrap())
}

struct Reply {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: serde_json::Value,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(|value| value.to_str().unwrap())
    }

    fn assert_header_has(&self, name: &str, parts: &[&str]) {
        let value = self.header(name).unwrap_or_default();
        for part in parts {
            assert!(value.contains(part), "{part} in {name}: {value:?}");
        }
    }

    fn code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }

    #[track_caller]
    fn assert_refused(&self, status: StatusCode, code: &str) {
        assert_eq!((self.status, self.code()), (status, code));
    }

    fn cookie(&self) -> String {
        let set = self.header("set-cookie").expect("a session cookie");
        set.split(';').next().unwrap().to_string()
    }
}

fn texts(list: &serde_json::Value, pointer: &str) -> Vec<String> {
    let text = |item: &serde_json::Value| item.pointer(pointer)?.as_str().map(str::to_string);
    let items = list.as_array().expect("a list").iter();
    items.map(|item| text(item).expect(pointer)).collect()
}

async fn send(app: &axum::Router, request: Request<Body>) -> Reply {
    let (head, body) = app.clone().oneshot(request).await.unwrap().into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    Reply {
        status: head.status,
        headers: head.headers,
        body: serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    }
}

async fn call(
    app: &axum::Router,
    method: &str,
    path: &str,
    cookie: &str,
    body: Option<serde_json::Value>,
) -> Reply {
    let session = [("cookie", cookie)];
    let headers: &[(&str, &str)] = if cookie.is_empty() { &[] } else { &session };
    send(app, request(method, path, headers, body)).await
}

async fn get(app: &axum::Router, path: &str, cookie: &str) -> Reply {
    call(app, "GET", path, cookie, None).await
}

async fn get_ok(app: &axum::Router, path: &str, cookie: &str) -> serde_json::Value {
    let reply = get(app, path, cookie).await;
    assert_eq!(reply.status, StatusCode::OK, "{path}");
    reply.body
}

async fn post(app: &axum::Router, path: &str, cookie: &str, body: serde_json::Value) -> Reply {
    call(app, "POST", path, cookie, Some(body)).await
}

fn credentials(email: &str, password: &str) -> serde_json::Value {
    serde_json::json!({ "email": email, "password": password })
}

async fn login(app: &axum::Router, email: &str, password: &str) -> Reply {
    post(app, "/api/v1/auth/login", "", credentials(email, password)).await
}

async fn try_register(app: &axum::Router, email: &str, password: &str) -> Reply {
    post(
        app,
        "/api/v1/auth/register",
        "",
        credentials(email, password),
    )
    .await
}

async fn create_game_account(
    app: &axum::Router,
    cookie: &str,
    login: &str,
    password: &str,
) -> Reply {
    let body = serde_json::json!({ "login": login, "password": password });
    post(app, "/api/v1/account/game-accounts", cookie, body).await
}

async fn update_master(pool: &TestPool, email: &str, assignment: &str) {
    q(&format!(
        "UPDATE accounts SET {assignment} WHERE login IS NULL AND email = ?"
    ))
    .bind(email)
    .execute(pool)
    .await
    .unwrap();
}

async fn is_verified(pool: &TestPool, email: &str) -> Option<i32> {
    let (verified,): (Option<i32>,) =
        q("SELECT is_verified FROM accounts WHERE login IS NULL AND email = ?")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap();
    verified
}

async fn access_levels(pool: &TestPool, condition: &str) -> Vec<i32> {
    let sql = format!("SELECT \"accessLevel\" FROM accounts WHERE {condition}");
    let rows: Vec<(i32,)> = q(&sql).fetch_all(pool).await.unwrap();
    rows.into_iter().map(|(level,)| level).collect()
}

async fn register(app: &axum::Router, email: &str) -> String {
    let registered = try_register(app, email, "correct-horse").await;
    assert_eq!(registered.status, StatusCode::CREATED, "{email}");
    registered.cookie()
}

async fn verified_master(pool: &TestPool, app: &axum::Router, email: &str) -> String {
    let cookie = register(app, email).await;
    update_master(pool, email, "is_verified = 1").await;
    cookie
}

async fn admin_master(pool: &TestPool, app: &axum::Router, email: &str) -> String {
    let cookie = verified_master(pool, app, email).await;
    update_master(pool, email, "\"accessLevel\" = 100").await;
    cookie
}

async fn admin_and_alice(pool: &TestPool, app: &axum::Router) -> String {
    let admin = admin_master(pool, app, "admin@example.com").await;
    verified_master(pool, app, "alice@example.com").await;
    add_game_account(pool, "alice@example.com", "alice1").await;
    admin
}

#[tokio::test]
async fn register_stores_the_hash_the_game_client_expects() {
    let (app, pool) = test_app().await;

    register(&app, "Alice@Example.com").await;

    let (login, email, password, is_verified): (Option<String>, String, String, Option<i32>) =
        q("SELECT login, email, password, is_verified FROM accounts")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(login, None, "a master account has no game login");
    assert_eq!(email, "alice@example.com");
    assert!(commons::crypt::verify_password("correct-horse", &password));
    assert!(!commons::crypt::password_needs_upgrade(&password));
    assert_eq!(is_verified, Some(0), "a fresh registration is unverified");
}

#[tokio::test]
async fn registration_requires_an_address_and_a_long_enough_password() {
    for (email, password) in [
        ("alice", "correct-horse"),
        ("alice@localhost", "correct-horse"),
        ("alice@", "correct-horse"),
        ("@example.com", "correct-horse"),
        ("a b@c.d", "correct-horse"),
        ("alice@example.com", "short"),
    ] {
        // A fresh app each: the rate limit allows five attempts.
        let (app, _pool) = test_app().await;
        let response = try_register(&app, email, password).await;
        assert_eq!(
            response.status,
            StatusCode::BAD_REQUEST,
            "{email} with the password {password}"
        );
    }
}

#[tokio::test]
async fn register_then_login_then_read_characters() {
    let (app, pool) = test_app().await;

    register(&app, "alice@example.com").await;

    add_game_account(&pool, "alice@example.com", "alice1").await;
    add_character(&pool, "alice1", 1, "Shen", 42, 100).await;

    let logged_in = login(&app, "alice@example.com", "correct-horse").await;
    assert_eq!(logged_in.status, StatusCode::OK);
    let cookie = logged_in.cookie();

    let body = get_ok(&app, "/api/v1/account/characters", &cookie).await;
    assert_eq!(body[0]["name"], "Shen");
    assert_eq!(body[0]["level"], 42);
    assert!(body[0].get("x").is_none());
    assert!(body[0].get("accessLevel").is_none());
}

#[tokio::test]
async fn the_character_list_holds_every_living_character_of_the_master() {
    let (app, pool) = test_app().await;
    let cookie = register(&app, "alice@example.com").await;

    add_game_account(&pool, "alice@example.com", "alice1").await;
    add_game_account(&pool, "alice@example.com", "alice2").await;
    add_game_account(&pool, "mallory@example.com", "mallory1").await;
    add_character(&pool, "alice1", 1, "First", 10, 200).await;
    add_character(&pool, "alice2", 2, "Second", 20, 100).await;
    add_character(&pool, "mallory1", 3, "NotYours", 30, 300).await;
    add_character(&pool, "alice1", 4, "Doomed", 10, 400).await;
    q("UPDATE characters SET deletetime = 999999 WHERE \"charId\" = 4")
        .execute(&pool)
        .await
        .unwrap();

    let body = get(&app, "/api/v1/account/characters", &cookie).await.body;
    let names: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["First", "Second"], "ordered by lastAccess desc");
    assert_eq!(body[0]["accountName"], "alice1");
    assert_eq!(body[1]["accountName"], "alice2");

    let listed = get(&app, "/api/v1/account/game-accounts", &cookie).await;
    assert_eq!(listed.body, serde_json::json!(["alice1", "alice2"]));
}

#[tokio::test]
async fn character_items_split_by_location_with_worn_gear_first() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;
    add_character(&pool, "alice1", 1, "Shen", 42, 100).await;
    q(
        "INSERT INTO items (owner_id, object_id, item_id, count, enchant_level, loc, loc_data, mana_left, time) VALUES
         (1, 101, 57, 25000, 0, 'INVENTORY', 0, -1, 0),
         (1, 102, 12000, 1, 7, 'PAPERDOLL', 5, -1, 0),
         (1, 103, 1864, 300, 0, 'WAREHOUSE', 0, -1, 0),
         (2, 201, 57, 999, 0, 'INVENTORY', 0, -1, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let body = get_ok(&app, "/api/v1/account/characters/Shen/items", &cookie).await;

    let inventory = body["inventory"].as_array().unwrap();
    assert_eq!(inventory.len(), 2);
    assert_eq!(inventory[0]["itemId"], 12000);
    assert_eq!(inventory[0]["equipped"], true);
    assert_eq!(inventory[0]["enchant"], 7);
    // Paperdoll slot 5 is the right hand.
    assert_eq!(inventory[0]["slot"], 5);
    assert_eq!(inventory[1]["itemId"], 57);
    assert_eq!(inventory[1]["count"], 25000);
    assert_eq!(inventory[1]["equipped"], false);
    assert_eq!(inventory[1]["slot"], serde_json::Value::Null);
    assert_eq!(inventory[1]["name"], "Item 57");
    assert_eq!(inventory[1]["type"], "Unknown");

    let warehouse = body["warehouse"].as_array().unwrap();
    assert_eq!(warehouse.len(), 1);
    assert_eq!(warehouse[0]["itemId"], 1864);
}

#[tokio::test]
async fn character_items_of_someone_elses_character_are_not_found() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;
    add_game_account(&pool, "mallory@example.com", "mallory1").await;
    add_character(&pool, "mallory1", 3, "NotYours", 30, 300).await;

    for name in ["NotYours", "NoSuchChar"] {
        let response = get(
            &app,
            &format!("/api/v1/account/characters/{name}/items"),
            &cookie,
        )
        .await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{name}");
    }
}

#[tokio::test]
async fn a_game_account_is_created_under_the_masters_address() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    let created = create_game_account(&app, &cookie, "Alice1", "game-password").await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(created.body["login"], "alice1");

    let (login, email, password, is_verified): (String, String, String, Option<i64>) =
        q("SELECT login, email, password, is_verified FROM accounts WHERE login IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(login, "alice1", "logins are stored lowercased");
    assert_eq!(email, "alice@example.com");
    assert!(
        commons::crypt::verify_password("game-password", &password),
        "must be the game's own hash or the client cannot log in with it"
    );
    assert_eq!(is_verified, None, "a game account is not an identity");

    let listed = get(&app, "/api/v1/account/game-accounts", &cookie).await;
    assert_eq!(listed.body, serde_json::json!(["alice1"]));
}

#[tokio::test]
async fn a_game_accounts_password_does_not_open_the_dashboard() {
    let (app, pool) = test_app().await;
    q(
        "INSERT INTO accounts (login, password, email, is_verified, lastactive, \"accessLevel\")
         VALUES ('alice', ?, 'alice@example.com', NULL, 0, 0)",
    )
    .bind(commons::crypt::hash_password("older-password"))
    .execute(&pool)
    .await
    .unwrap();
    let refused = login(&app, "alice@example.com", "older-password").await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "no master at all");

    let cookie = verified_master(&pool, &app, "alice@example.com").await;
    let created = create_game_account(&app, &cookie, "alice1", "game-password").await;
    assert_eq!(created.status, StatusCode::CREATED);
    for (password, status) in [
        ("older-password", StatusCode::UNAUTHORIZED),
        ("game-password", StatusCode::UNAUTHORIZED),
        ("correct-horse", StatusCode::OK),
    ] {
        let answer = login(&app, "alice@example.com", password).await;
        assert_eq!(answer.status, status, "{password}");
    }
}

#[tokio::test]
async fn an_unverified_master_cannot_create_game_accounts() {
    let (app, _pool) = test_app().await;

    let cookie = register(&app, "alice@example.com").await;

    let response = create_game_account(&app, &cookie, "alice1", "game-password").await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert_eq!(response.code(), "email_not_verified");
}

#[tokio::test]
async fn a_login_taken_by_another_master_is_refused_and_left_untouched() {
    let (app, pool) = test_app().await;
    add_game_account(&pool, "mallory@example.com", "taken").await;

    let cookie = verified_master(&pool, &app, "alice@example.com").await;
    let response = create_game_account(&app, &cookie, "taken", "game-password").await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(response.code(), "login_taken");

    let (email, password): (String, String) =
        q("SELECT email, password FROM accounts WHERE login = 'taken'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(email, "mallory@example.com");
    assert_eq!(password, "x");
}

#[tokio::test]
async fn game_accounts_are_capped_per_master() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    add_game_account(&pool, "mallory@example.com", "mallory1").await;

    for n in 1..=3 {
        let response =
            create_game_account(&app, &cookie, &format!("alice{n}"), "game-password").await;
        assert_eq!(response.status, StatusCode::CREATED, "account {n} of 3");
    }

    let over = create_game_account(&app, &cookie, "alice4", "game-password").await;
    assert_eq!(over.status, StatusCode::CONFLICT);
    assert_eq!(over.code(), "too_many_game_accounts");

    let (count,): (i64,) =
        q("SELECT COUNT(*) FROM accounts WHERE email = 'alice@example.com' AND login IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 3);
}

#[tokio::test]
async fn game_account_credentials_are_validated() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    for (login, password, why) in [
        ("ab", "game-password", "login too short"),
        (
            "alice bob",
            "game-password",
            "space is untypeable in the client",
        ),
        (
            "alice!",
            "game-password",
            "punctuation is untypeable in the client",
        ),
        ("alice1", "short", "password below the minimum"),
        (
            "alice1",
            "pässwörd1",
            "non-ASCII password is untypeable in the client",
        ),
    ] {
        let response = create_game_account(&app, &cookie, login, password).await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{why}");
    }

    let (count,): (i64,) = q("SELECT COUNT(*) FROM accounts WHERE login IS NOT NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0, "no rejected request may have created a row");
}

#[tokio::test]
async fn a_master_account_starts_unverified_and_the_link_verifies_it() {
    let (app, pool) = test_app().await;

    let registered = try_register(&app, "alice@example.com", "correct-horse").await;
    let cookie = registered.cookie();
    assert_eq!(registered.body["isVerified"], false);

    let key = dashboard_api::auth::SigningKey::new("test-secret");
    let token = dashboard_api::auth::token::issue_verify_email(&key, "alice@example.com");

    let verified = get(
        &app,
        &format!("/api/v1/account/email/verify?token={token}"),
        "",
    )
    .await;
    assert_eq!(verified.status, StatusCode::NO_CONTENT);

    assert_eq!(is_verified(&pool, "alice@example.com").await, Some(1));

    let me = get(&app, "/api/v1/auth/me", &cookie).await;
    assert_eq!(me.body["isVerified"], true);
}

#[tokio::test]
async fn there_is_no_change_email_endpoint() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    let response = post(
        &app,
        "/api/v1/account/email",
        &cookie,
        serde_json::json!({ "email": "attacker@example.com" }),
    )
    .await;
    assert!(
        response.status.is_client_error(),
        "POST /account/email answered {} — the change-email flow is supposed to be gone",
        response.status
    );

    let (email,): (String,) = q("SELECT email FROM accounts WHERE login IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(email, "alice@example.com");
}

#[tokio::test]
async fn duplicate_registration_is_rejected() {
    let (app, _pool) = test_app().await;
    register(&app, "alice@example.com").await;

    for email in ["alice@example.com", "ALICE@EXAMPLE.COM"] {
        let second = try_register(&app, email, "correct-horse").await;
        assert_eq!(second.status, StatusCode::CONFLICT, "{email}");
    }
}

#[tokio::test]
async fn unknown_account_and_wrong_password_are_refused_alike() {
    let (app, _pool) = test_app().await;
    register(&app, "alice@example.com").await;

    let wrong_password = login(&app, "alice@example.com", "nope-nope-nope").await;
    let no_such_account = login(&app, "nobody@example.com", "nope-nope-nope").await;
    assert_eq!(wrong_password.status, StatusCode::UNAUTHORIZED);
    assert_eq!(no_such_account.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_password.body, no_such_account.body);
}

#[tokio::test]
async fn protected_routes_reject_missing_and_forged_cookies() {
    let (app, _pool) = test_app().await;
    register(&app, "alice@example.com").await;

    let no_cookie = get(&app, "/api/v1/account/characters", "").await;
    assert_eq!(no_cookie.status, StatusCode::UNAUTHORIZED);

    let forged = get(
        &app,
        "/api/v1/account/characters",
        "bc_session=alice|99999999999|deadbeef",
    )
    .await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);

    let created = create_game_account(&app, "", "alice1", "game-password").await;
    assert_eq!(created.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn changing_the_password_invalidates_the_old_session() {
    let (app, _pool) = test_app().await;
    let old_cookie = register(&app, "alice@example.com").await;

    let before = get(&app, "/api/v1/auth/me", &old_cookie).await;
    assert_eq!(before.status, StatusCode::OK);

    let changed = post(
        &app,
        "/api/v1/account/password",
        &old_cookie,
        serde_json::json!({
            "currentPassword": "correct-horse",
            "newPassword": "battery-staple"
        }),
    )
    .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT);

    let after = get(&app, "/api/v1/auth/me", &old_cookie).await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn strangers_cannot_lock_the_owner_out() {
    async fn login_from(app: &axum::Router, ip: &str, password: &str) -> StatusCode {
        let body = serde_json::json!({ "email": "alice@example.com", "password": password });
        post_as_ip(app, "/api/v1/auth/login", ip, body).await.status
    }
    let (app, _pool) = test_app().await;
    register(&app, "alice@example.com").await;

    for i in 0..10 {
        let status = login_from(&app, &format!("203.0.113.{i}"), "wrong-horse").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // One address now gets three tries, not five.
    for expected in [
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::TOO_MANY_REQUESTS,
    ] {
        let status = login_from(&app, "192.0.2.1", "wrong-horse").await;
        assert_eq!(status, expected);
    }

    let owner = login_from(&app, "198.51.100.2", "correct-horse").await;
    assert_eq!(owner, StatusCode::OK);
}

#[tokio::test]
async fn a_sign_in_does_not_buy_more_guesses() {
    let (app, _pool) = test_app().await;
    register(&app, "mallory@example.com").await;

    for i in 0..5 {
        let own = login(&app, "mallory@example.com", "correct-horse").await;
        assert_eq!(own.status, StatusCode::OK, "round {i}");
        let guess = login(&app, &format!("victim{i}@example.com"), "guess").await;
        assert_eq!(guess.status, StatusCode::UNAUTHORIZED);
    }
    let guess = login(&app, "victim5@example.com", "guess").await;
    assert_eq!(guess.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn an_old_hash_still_signs_in_and_is_replaced() {
    let (app, pool) = test_app().await;
    let old = commons::crypt::sha1_password("correct-horse");
    q(
        "INSERT INTO accounts (login, password, email, is_verified, lastactive, \"accessLevel\")
         VALUES (NULL, ?, 'alice@example.com', 1, 0, 0)",
    )
    .bind(old.clone())
    .execute(&pool)
    .await
    .unwrap();

    for (password, expected) in [
        ("wrong-horse", StatusCode::UNAUTHORIZED),
        ("correct-horse", StatusCode::OK),
        ("correct-horse", StatusCode::OK),
    ] {
        let response = login(&app, "alice@example.com", password).await;
        assert_eq!(response.status, expected);
        let stored: String = scalar("SELECT password FROM accounts")
            .fetch_one(&pool)
            .await
            .unwrap();
        if expected != StatusCode::OK {
            assert_eq!(stored, old, "only a sign-in replaces it");
            continue;
        }
        assert!(!commons::crypt::password_needs_upgrade(&stored));
        assert!(commons::crypt::verify_password(password, &stored));
        let me = get(&app, "/api/v1/auth/me", &response.cookie()).await;
        assert_eq!(me.status, StatusCode::OK, "the session is good");
    }
}

#[tokio::test]
async fn an_over_long_address_is_refused_before_the_limiter() {
    let (app, _pool) = test_app().await;
    let address = format!("{}@example.com", "a".repeat(243));
    for _ in 0..10 {
        let response = login(&app, &address, "wrong-horse").await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
        assert_eq!(response.code(), "invalid_credentials");
    }
    let normal = login(&app, "alice@example.com", "wrong-horse").await;
    assert_eq!(normal.status, StatusCode::UNAUTHORIZED, "budget untouched");
}

#[tokio::test]
async fn an_address_over_its_limit_adds_no_account_keys() {
    let pool = TestPool::migrated().await;
    let state = Arc::new(App::new(pool.db.clone(), test_config()));
    let app = dashboard_api::app(state.clone());
    for i in 0..6 {
        let response = login(&app, &format!("user{i}@example.com"), "x").await;
        let expected = if i < 5 {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::TOO_MANY_REQUESTS
        };
        assert_eq!(response.status, expected, "attempt {i}");
    }
    // The sixth name still has its whole budget, so it was not recorded; the
    // first has spent an attempt.
    for (name, left) in [("user5", 5), ("user0", 4)] {
        let key = format!("account:{name}@example.com");
        let passed = (0..6).filter(|_| state.login_limiter.check(&key)).count();
        assert_eq!(passed, left, "{name}");
    }
}

#[tokio::test]
async fn request_bodies_are_limited() {
    let (app, _pool) = test_app().await;
    for (password, status) in [
        (45, StatusCode::UNAUTHORIZED),
        (20_000, StatusCode::PAYLOAD_TOO_LARGE),
    ] {
        let body = serde_json::json!({
            "email": format!("{}@example.com", "a".repeat(242)),
            "password": "p".repeat(password),
            "captchaToken": "t".repeat(2048),
        });
        let answer = post(&app, "/api/v1/auth/login", "", body).await;
        assert_eq!(answer.status, status, "a password of {password}");
    }
}

#[tokio::test]
async fn mutations_without_the_csrf_header_are_refused() {
    let (app, _pool) = test_app().await;

    let request = with_peer(
        Request::builder()
            .method("POST")
            .uri("/api/v1/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"email":"alice@example.com","password":"correct-horse"}"#,
            ))
            .unwrap(),
    );
    let response = send(&app, request).await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn unknown_api_routes_404_instead_of_returning_the_spa() {
    let (app, _pool) = test_app().await;
    let response = get(&app, "/api/v1/does-not-exist", "").await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn server_status_ignores_stale_online_rows_when_the_server_is_unreachable() {
    let (app, pool) = test_app().await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, online, \"lastAccess\")
         VALUES ('alice', 1, 'A', 1, 1), ('bob', 2, 'B', 0, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let body = get_ok(&app, "/api/v1/server/status", "").await;
    assert_eq!(body["online"], false, "unreachable login server is offline");
    assert_eq!(
        body["playersOnline"], 0,
        "a leftover characters.online row is not a player"
    );
}

#[tokio::test]
async fn server_status_reports_what_the_status_channel_says() {
    for (line, online, players, servers) in [
        (
            r#"{"login":"up","servers":[
                {"id":1,"name":"Bartz","up":true,"players":42,"maxPlayers":2000},
                {"id":2,"name":"Sieghardt","up":false,"players":7,"maxPlayers":2000}
            ]}"#,
            true,
            42,
            2,
        ),
        (
            r#"{"login":"up","servers":[
                {"id":1,"name":"Bartz","up":false,"players":7,"maxPlayers":2000}
            ]}"#,
            false,
            0,
            1,
        ),
        (r#"{"login":"up","servers":[]}"#, false, 0, 0),
    ] {
        let channel = fake_status_channel(line).await;
        let (app, _pool) = test_app_with_status_channel(&channel).await;
        let body = get_ok(&app, "/api/v1/server/status", "").await;
        assert_eq!(body["online"], online, "{line}");
        assert_eq!(body["playersOnline"], players, "{line}");
        assert_eq!(body["servers"].as_array().unwrap().len(), servers, "{line}");
    }
}

#[tokio::test]
async fn server_status_survives_a_dead_status_channel() {
    let (app, _pool) = test_app_with_status_channel("127.0.0.1:1").await;
    let response = get(&app, "/api/v1/server/status", "").await;
    assert_eq!(response.status, StatusCode::OK, "offline, not an error");
    assert_eq!(response.body["online"], false);
}

const SITE: &str = "https://battlecrab.com";

fn preflight(path: &str, origin: &str, method: &str) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("OPTIONS")
            .uri(path)
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, method)
            .header(
                header::ACCESS_CONTROL_REQUEST_HEADERS,
                "content-type,x-requested-with",
            )
            .body(Body::empty())
            .unwrap(),
    )
}

#[tokio::test]
async fn preflight_from_the_site_is_allowed_with_credentials() {
    let (app, _pool) = test_app().await;

    let response = send(&app, preflight("/api/v1/auth/login", SITE, "POST")).await;

    assert!(
        response.status.is_success(),
        "preflight must not fail: {}",
        response.status
    );
    assert_eq!(response.header("access-control-allow-origin"), Some(SITE));
    assert_eq!(
        response.header("access-control-allow-credentials"),
        Some("true")
    );

    let allowed = response
        .header("access-control-allow-headers")
        .unwrap()
        .to_ascii_lowercase();
    assert!(allowed.contains("x-requested-with"), "got: {allowed}");
    assert!(allowed.contains("content-type"), "got: {allowed}");
}

#[tokio::test]
async fn every_method_the_site_uses_passes_the_preflight() {
    let (app, _pool) = test_app().await;

    for (method, path) in [
        ("GET", "/api/v1/auth/me"),
        ("POST", "/api/v1/admin/ip-bans"),
        ("PUT", "/api/v1/admin/ip-bans/1.2.3.4"),
        ("DELETE", "/api/v1/admin/ip-bans/1.2.3.4"),
    ] {
        let response = send(&app, preflight(path, SITE, method)).await;
        let allowed = response.header("access-control-allow-methods").unwrap();
        assert!(
            allowed.split(',').any(|m| m.trim() == method),
            "{method} is not in {allowed:?}"
        );
    }
}

#[tokio::test]
async fn answers_and_refusals_carry_cors_headers() {
    let (app, _pool) = test_app().await;

    for (path, status) in [
        ("/api/v1/server/status", StatusCode::OK),
        ("/api/v1/auth/me", StatusCode::UNAUTHORIZED),
    ] {
        let answer = send(&app, request("GET", path, &[("origin", SITE)], None)).await;
        assert_eq!(answer.status, status, "{path}");
        assert_eq!(
            answer.header("access-control-allow-origin"),
            Some(SITE),
            "{path}"
        );
        let vary = answer.header("vary").unwrap_or_default();
        assert!(
            vary.to_ascii_lowercase().contains("origin"),
            "expected Vary: Origin on {path}, got: {vary}"
        );
    }
}

#[tokio::test]
async fn session_cookie_is_usable_cross_origin() {
    let (app, _pool) = test_app().await;

    let registered = try_register(&app, "alice@example.com", "correct-horse").await;

    registered.assert_header_has("set-cookie", &["SameSite=Lax", "HttpOnly"]);
    let set_cookie = registered.header("set-cookie").unwrap();
    assert!(!set_cookie.contains("SameSite=Strict"), "got: {set_cookie}");
}

#[tokio::test]
async fn the_preflight_grants_only_the_sites_own_origins() {
    let (app, _pool) = test_app().await;
    for (origin, allowed) in [
        ("https://battlecrab.com", true),
        ("https://www.battlecrab.com", true),
        ("https://api.battlecrab.com", true),
        ("https://play.battlecrab.com", true),
        ("https://evilbattlecrab.com", false),
        ("https://battlecrab.com.evil.example", false),
        ("https://evil.example", false),
        ("http://battlecrab.com", false),
        ("null", false),
    ] {
        let answer = send(&app, preflight("/api/v1/auth/login", origin, "POST")).await;
        assert_eq!(
            answer.header("access-control-allow-origin"),
            allowed.then_some(origin),
            "{origin}"
        );
    }
}

#[tokio::test]
#[ignore = "needs the built website: `bun run build` in web/dashboard"]
async fn the_link_preview_image_is_served_at_a_stable_url() {
    let (app, _pool) = test_app().await;
    let image = request("GET", "/og-image.jpg", &[], None);
    let response = app.oneshot(image).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/jpeg",
        "a wrong content type makes some crawlers discard the image"
    );

    let cache = response
        .headers()
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(
        !cache.contains("immutable"),
        "og-image.jpg must not be immutably cached, got {cache:?}"
    );

    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        &body[..2],
        &[0xff, 0xd8],
        "expected a JPEG, not the index.html fallback"
    );
}

#[tokio::test]
async fn every_api_answer_carries_the_security_headers() {
    let mut config = test_config();
    config.public_base_url = "https://api.battlecrab.com".into();
    let (app, _pool) = test_app_with(config, |app| app).await;

    for request in [
        request("GET", "/api/v1/health", &[], None),
        request("GET", "/api/v1/auth/me", &[], None),
        request("GET", "/api/v1/nothing-here", &[], None),
        preflight("/api/v1/auth/login", SITE, "POST"),
    ] {
        let path = request.uri().path().to_string();
        let response = send(&app, request).await;
        for (name, value) in [
            ("x-content-type-options", "nosniff"),
            ("x-frame-options", "DENY"),
            ("referrer-policy", "strict-origin-when-cross-origin"),
            ("strict-transport-security", "max-age=31536000"),
            (
                "content-security-policy",
                "default-src 'none'; frame-ancestors 'none'",
            ),
            ("cache-control", "no-store"),
        ] {
            assert_eq!(response.header(name), Some(value), "{name} of {path}");
        }
    }
}

#[tokio::test]
async fn pages_carry_the_security_headers_and_plain_http_no_hsts() {
    let (app, _pool) = test_app().await;
    let response = get(&app, "/login", "").await;
    assert_eq!(response.header("x-frame-options"), Some("DENY"));
    assert_eq!(response.header("strict-transport-security"), None);
    let policy = response
        .header("content-security-policy")
        .unwrap_or_default();
    assert!(!policy.contains("default-src 'none'"), "{policy}");
}

#[tokio::test]
#[ignore = "needs the built website: `bun run build` in web/dashboard"]
async fn pages_carry_the_policy_of_the_websites_build() {
    let (app, _pool) = test_app().await;
    let response = get(&app, "/login", "").await;
    response.assert_header_has(
        "content-security-policy",
        &["default-src 'self'", "challenges.cloudflare.com"],
    );
}

#[tokio::test]
async fn production_needs_captcha_and_email_or_an_explicit_off() {
    fn configure(c: &mut DashboardConfig) {
        c.turnstile_secret = "secret".into();
        c.smtp_host = "smtp.example.com".into();
        c.smtp_username = "user".into();
        c.smtp_password = "password".into();
    }

    let pool = TestPool::migrated().await;
    let check = |change: fn(&mut DashboardConfig)| {
        let mut config = test_config();
        change(&mut config);
        App::new(pool.db.clone(), config).check_services()
    };

    let nothing_set = check(|_| {}).unwrap_err();
    for name in [
        "DASHBOARD_TURNSTILE_SECRET",
        "DASHBOARD_SMTP_HOST",
        "DASHBOARD_SMTP_USERNAME",
        "DASHBOARD_SMTP_PASSWORD",
    ] {
        assert!(nothing_set.contains(name), "{name}: {nothing_set}");
    }

    assert_eq!(
        check(|c| {
            c.captcha_off = true;
            c.email_off = true;
        }),
        Ok(())
    );

    assert_eq!(check(configure), Ok(()));

    let no_password = check(|c| {
        configure(c);
        c.smtp_password = String::new();
    })
    .unwrap_err();
    assert!(no_password.contains("DASHBOARD_SMTP_PASSWORD"));
    assert!(!no_password.contains("DASHBOARD_SMTP_USERNAME"));
    assert!(!no_password.contains("DASHBOARD_TURNSTILE_SECRET"));

    assert!(
        check(|c| {
            configure(c);
            c.smtp_from = "nobody".into();
        })
        .is_err()
    );
}

const ADMIN_ROUTES: [(&str, &str, &str); 18] = [
    ("GET", "/admin/accounts", ""),
    ("GET", "/admin/accounts/{email}", ""),
    ("POST", "/admin/accounts/{email}/verify", ""),
    (
        "POST",
        "/admin/accounts/{email}/access-level",
        r#"{"level":-1}"#,
    ),
    ("GET", "/admin/game-accounts", ""),
    (
        "POST",
        "/admin/game-accounts",
        r#"{"login":"gmaster","password":"supersecret1"}"#,
    ),
    (
        "POST",
        "/admin/game-accounts/{login}/access-level",
        r#"{"level":-1}"#,
    ),
    (
        "POST",
        "/admin/game-accounts/{login}/password",
        r#"{"password":"supersecret1"}"#,
    ),
    ("GET", "/admin/monitor/services", ""),
    ("GET", "/admin/monitor/series", ""),
    ("GET", "/admin/monitor/clients", ""),
    (
        "POST",
        "/admin/monitor/clients/disconnect",
        r#"{"service":"game_server","id":1,"connectedMs":1}"#,
    ),
    ("GET", "/admin/ip-bans", ""),
    ("POST", "/admin/ip-bans", r#"{"ip":"203.0.113.9"}"#),
    ("PUT", "/admin/ip-bans/{ip}", r#"{"ip":"203.0.113.9"}"#),
    ("DELETE", "/admin/ip-bans/{ip}", ""),
    ("GET", "/admin/logs/streams", ""),
    ("GET", "/admin/logs/search", ""),
];

fn admin_url(route: &str) -> String {
    let path = route
        .replace("{email}", "nobody%40example.com")
        .replace("{login}", "nobody")
        .replace("{ip}", "203.0.113.7");
    assert!(!path.contains('{'), "fill in the parameter of {route}");
    format!("/api/v1{path}")
}

#[tokio::test]
async fn every_admin_route_refuses_everybody_but_admins() {
    let (app, pool) = test_app().await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    let helper = verified_master(&pool, &app, "helper@example.com").await;
    update_master(&pool, "helper@example.com", "\"accessLevel\" = 99").await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    for (method, route, body) in ADMIN_ROUTES {
        let url = admin_url(route);
        let body = || serde_json::from_str(body).ok();

        let refused = call(&app, method, &url, "", body()).await;
        assert_eq!(
            refused.status,
            StatusCode::UNAUTHORIZED,
            "{method} {route}, no session"
        );

        for (who, cookie) in [("player", &player), ("helper", &helper)] {
            let refused = call(&app, method, &url, cookie, body()).await;
            assert_eq!(
                refused.status,
                StatusCode::FORBIDDEN,
                "{method} {route} as {who}"
            );
            assert_eq!(refused.code(), "forbidden");
        }

        let status = call(&app, method, &url, &admin, body()).await.status;
        assert!(
            ![400, 401, 403, 405, 415, 422, 500].contains(&status.as_u16()),
            "{method} {route} as an admin: {status}"
        );
    }
}

/// axum cannot list its routes: paths come from the router's `Debug` text,
/// methods from the `Allow` header of a 405.
#[tokio::test]
async fn the_admin_route_table_is_complete() {
    use std::collections::BTreeSet;

    let (app, _pool) = test_app().await;
    let router = format!("{:?}", dashboard_api::routes::api_router());
    let mut served = BTreeSet::new();
    for path in router.split('"').filter(|text| text.starts_with("/admin")) {
        let response = call(&app, "PATCH", &admin_url(path), "", None).await;
        assert_eq!(response.status, StatusCode::METHOD_NOT_ALLOWED, "{path}");
        let allow = response.header("allow").expect("a 405 names the methods");
        for method in allow.split(',').map(str::trim) {
            // axum answers HEAD with the GET handler.
            if method != "HEAD" {
                served.insert(format!("{method} {path}"));
            }
        }
    }
    let listed: BTreeSet<String> = ADMIN_ROUTES
        .iter()
        .map(|(method, path, _)| format!("{method} {path}"))
        .collect();
    assert_eq!(served, listed);
}

#[tokio::test]
async fn me_reports_admin_status() {
    let (app, pool) = test_app().await;

    let player = verified_master(&pool, &app, "player@example.com").await;
    let me = get(&app, "/api/v1/auth/me", &player).await;
    assert_eq!(me.body["isAdmin"], false);

    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let me = get(&app, "/api/v1/auth/me", &admin).await;
    assert_eq!(me.body["isAdmin"], true);
}

#[tokio::test]
async fn an_admin_lists_master_accounts_with_counts() {
    let (app, pool) = test_app().await;
    let admin = admin_and_alice(&pool, &app).await;
    add_game_account(&pool, "alice@example.com", "alice2").await;
    add_character(&pool, "alice1", 1, "Shen", 42, 1).await;
    add_character(&pool, "alice2", 2, "Mira", 7, 2).await;

    let body = get_ok(&app, "/api/v1/admin/accounts", &admin).await;
    assert_eq!(body["total"], 2, "both masters, the admin included");

    let alice = body["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["email"] == "alice@example.com")
        .expect("alice should be listed");
    assert_eq!(alice["gameAccounts"], 2);
    assert_eq!(alice["characters"], 2);
    assert_eq!(alice["isVerified"], true);
    assert_eq!(alice["accessLevel"], 0);

    let found = get(&app, "/api/v1/admin/accounts?q=alice2", &admin).await;
    let body = found.body;
    assert_eq!(body["total"], 1);
    assert_eq!(body["accounts"][0]["email"], "alice@example.com");
}

#[tokio::test]
async fn admin_account_detail_shows_game_accounts_and_characters() {
    let (app, pool) = test_app().await;
    let admin = admin_and_alice(&pool, &app).await;
    add_character(&pool, "alice1", 1, "Shen", 42, 1).await;

    let body = get_ok(&app, "/api/v1/admin/accounts/alice%40example.com", &admin).await;
    assert_eq!(body["master"]["email"], "alice@example.com");
    assert_eq!(body["gameAccounts"][0]["login"], "alice1");
    assert_eq!(body["gameAccounts"][0]["accessLevel"], 0);
    assert!(body["gameAccounts"][0].get("lastIp").is_some());
    assert_eq!(body["characters"][0]["name"], "Shen");
    assert!(body["master"].get("password").is_none());
    assert!(body["gameAccounts"][0].get("password").is_none());

    let missing = get(&app, "/api/v1/admin/accounts/nobody%40example.com", &admin).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn admin_account_detail_is_not_a_search() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    verified_master(&pool, &app, "malice@example.com").await;

    for path in ["alice%40example.com", "Alice%40Example.com"] {
        let detail = get(&app, &format!("/api/v1/admin/accounts/{path}"), &admin).await;
        assert_eq!(detail.status, StatusCode::OK, "{path}");
        assert_eq!(detail.body["master"]["email"], "alice@example.com");
    }

    let part = get(&app, "/api/v1/admin/accounts/lice", &admin).await;
    assert_eq!(part.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_admin_can_ban_and_unban_a_game_account() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;

    let banned = post(
        &app,
        "/api/v1/admin/game-accounts/alice1/access-level",
        &admin,
        serde_json::json!({ "level": -100 }),
    )
    .await;
    assert_eq!(banned.status, StatusCode::NO_CONTENT);

    let level: i32 = scalar("SELECT \"accessLevel\" FROM accounts WHERE login = 'alice1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        level, -100,
        "the login server refuses accessLevel < 0 — this is the game ban"
    );

    let unbanned = post(
        &app,
        "/api/v1/admin/game-accounts/alice1/access-level",
        &admin,
        serde_json::json!({ "level": 0 }),
    )
    .await;
    assert_eq!(unbanned.status, StatusCode::NO_CONTENT);

    let level: i32 = scalar("SELECT \"accessLevel\" FROM accounts WHERE login = 'alice1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(level, 0);
}

#[tokio::test]
async fn the_admin_api_never_raises_an_access_level() {
    let (app, pool) = test_app().await;
    let admin = admin_and_alice(&pool, &app).await;

    for path in [
        "/api/v1/admin/game-accounts/alice1/access-level",
        "/api/v1/admin/accounts/alice%40example.com/access-level",
    ] {
        let response = post(&app, path, &admin, serde_json::json!({ "level": 100 })).await;
        assert_eq!(
            response.status,
            StatusCode::BAD_REQUEST,
            "{path} must refuse level > 0"
        );
    }

    let levels = access_levels(&pool, "lower(email) = 'alice@example.com'").await;
    assert!(
        levels.iter().all(|&l| l == 0),
        "nothing may have been promoted: {levels:?}"
    );
}

#[tokio::test]
async fn an_admin_cannot_touch_a_peer_or_themself() {
    let (app, pool) = test_app().await;
    let first = admin_master(&pool, &app, "first@example.com").await;
    admin_master(&pool, &app, "second@example.com").await;

    for target in ["second%40example.com", "first%40example.com"] {
        let response = post(
            &app,
            &format!("/api/v1/admin/accounts/{target}/access-level"),
            &first,
            serde_json::json!({ "level": -1 }),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::FORBIDDEN,
            "banning {target} must be refused"
        );
    }

    let levels = access_levels(&pool, "login IS NULL").await;
    assert!(
        levels.iter().all(|&l| l == 100),
        "both admins must be untouched: {levels:?}"
    );
}

#[tokio::test]
async fn a_banned_master_cannot_log_in_and_its_open_sessions_die() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let alice = verified_master(&pool, &app, "alice@example.com").await;

    let banned = post(
        &app,
        "/api/v1/admin/accounts/alice%40example.com/access-level",
        &admin,
        serde_json::json!({ "level": -1 }),
    )
    .await;
    assert_eq!(banned.status, StatusCode::NO_CONTENT);

    let me = get(&app, "/api/v1/auth/me", &alice).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);

    let login = login(&app, "alice@example.com", "correct-horse").await;
    assert_eq!(login.status, StatusCode::FORBIDDEN);
    assert_eq!(login.code(), "account_banned");
}

#[tokio::test]
async fn an_admin_resets_a_game_account_password() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;

    let weak = post(
        &app,
        "/api/v1/admin/game-accounts/alice1/password",
        &admin,
        serde_json::json!({ "password": "short" }),
    )
    .await;
    assert_eq!(
        weak.status,
        StatusCode::BAD_REQUEST,
        "the game's password rules still apply"
    );

    let reset = post(
        &app,
        "/api/v1/admin/game-accounts/alice1/password",
        &admin,
        serde_json::json!({ "password": "recovered-account" }),
    )
    .await;
    assert_eq!(reset.status, StatusCode::NO_CONTENT);

    let hash: String = scalar("SELECT password FROM accounts WHERE login = 'alice1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        commons::crypt::verify_password("recovered-account", &hash),
        "must be the game's own hash or the client cannot use it"
    );

    let master = post(
        &app,
        "/api/v1/admin/accounts/admin%40example.com/password",
        &admin,
        serde_json::json!({ "password": "does-not-matter" }),
    )
    .await;
    assert_eq!(
        master.status,
        StatusCode::NOT_FOUND,
        "no such route may exist"
    );
}

#[tokio::test]
async fn an_admin_can_force_verify_a_master() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    register(&app, "alice@example.com").await;

    let verified = post(
        &app,
        "/api/v1/admin/accounts/alice%40example.com/verify",
        &admin,
        serde_json::json!({}),
    )
    .await;
    assert_eq!(verified.status, StatusCode::NO_CONTENT);

    assert_eq!(is_verified(&pool, "alice@example.com").await, Some(1));
}

#[tokio::test]
async fn game_account_search_reaches_masterless_rows() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    q(
        "INSERT INTO accounts (login, password, email, is_verified, lastactive, \"accessLevel\")
         VALUES ('orphan1', 'x', NULL, NULL, 0, 0)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let body = get_ok(&app, "/api/v1/admin/game-accounts?q=orph", &admin).await;
    assert_eq!(body[0]["login"], "orphan1");
    assert_eq!(body[0]["email"], serde_json::Value::Null);
}

#[tokio::test]
async fn the_master_list_sorts_by_whitelisted_columns() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "zz-admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    verified_master(&pool, &app, "bob@example.com").await;

    add_game_account(&pool, "bob@example.com", "bobgame").await;
    add_character(&pool, "bobgame", 1, "Kai", 30, 1).await;
    add_character(&pool, "bobgame", 2, "Rin", 12, 2).await;

    let emails = |body: &serde_json::Value| texts(&body["accounts"], "/email");

    let by_email = get(&app, "/api/v1/admin/accounts?sort=email&dir=asc", &admin).await;
    assert_eq!(by_email.status, StatusCode::OK);
    assert_eq!(
        emails(&by_email.body),
        [
            "alice@example.com",
            "bob@example.com",
            "zz-admin@example.com"
        ]
    );

    let by_chars = get(
        &app,
        "/api/v1/admin/accounts?sort=characters&dir=desc",
        &admin,
    )
    .await;
    assert_eq!(emails(&by_chars.body)[0], "bob@example.com");

    let bad = get(&app, "/api/v1/admin/accounts?sort=lastIP", &admin).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let bad_dir = get(&app, "/api/v1/admin/accounts?dir=sideways", &admin).await;
    assert_eq!(bad_dir.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_admin_creates_a_gm_game_account_at_their_own_level() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let created = post(
        &app,
        "/api/v1/admin/game-accounts",
        &admin,
        serde_json::json!({ "login": "gmalt", "password": "supersecret1" }),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED);

    let (level, email): (i32, String) =
        q("SELECT \"accessLevel\", email FROM accounts WHERE login = 'gmalt'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        level, 100,
        "the GM game account must copy the admin's level"
    );
    assert_eq!(email, "admin@example.com");

    let hash: String = scalar("SELECT password FROM accounts WHERE login = 'gmalt'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(commons::crypt::verify_password("supersecret1", &hash));

    let taken = post(
        &app,
        "/api/v1/admin/game-accounts",
        &admin,
        serde_json::json!({ "login": "gmalt", "password": "supersecret1" }),
    )
    .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.code(), "login_taken");

    let player = verified_master(&pool, &app, "player@example.com").await;
    let refused = post(
        &app,
        "/api/v1/admin/game-accounts",
        &player,
        serde_json::json!({ "login": "sneaky", "password": "supersecret1" }),
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
}

async fn fake_siteverify() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/siteverify", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 1024];
                loop {
                    let n = match stream.read(&mut tmp).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&tmp[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    if let Some(head_end) = text.find("\r\n\r\n") {
                        let content_length = text
                            .lines()
                            .find_map(|l| {
                                let (name, value) = l.split_once(':')?;
                                if name.eq_ignore_ascii_case("content-length") {
                                    value.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        if buf.len() >= head_end + 4 + content_length {
                            break;
                        }
                    }
                }
                let request = String::from_utf8_lossy(&buf);
                let body = if request.contains("response=good-token") {
                    r#"{"success":true}"#
                } else {
                    r#"{"success":false,"error-codes":["invalid-input-response"]}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    url
}

async fn test_app_with_turnstile() -> (axum::Router, TestPool) {
    let url = fake_siteverify().await;
    test_app_with(test_config(), |mut app| {
        app.turnstile = dashboard_api::turnstile::TurnstileVerifier::for_tests("secret", &url);
        app
    })
    .await
}

async fn alice_with_captcha(app: &axum::Router, form: &str, token: &str) -> Reply {
    let body = serde_json::json!({
        "email": "alice@example.com",
        "password": "correct-horse",
        "captchaToken": token,
    });
    post(app, &format!("/api/v1/auth/{form}"), "", body).await
}

async fn assert_captcha_wanted(app: &axum::Router, form: &str, tokenless: Reply) {
    tokenless.assert_refused(StatusCode::TOO_MANY_REQUESTS, "captcha_required");
    let rejected = alice_with_captcha(app, form, "stale-token").await;
    rejected.assert_refused(StatusCode::FORBIDDEN, "captcha_failed");
}

async fn post_as_ip(app: &axum::Router, path: &str, ip: &str, body: serde_json::Value) -> Reply {
    let headers = [("CF-Connecting-IP", ip)];
    send(app, request("POST", path, &headers, Some(body))).await
}

#[tokio::test]
async fn register_demands_a_captcha_when_the_verifier_is_enabled() {
    let (app, _pool) = test_app_with_turnstile().await;

    let missing = try_register(&app, "alice@example.com", "correct-horse").await;
    assert_captcha_wanted(&app, "register", missing).await;

    let good = alice_with_captcha(&app, "register", "good-token").await;
    assert_eq!(good.status, StatusCode::CREATED);
}

#[tokio::test]
async fn forgot_password_works_without_a_captcha_when_disabled() {
    let (app, pool) = test_app().await;
    verified_master(&pool, &app, "alice@example.com").await;

    let response = post(
        &app,
        "/api/v1/auth/forgot-password",
        "",
        serde_json::json!({ "email": "alice@example.com" }),
    )
    .await;
    assert_eq!(response.status, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn forgot_password_requires_a_captcha_and_is_rate_limited() {
    let (app, _pool) = test_app_with_turnstile().await;

    let missing = post(
        &app,
        "/api/v1/auth/forgot-password",
        "",
        serde_json::json!({ "email": "alice@example.com" }),
    )
    .await;
    assert_eq!(missing.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(missing.code(), "captcha_required");

    for _ in 0..5 {
        let accepted = post(
            &app,
            "/api/v1/auth/forgot-password",
            "",
            serde_json::json!({ "email": "ghost@example.com", "captchaToken": "good-token" }),
        )
        .await;
        assert_eq!(accepted.status, StatusCode::ACCEPTED);
    }

    let throttled = post(
        &app,
        "/api/v1/auth/forgot-password",
        "",
        serde_json::json!({ "email": "ghost@example.com", "captchaToken": "good-token" }),
    )
    .await;
    assert_eq!(throttled.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(throttled.code(), "rate_limited");
}

async fn resend_as(app: &axum::Router, ip: &str, cookie: &str) -> StatusCode {
    let headers = [("CF-Connecting-IP", ip), ("cookie", cookie)];
    let path = "/api/v1/auth/resend-verification";
    let body = Some(serde_json::json!({}));
    send(app, request("POST", path, &headers, body))
        .await
        .status
}

async fn register_from(app: &axum::Router, ip: &str, email: &str) -> String {
    let body = serde_json::json!({ "email": email, "password": "correct-horse" });
    let registered = post_as_ip(app, "/api/v1/auth/register", ip, body).await;
    assert_eq!(registered.status, StatusCode::CREATED);
    registered.cookie()
}

#[tokio::test]
async fn an_account_can_ask_for_three_verification_mails_an_hour() {
    let (app, _pool) = test_app().await;
    let alice = register_from(&app, "198.51.100.1", "alice@example.com").await;
    let bob = register_from(&app, "198.51.100.2", "bob@example.com").await;

    for i in 0..3 {
        let status = resend_as(&app, &format!("203.0.113.{i}"), &alice).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    let throttled = resend_as(&app, "203.0.113.9", &alice).await;
    assert_eq!(throttled, StatusCode::TOO_MANY_REQUESTS);
    let other = resend_as(&app, "203.0.113.9", &bob).await;
    assert_eq!(other, StatusCode::ACCEPTED, "nobody else is held up");
}

#[tokio::test]
async fn an_address_can_ask_for_ten_verification_mails_an_hour() {
    let (app, _pool) = test_app().await;
    let mut cookies = Vec::new();
    for i in 0..4 {
        let ip = format!("198.51.100.{i}");
        cookies.push(register_from(&app, &ip, &format!("user{i}@example.com")).await);
    }

    // No account is over its own budget; the address has spent its ten.
    for (account, mails) in [(0, 3), (1, 3), (2, 3), (3, 1)] {
        for _ in 0..mails {
            let status = resend_as(&app, "203.0.113.7", &cookies[account]).await;
            assert_eq!(status, StatusCode::ACCEPTED);
        }
    }
    let throttled = resend_as(&app, "203.0.113.7", &cookies[3]).await;
    assert_eq!(throttled, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn throttled_login_demands_then_accepts_a_captcha() {
    let (app, _pool) = test_app_with_turnstile().await;
    let registered = alice_with_captcha(&app, "register", "good-token").await;
    assert_eq!(registered.status, StatusCode::CREATED);

    for _ in 0..5 {
        let attempt = login(&app, "alice@example.com", "wrong-horse").await;
        assert_eq!(attempt.status, StatusCode::UNAUTHORIZED);
    }

    let challenged = login(&app, "alice@example.com", "correct-horse").await;
    assert_captcha_wanted(&app, "login", challenged).await;

    let assisted = alice_with_captcha(&app, "login", "good-token").await;
    assert_eq!(assisted.status, StatusCode::OK);

    let plain = login(&app, "alice@example.com", "correct-horse").await;
    assert_eq!(plain.status, StatusCode::OK);
}

#[tokio::test]
async fn the_cf_header_separates_rate_limit_buckets() {
    let (app, _pool) = test_app().await;

    for i in 0..5 {
        let response = post_as_ip(
            &app,
            "/api/v1/auth/register",
            "203.0.113.7",
            serde_json::json!({
                "email": format!("user{i}@example.com"),
                "password": "correct-horse",
            }),
        )
        .await;
        assert_eq!(response.status, StatusCode::CREATED);
    }

    let throttled = post_as_ip(
        &app,
        "/api/v1/auth/register",
        "203.0.113.7",
        serde_json::json!({ "email": "user5@example.com", "password": "correct-horse" }),
    )
    .await;
    assert_eq!(throttled.status, StatusCode::TOO_MANY_REQUESTS);

    let other = post_as_ip(
        &app,
        "/api/v1/auth/register",
        "198.51.100.2",
        serde_json::json!({ "email": "bob@example.com", "password": "correct-horse" }),
    )
    .await;
    assert_eq!(other.status, StatusCode::CREATED);
}

async fn test_monitor(targets: &str) -> Arc<dashboard_api::monitor::Monitor> {
    Arc::new(dashboard_api::monitor::Monitor::new(
        dashboard_api::monitor::store::MetricsDb::in_memory()
            .await
            .unwrap(),
        dashboard_api::monitor::parse_targets(targets).unwrap(),
        5,
        7,
    ))
}

async fn test_app_with_monitor(
    targets: &str,
) -> (axum::Router, TestPool, Arc<dashboard_api::monitor::Monitor>) {
    let monitor = test_monitor(targets).await;
    let attached = Some(monitor.clone());
    let (app, pool) = test_app_with(test_config(), |app| app.with_monitor(attached)).await;
    (app, pool, monitor)
}

type Requests = Arc<std::sync::Mutex<Vec<String>>>;

async fn fake_channel(answer: impl Fn(&str) -> String + Send + 'static) -> (String, Requests) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let requests = Requests::default();
    let seen = requests.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (read, mut write) = stream.into_split();
            let mut line = String::new();
            BufReader::new(read).read_line(&mut line).await.unwrap();
            let answer = answer(&line);
            seen.lock().unwrap().push(line);
            let _ = write.write_all(answer.as_bytes()).await;
            let _ = write.shutdown().await;
        }
    });
    (addr, requests)
}

async fn fake_monitor_channel(body: String) -> (String, Requests) {
    fake_channel(move |_| body.clone()).await
}

fn monitor_line(service: &str, ts: u64, packets_in: u64, connections_open: u64) -> String {
    let mut metrics = std::collections::BTreeMap::new();
    metrics.insert("packets_in".to_string(), packets_in);
    metrics.insert("connections_open".to_string(), connections_open);
    commons::monitor::Sample {
        ts_ms: ts,
        started_ms: 1_000,
        interval_ms: 5000,
        cpu_micros: 2500,
        rss_bytes: Some(64 << 20),
        heap_bytes: None,
        metrics,
    }
    .to_json_line(service)
}

#[tokio::test]
async fn monitor_and_log_routes_say_disabled_rather_than_not_found() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    for route in [
        "/api/v1/admin/monitor/services",
        "/api/v1/admin/monitor/series?service=game_server",
        "/api/v1/admin/monitor/clients",
        "/api/v1/admin/logs/streams",
    ] {
        let answer = get(&app, route, &admin).await;
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE, "{route}");
        assert_eq!(answer.code(), "unavailable", "{route}");
    }
}

#[tokio::test]
async fn polled_samples_are_stored_and_served_bucketed() {
    let body = [
        monitor_line("game_server", 1_759_000_000_000, 10, 3),
        monitor_line("game_server", 1_759_000_005_000, 20, 5),
        monitor_line("game_server", 1_759_000_010_000, 30, 4),
    ]
    .concat();
    let (addr, requests) = fake_monitor_channel(body).await;
    let (app, pool, monitor) =
        test_app_with_monitor(&format!("game_server={addr},login_server=127.0.0.1:1")).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let targets = dashboard_api::monitor::parse_targets(&format!(
        "game_server={addr},login_server=127.0.0.1:1"
    ))
    .unwrap();
    for t in &targets {
        monitor.poll(t).await;
    }
    monitor.poll(&targets[0]).await;
    assert_eq!(
        *requests.lock().unwrap(),
        vec!["since 0\n".to_string(), "since 1759000010000\n".to_string()]
    );

    let services = get(&app, "/api/v1/admin/monitor/services", &admin)
        .await
        .body;
    let game = &services["services"][0];
    assert_eq!(game["service"], "game_server");
    assert_eq!(game["up"], true);
    assert_eq!(game["lastSampleTs"], 1_759_000_010_000i64);
    assert!(game["uptimeSeconds"].as_i64().unwrap() > 0);
    let login = &services["services"][1];
    assert_eq!(login["up"], false, "nothing listens on port 1");
    assert!(login["lastError"].is_string());
    assert!(login["uptimeSeconds"].is_null());

    let series = get(
        &app,
        "/api/v1/admin/monitor/series?service=game_server\
                 &from=1759000000000&to=1759000015000&maxPoints=2\
                 &metrics=packets_in,connections_open",
        &admin,
    )
    .await
    .body;
    assert_eq!(series["bucketMs"], 15_000);
    assert_eq!(
        series["ts"],
        serde_json::json!([1_758_999_990_000i64, 1_759_000_005_000i64])
    );
    assert_eq!(series["samples"], serde_json::json!([1, 2]));
    assert_eq!(series["intervalMs"], serde_json::json!([5000, 10000]));
    assert_eq!(
        series["series"]["packets_in"],
        serde_json::json!([10.0, 50.0])
    );
    assert_eq!(
        series["series"]["connections_open"],
        serde_json::json!([3.0, 5.0])
    );
    assert_eq!(series["aggregation"]["packets_in"], "sum");
    assert_eq!(series["aggregation"]["connections_open"], "max");
}

fn client_line(service: &str, id: u64, stage: &str, account: Option<&str>) -> String {
    let record = commons::monitor::clients::ClientRecord {
        service: service.to_string(),
        id,
        ip: "10.0.0.7".into(),
        port: 51234,
        connected_ms: 1_759_000_000_000,
        stage: stage.into(),
        account: account.map(str::to_string),
        character: None,
        hwid: None,
        traffic: commons::monitor::clients::Traffic::default(),
        details: serde_json::Map::new(),
    };
    format!("{}\n", serde_json::to_string(&record).unwrap())
}

#[tokio::test]
async fn clients_are_merged_across_servers_and_a_bad_target_is_reported() {
    let game_body = [
        client_line("game_server", 1, "lobby", Some("alice")),
        client_line("game_server", 2, "in_game", Some("bob")),
    ]
    .concat();
    let (game, game_requests) = fake_monitor_channel(game_body).await;
    let (swapped, _) = fake_monitor_channel(client_line("game_server", 9, "lobby", None)).await;
    let (app, pool, _monitor) = test_app_with_monitor(&format!(
        "game_server={game},login_server={swapped},other=127.0.0.1:1"
    ))
    .await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let response = get(&app, "/api/v1/admin/monitor/clients", &admin)
        .await
        .body;
    assert_eq!(
        *game_requests.lock().unwrap(),
        vec!["clients\n".to_string()]
    );
    let clients = response["clients"].as_array().unwrap();
    assert_eq!(clients.len(), 2, "only the game server's rows: {response}");
    assert_eq!(clients[1]["account"], "bob");
    assert_eq!(clients[1]["connectedMs"], 1_759_000_000_000i64);
    assert!(response["nowMs"].as_i64().unwrap() > 0);

    let sources = response["sources"].as_array().unwrap();
    assert_eq!(sources[0]["service"], "game_server");
    assert_eq!(sources[0]["up"], true);
    assert_eq!(sources[1]["up"], false);
    assert!(
        sources[1]["error"]
            .as_str()
            .unwrap()
            .contains("MonitorTargets")
    );
    assert_eq!(sources[2]["up"], false, "nothing listens on port 1");
}

async fn fake_kicking_channel(clients: String, kickable: Vec<u64>) -> (String, Requests) {
    fake_channel(move |line| match line.trim().strip_prefix("kick ") {
        Some(rest) => {
            let id: u64 = rest.split_whitespace().next().unwrap().parse().unwrap();
            format!("{{\"kicked\":{}}}\n", kickable.contains(&id))
        }
        None => clients.clone(),
    })
    .await
}

#[tokio::test]
async fn an_admin_disconnects_one_client_by_id_and_start() {
    let (game, requests) = fake_kicking_channel(String::new(), vec![2]).await;
    let (app, pool, _monitor) = test_app_with_monitor(&format!("game_server={game}")).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    let disconnect = |cookie: &str, service: &str, id: u64| {
        let body = serde_json::json!({ "service": service, "id": id, "connectedMs": 1_759_000_000_000i64 });
        let path = "/api/v1/admin/monitor/clients/disconnect";
        request("POST", path, &[("cookie", cookie)], Some(body))
    };

    let refused = send(&app, disconnect(&player, "game_server", 2)).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    let ok = send(&app, disconnect(&admin, "game_server", 2)).await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
    assert_eq!(
        *requests.lock().unwrap(),
        vec!["kick 2 1759000000000\n".to_string()]
    );

    let gone = send(&app, disconnect(&admin, "game_server", 3)).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND, "already disconnected");
    let unknown = send(&app, disconnect(&admin, "nope", 2)).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_ban_with_disconnect_kicks_every_covered_client_on_every_server() {
    let ip_client = |service: &str, id: u64, ip: &str| {
        let mut record: serde_json::Value =
            serde_json::from_str(&client_line(service, id, "lobby", None)).unwrap();
        record["ip"] = ip.into();
        format!("{record}\n")
    };
    let game_body = [
        ip_client("game_server", 1, "10.1.2.7"),
        ip_client("game_server", 2, "10.1.3.8"),
    ]
    .concat();
    let (game, game_requests) = fake_kicking_channel(game_body, vec![1, 2]).await;
    let (login, login_requests) =
        fake_kicking_channel(ip_client("login_server", 5, "10.1.2.9"), vec![5]).await;
    let (app, pool, _monitor) =
        test_app_with_monitor(&format!("game_server={game},login_server={login}")).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let response = post(
        &app,
        "/api/v1/admin/ip-bans",
        &admin,
        serde_json::json!({ "ip": "10.1.2.0", "reason": "bots", "disconnect": true }),
    )
    .await;
    assert_eq!(response.status, StatusCode::CREATED);
    let body = response.body;
    assert_eq!(body["disconnected"], 2, "{body}");
    assert_eq!(body["disconnectErrors"], serde_json::json!([]));
    assert_eq!(body["ban"]["ip"], "10.1.2.0");
    assert_eq!(body["ban"]["expiresAt"], serde_json::Value::Null);
    assert_eq!(body["ban"]["bannedBy"], "admin@example.com");

    let kicks = |r: &Requests| -> Vec<String> {
        r.lock()
            .unwrap()
            .iter()
            .filter(|l| l.starts_with("kick"))
            .cloned()
            .collect()
    };
    assert_eq!(kicks(&game_requests), vec!["kick 1 1759000000000\n"]);
    assert_eq!(kicks(&login_requests), vec!["kick 5 1759000000000\n"]);

    let (expires, reason): (i64, String) =
        q("SELECT expires_at, reason FROM ip_bans WHERE ip = '10.1.2.0'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((expires, reason.as_str()), (0, "bots"));
}

#[tokio::test]
async fn ip_bans_are_listed_edited_and_lifted() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    let in_an_hour = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .to_i64()
        + 3_600_000;

    let list = get(&app, "/api/v1/admin/ip-bans", &player).await;
    assert_eq!(list.status, StatusCode::FORBIDDEN);

    let created = post(
        &app,
        "/api/v1/admin/ip-bans",
        &admin,
        serde_json::json!({ "ip": " 1.2.3.4 ", "expiresAt": in_an_hour, "disconnect": true }),
    )
    .await
    .body;
    assert_eq!(created["ban"]["ip"], "1.2.3.4");
    assert_eq!(created["ban"]["expiresAt"], in_an_hour);
    assert_eq!(created["disconnected"], 0);
    assert_eq!(created["disconnectErrors"].as_array().unwrap().len(), 1);

    let bad = post(
        &app,
        "/api/v1/admin/ip-bans",
        &admin,
        serde_json::json!({ "ip": "1.2.3.*" }),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    post(
        &app,
        "/api/v1/admin/ip-bans",
        &admin,
        serde_json::json!({ "ip": "5.6.7.8" }),
    )
    .await;

    let edited = call(
        &app,
        "PUT",
        "/api/v1/admin/ip-bans/1.2.3.4",
        &admin,
        Some(serde_json::json!({ "ip": "1.2.3.0", "expiresAt": null, "reason": "subnet" })),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK);
    let edited = edited.body;
    assert_eq!(edited["ip"], "1.2.3.0");
    assert_eq!(edited["expiresAt"], serde_json::Value::Null);

    let clash = call(
        &app,
        "PUT",
        "/api/v1/admin/ip-bans/1.2.3.0",
        &admin,
        Some(serde_json::json!({ "ip": "5.6.7.8" })),
    )
    .await;
    assert_eq!(clash.status, StatusCode::BAD_REQUEST);
    let missing = call(
        &app,
        "PUT",
        "/api/v1/admin/ip-bans/9.9.9.9",
        &admin,
        Some(serde_json::json!({ "ip": "9.9.9.9" })),
    )
    .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    let list = get(&app, "/api/v1/admin/ip-bans", &admin).await.body;
    let ips: Vec<&str> = list["bans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["ip"].as_str().unwrap())
        .collect();
    assert_eq!(ips.len(), 2);
    assert!(ips.contains(&"1.2.3.0") && ips.contains(&"5.6.7.8"));
    assert!(list["nowMs"].as_i64().unwrap() > 0);

    let lifted = call(
        &app,
        "DELETE",
        "/api/v1/admin/ip-bans/1.2.3.0",
        &admin,
        None,
    )
    .await;
    assert_eq!(lifted.status, StatusCode::NO_CONTENT);
    let again = call(
        &app,
        "DELETE",
        "/api/v1/admin/ip-bans/1.2.3.0",
        &admin,
        None,
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn series_rejects_unknown_services_and_metrics() {
    let (app, pool, _monitor) = test_app_with_monitor("game_server=127.0.0.1:1").await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let unknown_service = get(
        &app,
        "/api/v1/admin/monitor/series?service=dashboard_api",
        &admin,
    )
    .await;
    assert_eq!(unknown_service.status, StatusCode::NOT_FOUND);
    let unknown_metric = get(
        &app,
        "/api/v1/admin/monitor/series?service=game_server&metrics=password",
        &admin,
    )
    .await;
    assert_eq!(unknown_metric.status, StatusCode::BAD_REQUEST);
    let missing = get(&app, "/api/v1/admin/monitor/series", &admin).await;
    assert_eq!(missing.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_target_answering_as_another_service_is_refused_not_stored() {
    let (addr, _) = fake_monitor_channel(monitor_line("game_server", 5000, 1, 1)).await;
    let (_app, _pool, monitor) = test_app_with_monitor(&format!("login_server={addr}")).await;
    let target =
        &dashboard_api::monitor::parse_targets(&format!("login_server={addr}")).unwrap()[0];
    monitor.poll(target).await;
    let status = &monitor.statuses()[0];
    assert!(!status.up);
    assert!(
        status
            .last_error
            .as_deref()
            .unwrap()
            .contains("check MonitorTargets")
    );
    assert_eq!(monitor.db.last_ts("login_server").await.unwrap(), None);
    assert_eq!(monitor.db.last_ts("game_server").await.unwrap(), None);
}

struct ScratchRoot(std::path::PathBuf);

impl ScratchRoot {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "dashboard-api-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("log/audit")).unwrap();
        Self(dir)
    }

    fn slash(&self) -> String {
        format!("{}/", self.0.display())
    }
}

impl Drop for ScratchRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn game_server_channel(root: &ScratchRoot) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(commons::monitor::serve(
        listener,
        "game_server",
        Some(commons::logsearch::Source::resolve(
            "game_server",
            &root.slash(),
            "log/audit",
        )),
    ));
    addr
}

async fn test_app_with_logs(
    root: &ScratchRoot,
    concurrency: usize,
) -> (
    axum::Router,
    TestPool,
    Arc<dashboard_api::logsearch::LogSearch>,
) {
    let addr = game_server_channel(root).await;
    test_app_with_logs_at(root, concurrency, &format!("game_server={addr}")).await
}

async fn test_app_with_logs_at(
    root: &ScratchRoot,
    concurrency: usize,
    targets: &str,
) -> (
    axum::Router,
    TestPool,
    Arc<dashboard_api::logsearch::LogSearch>,
) {
    let monitor = test_monitor(targets).await;
    let ls = Arc::new(dashboard_api::logsearch::LogSearch::new(
        commons::logsearch::Source::resolve(
            "dashboard_api",
            &root.slash(),
            dashboard_api::logsearch::DASHBOARD_AUDIT_DIR,
        ),
        commons::logsearch::Bounds {
            max_bytes: 64 * 1024 * 1024,
            deadline: std::time::Duration::from_secs(10),
        },
        concurrency,
    ));
    let attached = Some(ls.clone());
    let (app, pool) = test_app_with(test_config(), |app| {
        app.with_log_search(attached).with_monitor(Some(monitor))
    })
    .await;
    (app, pool, ls)
}

fn write_game_log(root: &ScratchRoot) {
    let mut lines = String::new();
    for i in 0..5 {
        let level = if i == 3 { "ERROR" } else { "INFO" };
        let _ = writeln!(
            lines,
            "{{\"timestamp\":\"2026-08-14T0{i}:00:00Z\",\"level\":\"{level}\",\"message\":\"event {i}\",\"target\":\"gameserver\"}}"
        );
    }
    std::fs::write(root.0.join("log/game_server.2026-08-14.json"), lines).unwrap();
    std::fs::write(
        root.0.join("log/audit/chat.2026-08-14.ndjson"),
        "{\"event\":\"say\",\"text\":\"hello from bob\",\"ip\":\"203.0.113.9\",\"ts\":\"2026-08-14T01:30:00Z\"}\n",
    )
    .unwrap();
    std::fs::write(
        root.0.join("log/dashboard_api.2026-08-14.json"),
        "{\"timestamp\":\"2026-08-14T06:00:00Z\",\"level\":\"INFO\",\"message\":\"dashboard up\"}\n",
    )
    .unwrap();
}

const DAY: &str = "from=1786665600000&to=1786752000000";

#[tokio::test]
async fn admins_list_streams_and_page_through_a_search() {
    let root = ScratchRoot::new("logs-search");
    write_game_log(&root);
    let (app, pool, _) = test_app_with_logs(&root, 2).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let streams = get(&app, "/api/v1/admin/logs/streams", &admin).await.body;
    let names: Vec<(&str, &str)> = streams["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["service"].as_str().unwrap(),
                s["stream"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        vec![
            ("game_server", "diagnostic"),
            ("game_server", "audit:chat"),
            ("dashboard_api", "diagnostic"),
        ]
    );
    assert_eq!(streams["streams"][0]["oldest"], 1_786_665_600_000i64);
    assert_eq!(streams["sources"][0]["up"], true);

    let first = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}&limit=2"),
        &admin,
    )
    .await
    .body;
    let msgs = |v: &serde_json::Value| texts(&v["hits"], "/line/message");
    assert_eq!(msgs(&first), vec!["event 4", "event 3"]);
    assert_eq!(first["stopped"], "limit");
    assert_eq!(first["truncated"], false);
    let cursor = first["cursor"].as_str().unwrap();

    let rest = get(
        &app,
        &format!(
            "/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}&cursor={cursor}"
        ),
        &admin,
    )
    .await
    .body;
    assert_eq!(msgs(&rest), vec!["event 2", "event 1", "event 0"]);
    assert!(rest["cursor"].is_null());

    let errors = get(
        &app,
        &format!(
            "/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}&level=warn"
        ),
        &admin,
    )
    .await
    .body;
    assert_eq!(msgs(&errors), vec!["event 3"]);

    let chat = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=game_server&stream=audit:chat&{DAY}&q=BOB"),
        &admin,
    )
    .await
    .body;
    assert_eq!(chat["hits"][0]["line"]["text"], "hello from bob");
    assert_eq!(chat["service"], "game_server");
    assert_eq!(chat["stream"], "audit:chat");

    let own = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=dashboard_api&stream=diagnostic&{DAY}"),
        &admin,
    )
    .await
    .body;
    assert_eq!(msgs(&own), vec!["dashboard up"]);
}

#[tokio::test]
async fn a_server_that_is_down_is_named_not_mistaken_for_one_without_logs() {
    let root = ScratchRoot::new("logs-down");
    write_game_log(&root);
    let (app, pool, _) = test_app_with_logs_at(&root, 2, "game_server=127.0.0.1:1").await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let streams = get(&app, "/api/v1/admin/logs/streams", &admin).await.body;
    assert_eq!(streams["sources"][0]["service"], "game_server");
    assert_eq!(streams["sources"][0]["up"], false);
    assert!(streams["sources"][0]["error"].is_string());
    assert_eq!(streams["streams"][0]["service"], "dashboard_api");

    let search = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}"),
        &admin,
    )
    .await;
    assert_eq!(search.status, StatusCode::BAD_GATEWAY);
}

fn record_audit(name: &str) -> (ScratchRoot, commons::audit::AuditGuard) {
    let root = ScratchRoot::new(name);
    let config = commons::audit::AuditConfig::load_from(&root.slash());
    let guard = commons::audit::init(&root.slash(), &config);
    (root, guard)
}

fn gmaudit_records(root: &ScratchRoot) -> Vec<serde_json::Value> {
    let file = std::fs::read_dir(root.0.join("log/audit"))
        .unwrap()
        .filter_map(Result::ok)
        .find(|e| {
            let name = e.file_name().into_string().unwrap();
            name.starts_with("gmaudit.") && name != "gmaudit.ndjson"
        })
        .expect("a gmaudit file");
    std::fs::read_to_string(file.path())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[tokio::test]
async fn every_ban_is_attributed_in_gmaudit() {
    let (audit_root, guard) = record_audit("bans-gmaudit");
    let (app, pool) = test_app().await;
    let admin = admin_and_alice(&pool, &app).await;

    let ban = serde_json::json!({ "ip": "1.2.3.4" });
    for (method, path, body) in [
        (
            "POST",
            "accounts/alice%40example.com/access-level",
            Some(serde_json::json!({ "level": -1 })),
        ),
        (
            "POST",
            "game-accounts/alice1/access-level",
            Some(serde_json::json!({ "level": -100 })),
        ),
        ("POST", "ip-bans", Some(ban.clone())),
        ("PUT", "ip-bans/1.2.3.4", Some(ban)),
        ("DELETE", "ip-bans/1.2.3.4", None),
    ] {
        let response = call(&app, method, &format!("/api/v1/admin/{path}"), &admin, body).await;
        assert!(response.status.is_success(), "{method} {path}");
    }
    drop(guard);

    let records = gmaudit_records(&audit_root);
    let events: Vec<&str> = records
        .iter()
        .map(|r| r["event"].as_str().unwrap())
        .collect();
    assert_eq!(
        events,
        [
            "set_master_access_level",
            "set_game_account_access_level",
            "ip_ban",
            "ip_ban_edit",
            "ip_unban",
        ]
    );
    assert!(records.iter().all(|r| r["admin"] == "admin@example.com"));
    assert_eq!(records[0]["target"], "alice@example.com");
    assert_eq!(records[1]["target"], "alice1");
    assert_eq!(records[1]["previous_level"], 0);
    assert_eq!(records[1]["access_level"], -100);
}

#[tokio::test]
async fn every_search_is_attributed_in_gmaudit() {
    let (audit_root, guard) = record_audit("logs-gmaudit");
    let root = ScratchRoot::new("logs-gmaudit-data");
    write_game_log(&root);
    let (app, pool, _) = test_app_with_logs(&root, 2).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let response = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=game_server&stream=audit:chat&{DAY}&q=bob"),
        &admin,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    drop(guard);

    let records = gmaudit_records(&audit_root);
    let record = records.last().unwrap();
    assert_eq!(record["event"], "log_search");
    assert_eq!(record["admin"], "admin@example.com");
    assert_eq!(record["stream"], "audit:chat");
    assert_eq!(record["q"], "bob");
}

#[tokio::test]
async fn searches_past_the_concurrency_cap_are_refused_not_queued() {
    let root = ScratchRoot::new("logs-busy");
    write_game_log(&root);
    let (app, pool, ls) = test_app_with_logs(&root, 1).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let _held = ls.permits.clone().try_acquire_owned().unwrap();
    let response = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}"),
        &admin,
    )
    .await;
    assert_eq!(response.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn search_refuses_unknown_services_streams_and_bad_patterns() {
    let root = ScratchRoot::new("logs-bad");
    let (app, pool, _) = test_app_with_logs(&root, 2).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    for (query, status) in [
        (
            "service=login_server&stream=diagnostic",
            StatusCode::NOT_FOUND,
        ),
        (
            "service=game_server&stream=../../etc/passwd",
            StatusCode::BAD_REQUEST,
        ),
        (
            "service=game_server&stream=diagnostic&regex=true&q=(",
            StatusCode::BAD_REQUEST,
        ),
        (
            "service=game_server&stream=audit:chat&level=warn",
            StatusCode::BAD_REQUEST,
        ),
        ("stream=diagnostic", StatusCode::BAD_REQUEST),
    ] {
        let response = get(&app, &format!("/api/v1/admin/logs/search?{query}"), &admin).await;
        assert_eq!(response.status, status, "{query}");
    }
}

#[tokio::test]
async fn logs_from_a_target_answering_as_another_service_are_refused() {
    let root = ScratchRoot::new("logs-swapped");
    write_game_log(&root);
    let addr = game_server_channel(&root).await;
    let (app, pool, _) = test_app_with_logs_at(&root, 2, &format!("login_server={addr}")).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let streams = get(&app, "/api/v1/admin/logs/streams", &admin).await.body;
    assert_eq!(streams["sources"][0]["up"], false);
    assert!(
        streams["sources"][0]["error"]
            .as_str()
            .unwrap()
            .contains("check MonitorTargets")
    );
    assert!(
        streams["streams"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["service"] == "dashboard_api"),
        "the game server's streams must not be listed as the login server's"
    );

    let search = get(
        &app,
        &format!("/api/v1/admin/logs/search?service=login_server&stream=diagnostic&{DAY}"),
        &admin,
    )
    .await;
    assert_eq!(search.status, StatusCode::BAD_GATEWAY);
    let body = search.body;
    assert!(
        body.to_string().contains("check MonitorTargets"),
        "got {body}"
    );
}
