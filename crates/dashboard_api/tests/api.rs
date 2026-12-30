//! End-to-end tests over the real axum stack and the real schema.
//!
//! The schema comes from the migrations, so these tests exercise exactly the
//! column names, nullability and indexes the live database has — including the
//! partial unique index that is the only thing stopping two master accounts
//! from sharing an address.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use dashboard_api::config::DashboardConfig;
use dashboard_api::state::App;
use entities::sea_orm::DatabaseConnection;
use http_body_util::BodyExt;
use tower::ServiceExt;

mod sql;
use sql::{TestPool, q, scalar};

fn test_config() -> DashboardConfig {
    DashboardConfig {
        // No status channel in tests — the probe reports offline.
        status_channel_address: String::new(),
        // No poller in tests; monitor tests attach one explicitly.
        monitor_targets: String::new(),
        metrics_database: String::new(),
        metrics_poll_seconds: 5,
        metrics_retention_days: 7,
        // No log search in tests; its tests attach their own roots.
        log_search_enabled: false,
        log_search_max_bytes: 256 * 1024 * 1024,
        log_search_timeout_ms: 3000,
        log_search_concurrency: 2,
        bind_address: "127.0.0.1".into(),
        port: 0,
        public_base_url: "http://localhost".into(),
        site_base_url: "https://battlecrab.com".into(),
        allowed_origins: "battlecrab.com".into(),
        // No catalog in tests: items come back with placeholder names, which
        // the items test asserts on explicitly.
        game_data_dir: String::new(),
        database_url: String::new(),
        database_max_connections: 1,
        session_secret: "test-secret".into(),
        session_ttl_days: 7,
        registration_enabled: true,
        min_password_length: 8,
        max_password_length: 45,
        max_login_length: 45,
        // Deliberately small so the cap is reachable in a test without
        // hammering the endpoint.
        max_game_accounts: 3,
        login_rate_limit: 5,
        login_rate_window_secs: 300,
        admin_access_level: 100,
        // Email stays disabled in tests: the mailer then logs instead of
        // sending, so nothing tries to reach an SMTP server.
        smtp_host: String::new(),
        email_off: false,
        smtp_port: 587,
        smtp_from: "BattleCrab <no-reply@battlecrab.com>".into(),
        smtp_username: String::new(),
        smtp_password: String::new(),
        // Captcha stays disabled by default, same rationale as SMTP. Tests
        // that exercise the enabled path swap in `TurnstileVerifier::for_tests`.
        turnstile_secret: String::new(),
        captcha_off: false,
        alert_webhook: String::new(),
    }
}

async fn test_app() -> (axum::Router, TestPool) {
    let pool = TestPool::migrated().await;
    let db: DatabaseConnection = pool.db.clone();

    let state = Arc::new(App::new(db, test_config()));
    (dashboard_api::app(state), pool)
}

/// `test_app`, but with `/server/status` pointed at `channel` (a `host:port`
/// running something that speaks the login server's status line).
async fn test_app_with_status_channel(channel: &str) -> (axum::Router, TestPool) {
    let pool = TestPool::migrated().await;
    let db: DatabaseConnection = pool.db.clone();
    let mut config = test_config();
    config.status_channel_address = channel.to_string();
    let state = Arc::new(App::new(db, config));
    (dashboard_api::app(state), pool)
}

/// Stand in for the login server's status channel: accept one connection,
/// write `line`, close. Returns the address to point the dashboard at.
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

/// Adds a game account under a master address — the row the dashboard will
/// create in a later milestone, and the only thing `characters` can hang off.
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

/// axum's ConnectInfo extractor needs a peer address; `oneshot` doesn't set one.
fn with_peer(mut req: Request<Body>) -> Request<Body> {
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(SocketAddr::from((
            [127, 0, 0, 1],
            1234,
        ))));
    req
}

fn post(path: &str, body: serde_json::Value) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("POST")
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

fn post_with_cookie(path: &str, cookie: &str, body: serde_json::Value) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("POST")
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .header(header::COOKIE, cookie)
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

/// Registers a master account, confirms its address, and returns the session
/// cookie.
///
/// Game-account creation is gated on a confirmed address, so the interesting
/// state for these tests is "verified", not "just registered". The column is
/// set directly rather than through the link — the link itself has its own test
/// (`a_master_account_starts_unverified_and_the_link_verifies_it`).
async fn verified_master(pool: &TestPool, app: &axum::Router, email: &str) -> String {
    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": email, "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(registered.status(), StatusCode::CREATED);

    q("UPDATE accounts SET is_verified = 1 WHERE login IS NULL AND email = ?")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();

    session_cookie(&registered)
}

/// A verified master promoted to admin the only way that exists: a direct
/// `accessLevel` write, as an operator with DB access would do it. There is
/// deliberately no API path to reach this state.
async fn admin_master(pool: &TestPool, app: &axum::Router, email: &str) -> String {
    let cookie = verified_master(pool, app, email).await;
    q("UPDATE accounts SET \"accessLevel\" = 100 WHERE login IS NULL AND email = ?")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
    cookie
}

fn get_with_cookie(path: &str, cookie: &str) -> Request<Body> {
    with_peer(
        Request::builder()
            .uri(path)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap(),
    )
}

fn session_cookie(response: &axum::http::Response<Body>) -> String {
    response
        .headers()
        .get(header::SET_COOKIE)
        .expect("expected a session cookie")
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

async fn body_json(response: axum::http::Response<Body>) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

#[tokio::test]
async fn register_stores_the_hash_the_game_client_expects() {
    let (app, pool) = test_app().await;

    let response = app
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "Alice@Example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    // This is the acceptance test for the whole design: the stored value must be
    // one the login server verifies, salted as it writes them itself — the game
    // accounts created under this master reuse the hash, so a mismatch here
    // produces accounts the real client cannot log into.
    //
    // `login` must be NULL and the address stored lowercased: that pair is what
    // marks the row a master account rather than something the game can see.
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
async fn a_game_account_cannot_sign_into_the_dashboard() {
    let (app, pool) = test_app().await;

    // A game account carrying the same address as a master must never satisfy
    // the dashboard login — otherwise a leaked sub-account password would open
    // the owner's dashboard.
    q(
        "INSERT INTO accounts (login, password, email, is_verified, lastactive, \"accessLevel\")
         VALUES ('alice', ?, 'alice@example.com', NULL, 0, 0)",
    )
    .bind(commons::crypt::hash_password("correct-horse"))
    .execute(&pool)
    .await
    .unwrap();

    let response = app
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn registration_requires_something_that_looks_like_an_address() {
    let (app, _pool) = test_app().await;

    for bad in [
        "alice",
        "alice@localhost",
        "alice@",
        "@example.com",
        "a b@c.d",
    ] {
        let response = app
            .clone()
            .oneshot(post(
                "/api/v1/auth/register",
                serde_json::json!({ "email": bad, "password": "correct-horse" }),
            ))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "{bad} should not be accepted as an email address"
        );
    }
}

#[tokio::test]
async fn register_then_login_then_read_characters() {
    let (app, pool) = test_app().await;

    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(registered.status(), StatusCode::CREATED);

    // Characters hang off a *game* account, which is linked to the master by
    // the shared address.
    add_game_account(&pool, "alice@example.com", "alice1").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, sex, race, classid, online, onlinetime, \"lastAccess\")
         VALUES ('alice1', 1, 'Shen', 42, 0, 1, 10, 1, 3600, 100)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let logged_in = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(logged_in.status(), StatusCode::OK);
    let cookie = session_cookie(&logged_in);

    let chars = app
        .oneshot(get_with_cookie("/api/v1/account/characters", &cookie))
        .await
        .unwrap();
    assert_eq!(chars.status(), StatusCode::OK);

    let body = body_json(chars).await;
    assert_eq!(body[0]["name"], "Shen");
    assert_eq!(body[0]["level"], 42);
    // The projection must not leak columns the API has no business exposing.
    assert!(body[0].get("x").is_none());
    assert!(body[0].get("accessLevel").is_none());
}

#[tokio::test]
async fn characters_are_scoped_to_the_session_account() {
    let (app, pool) = test_app().await;

    for name in ["alice@example.com", "mallory@example.com"] {
        app.clone()
            .oneshot(post(
                "/api/v1/auth/register",
                serde_json::json!({ "email": name, "password": "correct-horse" }),
            ))
            .await
            .unwrap();
    }
    add_game_account(&pool, "alice@example.com", "alice1").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\")
         VALUES ('alice1', 1, 'AliceChar', 10, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let logged_in = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "mallory@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    let cookie = session_cookie(&logged_in);

    let chars = app
        .oneshot(get_with_cookie("/api/v1/account/characters", &cookie))
        .await
        .unwrap();
    let body = body_json(chars).await;
    assert_eq!(
        body.as_array().unwrap().len(),
        0,
        "must not see another account's characters"
    );
}

#[tokio::test]
async fn deleted_characters_are_hidden() {
    let (app, pool) = test_app().await;
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    add_game_account(&pool, "alice@example.com", "alice1").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, deletetime, \"lastAccess\")
         VALUES ('alice1', 1, 'Doomed', 10, 999999, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let logged_in = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    let cookie = session_cookie(&logged_in);

    let chars = app
        .oneshot(get_with_cookie("/api/v1/account/characters", &cookie))
        .await
        .unwrap();
    assert_eq!(body_json(chars).await.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn characters_from_every_game_account_are_listed_together() {
    let (app, pool) = test_app().await;

    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    let cookie = session_cookie(&registered);

    // Two game accounts under one master, plus a third under someone else.
    add_game_account(&pool, "alice@example.com", "alice1").await;
    add_game_account(&pool, "alice@example.com", "alice2").await;
    add_game_account(&pool, "mallory@example.com", "mallory1").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\") VALUES
         ('alice1', 1, 'First', 10, 200),
         ('alice2', 2, 'Second', 20, 100),
         ('mallory1', 3, 'NotYours', 30, 300)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let chars = app
        .clone()
        .oneshot(get_with_cookie("/api/v1/account/characters", &cookie))
        .await
        .unwrap();
    let body = body_json(chars).await;
    let names: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["First", "Second"], "ordered by lastAccess desc");
    // The owning game account has to come along, or the UI cannot group them.
    assert_eq!(body[0]["accountName"], "alice1");
    assert_eq!(body[1]["accountName"], "alice2");

    let listed = app
        .oneshot(get_with_cookie("/api/v1/account/game-accounts", &cookie))
        .await
        .unwrap();
    assert_eq!(
        body_json(listed).await,
        serde_json::json!(["alice1", "alice2"])
    );
}

#[tokio::test]
async fn character_items_split_by_location_with_worn_gear_first() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\")
         VALUES ('alice1', 1, 'Shen', 42, 100)",
    )
    .execute(&pool)
    .await
    .unwrap();
    // A worn weapon, adena in the bag, and a warehoused stack — plus another
    // character's row that must not bleed in.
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

    let response = app
        .oneshot(get_with_cookie(
            "/api/v1/account/characters/Shen/items",
            &cookie,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;

    let inventory = body["inventory"].as_array().unwrap();
    assert_eq!(inventory.len(), 2);
    // Worn gear leads, bag follows.
    assert_eq!(inventory[0]["itemId"], 12000);
    assert_eq!(inventory[0]["equipped"], true);
    assert_eq!(inventory[0]["enchant"], 7);
    // The paperdoll slot (here 5 = right hand) comes along for worn items so
    // the UI can place them on the equipment doll; bag items carry null.
    assert_eq!(inventory[0]["slot"], 5);
    assert_eq!(inventory[1]["itemId"], 57);
    assert_eq!(inventory[1]["count"], 25000);
    assert_eq!(inventory[1]["equipped"], false);
    assert_eq!(inventory[1]["slot"], serde_json::Value::Null);
    // Tests run without a datapack (GameDataDir is empty), so enrichment
    // falls back to placeholders rather than dropping rows.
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
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\")
         VALUES ('mallory1', 3, 'NotYours', 30, 300)",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 404 for a character that exists but is someone else's, and 404 for one
    // that does not exist at all — indistinguishable on purpose.
    for name in ["NotYours", "NoSuchChar"] {
        let response = app
            .clone()
            .oneshot(get_with_cookie(
                &format!("/api/v1/account/characters/{name}/items"),
                &cookie,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{name}");
    }
}

#[tokio::test]
async fn a_game_account_is_created_under_the_masters_address() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    let created = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/account/game-accounts",
            &cookie,
            serde_json::json!({ "login": "Alice1", "password": "game-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    assert_eq!(body_json(created).await["login"], "alice1");

    // The whole ownership model is "same address, non-null login, NULL
    // is_verified". Each part is load-bearing: the address is the only link
    // back to the master, the login is what the game matches on, and a
    // non-NULL is_verified would make this row look like a second identity.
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

    let listed = app
        .oneshot(get_with_cookie("/api/v1/account/game-accounts", &cookie))
        .await
        .unwrap();
    assert_eq!(body_json(listed).await, serde_json::json!(["alice1"]));
}

/// The exploit this design exists to prevent: a game account carries its
/// master's address, so if the dashboard login ever matched on address alone, a
/// game password would open the owner's dashboard.
#[tokio::test]
async fn a_dashboard_created_game_account_cannot_sign_into_the_dashboard() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    app.clone()
        .oneshot(post_with_cookie(
            "/api/v1/account/game-accounts",
            &cookie,
            serde_json::json!({ "login": "alice1", "password": "game-password" }),
        ))
        .await
        .unwrap();

    let response = app
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "game-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_unverified_master_cannot_create_game_accounts() {
    let (app, _pool) = test_app().await;

    // Registered but never confirmed — the address may belong to someone else.
    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    let cookie = session_cookie(&registered);

    let response = app
        .oneshot(post_with_cookie(
            "/api/v1/account/game-accounts",
            &cookie,
            serde_json::json!({ "login": "alice1", "password": "game-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        body_json(response).await["error"]["code"],
        "email_not_verified"
    );
}

#[tokio::test]
async fn creating_a_game_account_requires_a_session() {
    let (app, _pool) = test_app().await;

    let response = app
        .oneshot(post(
            "/api/v1/account/game-accounts",
            serde_json::json!({ "login": "alice1", "password": "game-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// A taken login must be refused rather than reassigned — an UPDATE-shaped bug
/// here would let anyone take over an existing account by "creating" it.
#[tokio::test]
async fn a_login_taken_by_another_master_is_refused_and_left_untouched() {
    let (app, pool) = test_app().await;
    add_game_account(&pool, "mallory@example.com", "taken").await;

    let cookie = verified_master(&pool, &app, "alice@example.com").await;
    let response = app
        .oneshot(post_with_cookie(
            "/api/v1/account/game-accounts",
            &cookie,
            serde_json::json!({ "login": "taken", "password": "game-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(body_json(response).await["error"]["code"], "login_taken");

    // Still Mallory's, with Mallory's password.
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

    // Someone else being at the cap must not consume Alice's allowance.
    add_game_account(&pool, "mallory@example.com", "mallory1").await;

    // test_config caps at 3.
    for n in 1..=3 {
        let response = app
            .clone()
            .oneshot(post_with_cookie(
                "/api/v1/account/game-accounts",
                &cookie,
                serde_json::json!({ "login": format!("alice{n}"), "password": "game-password" }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED, "account {n} of 3");
    }

    let over = app
        .oneshot(post_with_cookie(
            "/api/v1/account/game-accounts",
            &cookie,
            serde_json::json!({ "login": "alice4", "password": "game-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(over.status(), StatusCode::CONFLICT);
    assert_eq!(
        body_json(over).await["error"]["code"],
        "too_many_game_accounts"
    );

    // The refusal must not have written the row anyway.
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
        let response = app
            .clone()
            .oneshot(post_with_cookie(
                "/api/v1/account/game-accounts",
                &cookie,
                serde_json::json!({ "login": login, "password": password }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{why}");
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

    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    let cookie = session_cookie(&registered);
    assert_eq!(body_json(registered).await["isVerified"], false);

    // The token is what the mail would have carried; mail is disabled in tests,
    // so mint the same one the handler does.
    let key = dashboard_api::auth::SigningKey::new("test-secret");
    let token = dashboard_api::auth::token::issue_verify_email(&key, "alice@example.com");

    let verified = app
        .clone()
        .oneshot(with_peer(
            Request::builder()
                .uri(format!("/api/v1/account/email/verify?token={token}"))
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(verified.status(), StatusCode::NO_CONTENT);

    let is_verified: Option<i32> = scalar("SELECT is_verified FROM accounts WHERE login IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(is_verified, Some(1));

    let me = app
        .oneshot(get_with_cookie("/api/v1/auth/me", &cookie))
        .await
        .unwrap();
    assert_eq!(body_json(me).await["isVerified"], true);
}

/// The address is the account's identity and the only record of which game
/// accounts belong to it, so there is no endpoint to change it. A session must
/// not be able to reach one by any spelling.
#[tokio::test]
async fn there_is_no_change_email_endpoint() {
    let (app, pool) = test_app().await;
    let cookie = verified_master(&pool, &app, "alice@example.com").await;

    let response = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/account/email",
            &cookie,
            serde_json::json!({ "email": "attacker@example.com" }),
        ))
        .await
        .unwrap();
    assert!(
        response.status().is_client_error(),
        "POST /account/email answered {} — the change-email flow is supposed to be gone",
        response.status()
    );

    // And nothing moved.
    let (email,): (String,) = q("SELECT email FROM accounts WHERE login IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(email, "alice@example.com");
}

#[tokio::test]
async fn duplicate_registration_is_rejected() {
    let (app, _pool) = test_app().await;
    let body = serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" });

    let first = app
        .clone()
        .oneshot(post("/api/v1/auth/register", body.clone()))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::CREATED);

    // Same address in different case must still collide — addresses are
    // normalized, and the partial unique index is case-insensitive to match.
    let second = app
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "ALICE@EXAMPLE.COM", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn login_with_a_wrong_password_is_rejected() {
    let (app, _pool) = test_app().await;
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    let response = app
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "wrong-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_account_and_wrong_password_are_indistinguishable() {
    let (app, _pool) = test_app().await;
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    let wrong_password = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "nope-nope-nope" }),
        ))
        .await
        .unwrap();
    let no_such_account = app
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "nobody@example.com", "password": "nope-nope-nope" }),
        ))
        .await
        .unwrap();

    assert_eq!(wrong_password.status(), no_such_account.status());
    assert_eq!(
        body_json(wrong_password).await,
        body_json(no_such_account).await
    );
}

#[tokio::test]
async fn protected_routes_reject_missing_and_forged_cookies() {
    let (app, _pool) = test_app().await;
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    let no_cookie = app
        .clone()
        .oneshot(with_peer(
            Request::builder()
                .uri("/api/v1/account/characters")
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(no_cookie.status(), StatusCode::UNAUTHORIZED);

    let forged = app
        .oneshot(get_with_cookie(
            "/api/v1/account/characters",
            "bc_session=alice|99999999999|deadbeef",
        ))
        .await
        .unwrap();
    assert_eq!(forged.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn changing_the_password_invalidates_the_old_session() {
    let (app, _pool) = test_app().await;
    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    let old_cookie = session_cookie(&registered);

    // Sanity: the cookie works before the change.
    let before = app
        .clone()
        .oneshot(get_with_cookie("/api/v1/auth/me", &old_cookie))
        .await
        .unwrap();
    assert_eq!(before.status(), StatusCode::OK);

    let changed = app
        .clone()
        .oneshot(with_peer(
            Request::builder()
                .method("POST")
                .uri("/api/v1/account/password")
                .header(header::CONTENT_TYPE, "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .header(header::COOKIE, &old_cookie)
                .body(Body::from(
                    serde_json::json!({
                        "currentPassword": "correct-horse",
                        "newPassword": "battery-staple"
                    })
                    .to_string(),
                ))
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(changed.status(), StatusCode::NO_CONTENT);

    // The old cookie signed over the old hash — it must be dead now. This is
    // the design's only session-revocation mechanism (DASHBOARD.md §5.3).
    let after = app
        .oneshot(get_with_cookie("/api/v1/auth/me", &old_cookie))
        .await
        .unwrap();
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_is_rate_limited() {
    let (app, _pool) = test_app().await;
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    let mut saw_rate_limit = false;
    for _ in 0..10 {
        let response = app
            .clone()
            .oneshot(post(
                "/api/v1/auth/login",
                serde_json::json!({ "email": "alice@example.com", "password": "wrong-horse" }),
            ))
            .await
            .unwrap();
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            saw_rate_limit = true;
            break;
        }
    }
    assert!(saw_rate_limit, "brute force must eventually be throttled");
}

/// Anyone can type an account's address with a wrong password. That slows down
/// guessing at the account, from any address, but does not keep its owner out.
#[tokio::test]
async fn strangers_cannot_lock_the_owner_out() {
    let (app, _pool) = test_app().await;
    let login = |ip: &str, password: &str| {
        app.clone().oneshot(post_as_ip(
            "/api/v1/auth/login",
            ip,
            serde_json::json!({ "email": "alice@example.com", "password": password }),
        ))
    };
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    // Twice the account's budget of 5, each from an address of its own.
    for i in 0..10 {
        let response = login(&format!("203.0.113.{i}"), "wrong-horse").await;
        assert_eq!(response.unwrap().status(), StatusCode::UNAUTHORIZED);
    }
    // One address gets three tries now instead of its usual five.
    for expected in [
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::TOO_MANY_REQUESTS,
    ] {
        let response = login("192.0.2.1", "wrong-horse").await.unwrap();
        assert_eq!(response.status(), expected);
    }

    let owner = login("198.51.100.2", "correct-horse").await.unwrap();
    assert_eq!(owner.status(), StatusCode::OK);
}

/// Signing in to an account of one's own does not refill the address's budget
/// for guessing at others.
#[tokio::test]
async fn a_sign_in_does_not_buy_more_guesses() {
    let (app, _pool) = test_app().await;
    let login = |email: String, password: &str| {
        app.clone().oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": email, "password": password }),
        ))
    };
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "mallory@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    // Budget 5. A new victim each time, so that only the address adds up.
    for i in 0..5 {
        let own = login("mallory@example.com".into(), "correct-horse").await;
        assert_eq!(own.unwrap().status(), StatusCode::OK, "round {i}");
        let guess = login(format!("victim{i}@example.com"), "guess").await;
        assert_eq!(guess.unwrap().status(), StatusCode::UNAUTHORIZED);
    }
    let guess = login("victim5@example.com".into(), "guess").await.unwrap();
    assert_eq!(guess.status(), StatusCode::TOO_MANY_REQUESTS);
}

/// A master account from before the salted hashes signs in, gets a salted one,
/// and a session that is good for it.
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
        let response = app
            .clone()
            .oneshot(post(
                "/api/v1/auth/login",
                serde_json::json!({ "email": "alice@example.com", "password": password }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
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
        let me = app
            .clone()
            .oneshot(get_with_cookie(
                "/api/v1/auth/me",
                &session_cookie(&response),
            ))
            .await
            .unwrap();
        assert_eq!(me.status(), StatusCode::OK, "the session is good");
    }
}

/// An address no account can have is a failed sign-in like any other, but is not
/// remembered: it spends no budget.
#[tokio::test]
async fn an_over_long_address_is_refused_before_the_limiter() {
    let (app, _pool) = test_app().await;
    let login = |email: String| {
        app.clone().oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": email, "password": "wrong-horse" }),
        ))
    };
    // Twice the budget of 5.
    for _ in 0..10 {
        let response = login(format!("{}@example.com", "a".repeat(243)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            body_json(response).await["error"]["code"],
            "invalid_credentials"
        );
    }
    let normal = login("alice@example.com".into()).await.unwrap();
    assert_eq!(
        normal.status(),
        StatusCode::UNAUTHORIZED,
        "budget untouched"
    );
}

/// One address walking through account names leaves no more of them in the
/// limiter than its own budget allows.
#[tokio::test]
async fn an_address_over_its_limit_adds_no_account_keys() {
    let pool = TestPool::migrated().await;
    let state = Arc::new(App::new(pool.db.clone(), test_config()));
    let app = dashboard_api::app(state.clone());
    for i in 0..6 {
        let response = app
            .clone()
            .oneshot(post(
                "/api/v1/auth/login",
                serde_json::json!({ "email": format!("user{i}@example.com"), "password": "x" }),
            ))
            .await
            .unwrap();
        let expected = if i < 5 {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::TOO_MANY_REQUESTS
        };
        assert_eq!(response.status(), expected, "attempt {i}");
    }
    // The sixth name still has its whole budget, so it was not recorded; the
    // first one has spent an attempt.
    for (name, left) in [("user5", 5), ("user0", 4)] {
        let key = format!("account:{name}@example.com");
        let passed = (0..6).filter(|_| state.login_limiter.check(&key)).count();
        assert_eq!(passed, left, "{name}");
    }
}

/// The largest honest body fits: the longest address and password, and a
/// Turnstile token of its maximum 2048 characters. Anything far beyond is
/// refused unread.
#[tokio::test]
async fn request_bodies_are_limited() {
    let (app, _pool) = test_app().await;
    let login = |password: String| {
        app.clone().oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({
                "email": format!("{}@example.com", "a".repeat(242)),
                "password": password,
                "captchaToken": "t".repeat(2048),
            }),
        ))
    };
    let honest = login("p".repeat(45)).await.unwrap();
    assert_eq!(honest.status(), StatusCode::UNAUTHORIZED);
    let huge = login("p".repeat(20_000)).await.unwrap();
    assert_eq!(huge.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn weak_passwords_are_rejected_at_registration() {
    let (app, _pool) = test_app().await;
    let response = app
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "short" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn mutations_without_the_csrf_header_are_refused() {
    let (app, _pool) = test_app().await;

    // Exactly what a cross-site <form> POST can produce: no custom header.
    let response = app
        .oneshot(with_peer(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }).to_string(),
                ))
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn unknown_api_routes_404_instead_of_returning_the_spa() {
    let (app, _pool) = test_app().await;
    let response = app
        .oneshot(with_peer(
            Request::builder()
                .uri("/api/v1/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

/// **A crashed server leaves `characters.online` set, and that must not read as
/// players being online.** This endpoint used to answer straight from that
/// column with a hard-coded `online: true`, so a dead server kept reporting a
/// population. With no status channel reachable, the honest answer is offline
/// and zero — the rows below say otherwise and are ignored.
#[tokio::test]
async fn server_status_ignores_stale_online_rows_when_the_server_is_unreachable() {
    let (app, pool) = test_app().await; // no status channel configured
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, online, \"lastAccess\")
         VALUES ('alice', 1, 'A', 1, 1), ('bob', 2, 'B', 0, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let response = app
        .oneshot(with_peer(
            Request::builder()
                .uri("/api/v1/server/status")
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    assert_eq!(body["online"], false, "unreachable login server is offline");
    assert_eq!(
        body["playersOnline"], 0,
        "a leftover characters.online row is not a player"
    );
}

/// The whole point of the channel: status comes from the **live** login server.
/// Only a game server that is up counts, its players too: a login server alone
/// lets nobody in.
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
        let response = app
            .oneshot(get_with_cookie("/api/v1/server/status", ""))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_json(response).await;
        assert_eq!(body["online"], online, "{line}");
        assert_eq!(body["playersOnline"], players, "{line}");
        assert_eq!(body["servers"].as_array().unwrap().len(), servers, "{line}");
    }
}

/// A refused connection is offline, not a 500. The endpoint is public, so a
/// dead login server must not become an error page.
#[tokio::test]
async fn server_status_survives_a_dead_status_channel() {
    // Port 1 on loopback: nothing listens, connection refused immediately.
    let (app, _pool) = test_app_with_status_channel("127.0.0.1:1").await;
    let response = app
        .oneshot(with_peer(
            Request::builder()
                .uri("/api/v1/server/status")
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "offline, not an error");
    assert_eq!(body_json(response).await["online"], false);
}

// ---------------------------------------------------------------------------
// CORS
//
// The SPA calls this API from another origin (battlecrab.com ->
// api.battlecrab.com). Credentialed CORS fails closed and silently — the
// browser just reports a network error — so these assert the exact headers a
// browser requires rather than trusting the layer's defaults.
// ---------------------------------------------------------------------------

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

    let response = app
        .oneshot(preflight("/api/v1/auth/login", SITE, "POST"))
        .await
        .unwrap();
    let headers = response.headers();

    assert!(
        response.status().is_success(),
        "preflight must not fail: {}",
        response.status()
    );
    // Must echo the exact origin — "*" is rejected by browsers when credentials
    // are involved.
    assert_eq!(
        headers.get(header::ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        SITE
    );
    // Without this the browser sends no session cookie at all.
    assert_eq!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .unwrap(),
        "true"
    );

    // X-Requested-With must be allowed or every mutation is blocked by the
    // CSRF gate it exists to satisfy.
    let allowed = headers
        .get(header::ACCESS_CONTROL_ALLOW_HEADERS)
        .unwrap()
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    assert!(allowed.contains("x-requested-with"), "got: {allowed}");
    assert!(allowed.contains("content-type"), "got: {allowed}");
}

/// One path per method the website uses (`web/dashboard/src/lib/api.ts`).
#[tokio::test]
async fn every_method_the_site_uses_passes_the_preflight() {
    let (app, _pool) = test_app().await;

    for (method, path) in [
        ("GET", "/api/v1/auth/me"),
        ("POST", "/api/v1/admin/ip-bans"),
        ("PUT", "/api/v1/admin/ip-bans/1.2.3.4"),
        ("DELETE", "/api/v1/admin/ip-bans/1.2.3.4"),
    ] {
        let response = app
            .clone()
            .oneshot(preflight(path, SITE, method))
            .await
            .unwrap();
        let allowed = response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_METHODS)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(
            allowed.split(',').any(|m| m.trim() == method),
            "{method} is not in {allowed:?}"
        );
    }
}

#[tokio::test]
async fn preflight_from_an_unknown_origin_gets_no_grant() {
    let (app, _pool) = test_app().await;

    let response = app
        .oneshot(preflight(
            "/api/v1/auth/login",
            "https://evil.example",
            "POST",
        ))
        .await
        .unwrap();

    // The absence of the header is what makes the browser block it; a body or
    // status alone would not.
    assert!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none(),
        "must not grant access to an unlisted origin"
    );
}

#[tokio::test]
async fn actual_response_carries_cors_headers() {
    let (app, _pool) = test_app().await;

    let response = app
        .oneshot(with_peer(
            Request::builder()
                .uri("/api/v1/server/status")
                .header(header::ORIGIN, SITE)
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        SITE
    );
    // Shared caches must not serve one origin's grant to another.
    let vary = response
        .headers()
        .get(header::VARY)
        .unwrap()
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    assert!(
        vary.contains("origin"),
        "expected Vary: Origin, got: {vary}"
    );
}

#[tokio::test]
async fn error_responses_also_carry_cors_headers() {
    let (app, _pool) = test_app().await;

    // A 401 without CORS headers reaches the SPA as an opaque network error,
    // so it could not tell the user their credentials were wrong.
    let response = app
        .oneshot(with_peer(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(header::ORIGIN, SITE)
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        SITE
    );
}

#[tokio::test]
async fn session_cookie_is_usable_cross_origin() {
    let (app, _pool) = test_app().await;

    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    let set_cookie = registered
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();

    // battlecrab.com and api.battlecrab.com are cross-origin but same-*site*,
    // so Lax still sends the cookie. It must NOT be SameSite=Strict, which
    // would block it, and it must stay HttpOnly so script cannot read it.
    assert!(set_cookie.contains("SameSite=Lax"), "got: {set_cookie}");
    assert!(set_cookie.contains("HttpOnly"), "got: {set_cookie}");
    assert!(!set_cookie.contains("SameSite=Strict"), "got: {set_cookie}");
}

#[tokio::test]
async fn subdomains_of_the_site_domain_are_allowed_over_http_layer() {
    for origin in [
        "https://battlecrab.com",
        "https://www.battlecrab.com",
        "https://api.battlecrab.com",
        "https://play.battlecrab.com",
    ] {
        let (app, _pool) = test_app().await;
        let response = app
            .oneshot(preflight("/api/v1/auth/login", origin, "POST"))
            .await
            .unwrap();
        assert_eq!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .map(|v| v.to_str().unwrap()),
            Some(origin),
            "{origin} should be allowed",
        );
    }
}

#[tokio::test]
async fn foreign_and_lookalike_origins_are_refused_over_http_layer() {
    // `evilbattlecrab.com` is the one that a naive suffix match would let in,
    // and it is registerable by anyone.
    for origin in [
        "https://evilbattlecrab.com",
        "https://battlecrab.com.evil.example",
        "https://evil.example",
        "http://battlecrab.com",
        "null",
    ] {
        let (app, _pool) = test_app().await;
        let response = app
            .oneshot(preflight("/api/v1/auth/login", origin, "POST"))
            .await
            .unwrap();
        assert!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none(),
            "{origin} must NOT be granted access",
        );
    }
}

/// The link-preview card has to be reachable at the exact, unhashed URL that
/// `index.html` advertises in `og:image` — a crawler follows that URL and
/// nothing else.
#[tokio::test]
#[ignore = "needs the built website: `bun run build` in web/dashboard"]
async fn the_link_preview_image_is_served_at_a_stable_url() {
    let (app, _pool) = test_app().await;
    let response = app
        .oneshot(with_peer(
            Request::builder()
                .uri("/og-image.jpg")
                .body(Body::empty())
                .unwrap(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/jpeg",
        "a wrong content type makes some crawlers discard the image"
    );

    // It is NOT content-hashed, so the year-long immutable policy the hashed
    // bundles get would pin stale artwork that no deploy could replace.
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
    // JPEG magic — proves a real image came back rather than the SPA fallback,
    // which would be a 200 full of HTML.
    assert_eq!(
        &body[..2],
        &[0xff, 0xd8],
        "expected a JPEG, not the index.html fallback"
    );
}

// ---------------------------------------------------------------------------
// Security headers and start-up checks
// ---------------------------------------------------------------------------

fn header_of(response: &axum::http::Response<Body>, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .map(|value| value.to_str().unwrap().to_string())
}

#[tokio::test]
async fn every_api_answer_carries_the_security_headers() {
    let pool = TestPool::migrated().await;
    let mut config = test_config();
    config.public_base_url = "https://api.battlecrab.com".into();
    let app = dashboard_api::app(Arc::new(App::new(pool.db.clone(), config)));

    // An answer, a refusal, an unknown route and a preflight.
    for request in [
        get_with_cookie("/api/v1/health", ""),
        get_with_cookie("/api/v1/auth/me", ""),
        get_with_cookie("/api/v1/nothing-here", ""),
        preflight("/api/v1/auth/login", SITE, "POST"),
    ] {
        let path = request.uri().path().to_string();
        let response = app.clone().oneshot(request).await.unwrap();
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
            assert_eq!(
                header_of(&response, name).as_deref(),
                Some(value),
                "{name} of {path}"
            );
        }
    }
}

/// With or without a built website. The API's own policy would leave a blank
/// page.
#[tokio::test]
async fn pages_carry_the_security_headers_and_plain_http_no_hsts() {
    let (app, _pool) = test_app().await;
    let response = app.oneshot(get_with_cookie("/login", "")).await.unwrap();
    assert_eq!(
        header_of(&response, "x-frame-options").as_deref(),
        Some("DENY")
    );
    // `test_config` serves over http.
    assert_eq!(header_of(&response, "strict-transport-security"), None);
    let policy = header_of(&response, "content-security-policy").unwrap_or_default();
    assert!(!policy.contains("default-src 'none'"), "{policy}");
}

/// The website's own policy comes from its build.
#[tokio::test]
#[ignore = "needs the built website: `bun run build` in web/dashboard"]
async fn pages_carry_the_policy_of_the_websites_build() {
    let (app, _pool) = test_app().await;
    let response = app.oneshot(get_with_cookie("/login", "")).await.unwrap();
    let policy = header_of(&response, "content-security-policy").expect("the website's policy");
    assert!(policy.contains("default-src 'self'"), "{policy}");
    assert!(policy.contains("challenges.cloudflare.com"), "{policy}");
}

#[tokio::test]
async fn production_needs_captcha_and_email_or_an_explicit_off() {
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

    fn configure(c: &mut DashboardConfig) {
        c.turnstile_secret = "secret".into();
        c.smtp_host = "smtp.example.com".into();
        c.smtp_username = "user".into();
        c.smtp_password = "password".into();
    }
    assert_eq!(check(configure), Ok(()));

    // One lost secret is enough, and only that one is named.
    let no_password = check(|c| {
        configure(c);
        c.smtp_password = String::new();
    })
    .unwrap_err();
    assert!(no_password.contains("DASHBOARD_SMTP_PASSWORD"));
    assert!(!no_password.contains("DASHBOARD_SMTP_USERNAME"));
    assert!(!no_password.contains("DASHBOARD_TURNSTILE_SECRET"));

    // Everything is set, but the mailer refuses it.
    assert!(
        check(|c| {
            configure(c);
            c.smtp_from = "nobody".into();
        })
        .is_err()
    );
}

// ---------------------------------------------------------------------------
// Admin (DASHBOARD.md §16)
//
// The two properties everything below defends: the /admin surface is closed to
// ordinary sessions, and no admin action can ever move an access level upward.
// ---------------------------------------------------------------------------

/// Every route under `/admin`: method, path, and a body the route accepts, since
/// a body is read before the gate.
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

/// The address of a route of [`ADMIN_ROUTES`], naming nobody.
fn admin_url(route: &str) -> String {
    let path = route
        .replace("{email}", "nobody%40example.com")
        .replace("{login}", "nobody")
        .replace("{ip}", "203.0.113.7");
    assert!(!path.contains('{'), "fill in the parameter of {route}");
    format!("/api/v1{path}")
}

/// Each handler has to ask for an admin itself, so each one is tried: without a
/// session, with an ordinary one, and with one a level short of an admin's.
#[tokio::test]
async fn every_admin_route_refuses_everybody_but_admins() {
    let (app, pool) = test_app().await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    let helper = verified_master(&pool, &app, "helper@example.com").await;
    q("UPDATE accounts SET \"accessLevel\" = 99 WHERE login IS NULL AND email = ?")
        .bind("helper@example.com")
        .execute(&pool)
        .await
        .unwrap();
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    for (method, route, body) in ADMIN_ROUTES {
        let url = admin_url(route);
        let request = |cookie: &str| {
            request_with_cookie(method, &url, cookie, serde_json::from_str(body).ok())
        };

        let mut anonymous = request("");
        anonymous.headers_mut().remove(header::COOKIE);
        let refused = app.clone().oneshot(anonymous).await.unwrap();
        assert_eq!(
            refused.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {route}, no session"
        );

        for (who, cookie) in [("player", &player), ("helper", &helper)] {
            let refused = app.clone().oneshot(request(cookie)).await.unwrap();
            assert_eq!(
                refused.status(),
                StatusCode::FORBIDDEN,
                "{method} {route} as {who}"
            );
            // Not the 403 of the CSRF gate.
            assert_eq!(body_json(refused).await["error"]["code"], "forbidden");
        }

        // The same request from an admin is let through and understood.
        let status = app.clone().oneshot(request(&admin)).await.unwrap().status();
        assert!(
            ![400, 401, 403, 405, 415, 422, 500].contains(&status.as_u16()),
            "{method} {route} as an admin: {status}"
        );
    }
}

/// A new admin route has to join [`ADMIN_ROUTES`], or nothing tries it. axum has
/// no list of its routes: the paths come from the router's `Debug` text, the
/// methods from the `Allow` header of a 405.
#[tokio::test]
async fn the_admin_route_table_is_complete() {
    use std::collections::BTreeSet;

    let (app, _pool) = test_app().await;
    let router = format!("{:?}", dashboard_api::routes::api_router());
    let mut served = BTreeSet::new();
    for path in router.split('"').filter(|text| text.starts_with("/admin")) {
        // No route takes PATCH. One that does has to be asked another way.
        let response = app
            .clone()
            .oneshot(request_with_cookie("PATCH", &admin_url(path), "", None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED, "{path}");
        let allow = header_of(&response, "allow").expect("a 405 names the methods");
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
    let me = app
        .clone()
        .oneshot(get_with_cookie("/api/v1/auth/me", &player))
        .await
        .unwrap();
    assert_eq!(body_json(me).await["isAdmin"], false);

    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let me = app
        .oneshot(get_with_cookie("/api/v1/auth/me", &admin))
        .await
        .unwrap();
    assert_eq!(body_json(me).await["isAdmin"], true);
}

#[tokio::test]
async fn an_admin_lists_master_accounts_with_counts() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;

    add_game_account(&pool, "alice@example.com", "alice1").await;
    add_game_account(&pool, "alice@example.com", "alice2").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\") VALUES
         ('alice1', 1, 'Shen', 42, 1), ('alice2', 2, 'Mira', 7, 2)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let listed = app
        .clone()
        .oneshot(get_with_cookie("/api/v1/admin/accounts", &admin))
        .await
        .unwrap();
    assert_eq!(listed.status(), StatusCode::OK);
    let body = body_json(listed).await;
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

    // The search box answers "which master owns login alice2".
    let found = app
        .oneshot(get_with_cookie("/api/v1/admin/accounts?q=alice2", &admin))
        .await
        .unwrap();
    let body = body_json(found).await;
    assert_eq!(body["total"], 1);
    assert_eq!(body["accounts"][0]["email"], "alice@example.com");
}

#[tokio::test]
async fn admin_account_detail_shows_game_accounts_and_characters() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\")
         VALUES ('alice1', 1, 'Shen', 42, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let detail = app
        .clone()
        .oneshot(get_with_cookie(
            "/api/v1/admin/accounts/alice%40example.com",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(detail.status(), StatusCode::OK);
    let body = body_json(detail).await;
    assert_eq!(body["master"]["email"], "alice@example.com");
    assert_eq!(body["gameAccounts"][0]["login"], "alice1");
    // Admin-only columns the player API must never return.
    assert_eq!(body["gameAccounts"][0]["accessLevel"], 0);
    assert!(body["gameAccounts"][0].get("lastIp").is_some());
    assert_eq!(body["characters"][0]["name"], "Shen");
    // The hash must not leak to admins either.
    assert!(body["master"].get("password").is_none());
    assert!(body["gameAccounts"][0].get("password").is_none());

    let missing = app
        .oneshot(get_with_cookie(
            "/api/v1/admin/accounts/nobody%40example.com",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

/// The path names one account. A search for it also finds newer accounts whose
/// address contains this one, and masters of a game account named like it.
#[tokio::test]
async fn admin_account_detail_is_not_a_search() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    verified_master(&pool, &app, "malice@example.com").await;

    for path in ["alice%40example.com", "Alice%40Example.com"] {
        let detail = app
            .clone()
            .oneshot(get_with_cookie(
                &format!("/api/v1/admin/accounts/{path}"),
                &admin,
            ))
            .await
            .unwrap();
        assert_eq!(detail.status(), StatusCode::OK, "{path}");
        assert_eq!(
            body_json(detail).await["master"]["email"],
            "alice@example.com"
        );
    }

    let part = app
        .oneshot(get_with_cookie("/api/v1/admin/accounts/lice", &admin))
        .await
        .unwrap();
    assert_eq!(part.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_admin_can_ban_and_unban_a_game_account() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;

    let banned = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts/alice1/access-level",
            &admin,
            serde_json::json!({ "level": -100 }),
        ))
        .await
        .unwrap();
    assert_eq!(banned.status(), StatusCode::NO_CONTENT);

    let level: i32 = scalar("SELECT \"accessLevel\" FROM accounts WHERE login = 'alice1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        level, -100,
        "the login server refuses accessLevel < 0 — this is the game ban"
    );

    let unbanned = app
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts/alice1/access-level",
            &admin,
            serde_json::json!({ "level": 0 }),
        ))
        .await
        .unwrap();
    assert_eq!(unbanned.status(), StatusCode::NO_CONTENT);

    let level: i32 = scalar("SELECT \"accessLevel\" FROM accounts WHERE login = 'alice1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(level, 0);
}

/// The invariant the whole admin design leans on: no request, however formed,
/// may move an access level above 0. A compromised admin session must not be
/// able to mint a GM.
#[tokio::test]
async fn the_admin_api_never_raises_an_access_level() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;

    for path in [
        "/api/v1/admin/game-accounts/alice1/access-level",
        "/api/v1/admin/accounts/alice%40example.com/access-level",
    ] {
        let response = app
            .clone()
            .oneshot(post_with_cookie(
                path,
                &admin,
                serde_json::json!({ "level": 100 }),
            ))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "{path} must refuse level > 0"
        );
    }

    let levels: Vec<(i32,)> =
        q("SELECT \"accessLevel\" FROM accounts WHERE lower(email) = 'alice@example.com'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(
        levels.iter().all(|(l,)| *l == 0),
        "nothing may have been promoted: {levels:?}"
    );
}

/// Equal admins cannot ban each other, and an admin cannot ban themself —
/// which would otherwise be the quickest way to lock everyone out.
#[tokio::test]
async fn an_admin_cannot_touch_a_peer_or_themself() {
    let (app, pool) = test_app().await;
    let first = admin_master(&pool, &app, "first@example.com").await;
    admin_master(&pool, &app, "second@example.com").await;

    for target in ["second%40example.com", "first%40example.com"] {
        let response = app
            .clone()
            .oneshot(post_with_cookie(
                &format!("/api/v1/admin/accounts/{target}/access-level"),
                &first,
                serde_json::json!({ "level": -1 }),
            ))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "banning {target} must be refused"
        );
    }

    let levels: Vec<(i32,)> = q("SELECT \"accessLevel\" FROM accounts WHERE login IS NULL")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        levels.iter().all(|(l,)| *l == 100),
        "both admins must be untouched: {levels:?}"
    );
}

#[tokio::test]
async fn a_banned_master_cannot_log_in_and_its_open_sessions_die() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let alice = verified_master(&pool, &app, "alice@example.com").await;

    let banned = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/accounts/alice%40example.com/access-level",
            &admin,
            serde_json::json!({ "level": -1 }),
        ))
        .await
        .unwrap();
    assert_eq!(banned.status(), StatusCode::NO_CONTENT);

    // The session that was already open dies on its next request — the account
    // is re-read every time, which is what stands in for revocable sessions.
    let me = app
        .clone()
        .oneshot(get_with_cookie("/api/v1/auth/me", &alice))
        .await
        .unwrap();
    assert_eq!(me.status(), StatusCode::UNAUTHORIZED);

    // A fresh login with the *correct* password says "suspended" — after the
    // password check, so it is not an enumeration oracle.
    let login = app
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(login).await["error"]["code"], "account_banned");
}

#[tokio::test]
async fn an_admin_resets_a_game_account_password() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;

    let weak = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts/alice1/password",
            &admin,
            serde_json::json!({ "password": "short" }),
        ))
        .await
        .unwrap();
    assert_eq!(
        weak.status(),
        StatusCode::BAD_REQUEST,
        "the game's password rules still apply"
    );

    let reset = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts/alice1/password",
            &admin,
            serde_json::json!({ "password": "recovered-account" }),
        ))
        .await
        .unwrap();
    assert_eq!(reset.status(), StatusCode::NO_CONTENT);

    let hash: String = scalar("SELECT password FROM accounts WHERE login = 'alice1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        commons::crypt::verify_password("recovered-account", &hash),
        "must be the game's own hash or the client cannot use it"
    );

    // Masters have no admin password reset — recovery must prove inbox control.
    let master = app
        .oneshot(post_with_cookie(
            "/api/v1/admin/accounts/admin%40example.com/password",
            &admin,
            serde_json::json!({ "password": "does-not-matter" }),
        ))
        .await
        .unwrap();
    assert_eq!(
        master.status(),
        StatusCode::NOT_FOUND,
        "no such route may exist"
    );
}

#[tokio::test]
async fn an_admin_can_force_verify_a_master() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    // Registered but never clicked the link.
    app.clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();

    let verified = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/accounts/alice%40example.com/verify",
            &admin,
            serde_json::json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(verified.status(), StatusCode::NO_CONTENT);

    let is_verified: Option<i32> = scalar(
        "SELECT is_verified FROM accounts WHERE login IS NULL AND email = 'alice@example.com'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(is_verified, Some(1));
}

/// Rows the login server auto-created carry no master email, so the master
/// list can never reach them — the game-account search is their only way in.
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

    let found = app
        .oneshot(get_with_cookie(
            "/api/v1/admin/game-accounts?q=orph",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(found.status(), StatusCode::OK);
    let body = body_json(found).await;
    assert_eq!(body[0]["login"], "orphan1");
    assert_eq!(body[0]["email"], serde_json::Value::Null);
}

#[tokio::test]
async fn the_master_list_sorts_by_whitelisted_columns() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "zz-admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    verified_master(&pool, &app, "bob@example.com").await;

    // bob owns the only characters, so characters-desc puts him first.
    add_game_account(&pool, "bob@example.com", "bobgame").await;
    q(
        "INSERT INTO characters (account_name, \"charId\", char_name, level, \"lastAccess\") VALUES
         ('bobgame', 1, 'Kai', 30, 1), ('bobgame', 2, 'Rin', 12, 2)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let emails = |body: &serde_json::Value| -> Vec<String> {
        body["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["email"].as_str().unwrap().to_string())
            .collect()
    };

    let by_email = app
        .clone()
        .oneshot(get_with_cookie(
            "/api/v1/admin/accounts?sort=email&dir=asc",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(by_email.status(), StatusCode::OK);
    assert_eq!(
        emails(&body_json(by_email).await),
        [
            "alice@example.com",
            "bob@example.com",
            "zz-admin@example.com"
        ]
    );

    let by_chars = app
        .clone()
        .oneshot(get_with_cookie(
            "/api/v1/admin/accounts?sort=characters&dir=desc",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(emails(&body_json(by_chars).await)[0], "bob@example.com");

    // Anything outside the whitelist is a 400, not a silently different order.
    let bad = app
        .clone()
        .oneshot(get_with_cookie(
            "/api/v1/admin/accounts?sort=lastIP",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let bad_dir = app
        .oneshot(get_with_cookie(
            "/api/v1/admin/accounts?dir=sideways",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(bad_dir.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_admin_creates_a_gm_game_account_at_their_own_level() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let created = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts",
            &admin,
            serde_json::json!({ "login": "gmalt", "password": "supersecret1" }),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);

    // The new row copies the actor's accessLevel — that is the whole point —
    // and lands under the actor's own master address.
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

    // And the password hash is the game's own scheme, usable in the client.
    let hash: String = scalar("SELECT password FROM accounts WHERE login = 'gmalt'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(commons::crypt::verify_password("supersecret1", &hash));

    // A taken login conflicts instead of clobbering the existing row.
    let taken = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts",
            &admin,
            serde_json::json!({ "login": "gmalt", "password": "supersecret1" }),
        ))
        .await
        .unwrap();
    assert_eq!(taken.status(), StatusCode::CONFLICT);
    assert_eq!(body_json(taken).await["error"]["code"], "login_taken");

    // Non-admins get a 403 before any validation runs.
    let player = verified_master(&pool, &app, "player@example.com").await;
    let refused = app
        .oneshot(post_with_cookie(
            "/api/v1/admin/game-accounts",
            &player,
            serde_json::json!({ "login": "sneaky", "password": "supersecret1" }),
        ))
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

// ---------------------------------------------------------------------------
// Turnstile captcha
// ---------------------------------------------------------------------------

/// Stand-in for Cloudflare's siteverify: answers every request with JSON
/// chosen by the token in the form body — `good-token` verifies, anything else
/// is rejected. Returns the URL to point `TurnstileVerifier::for_tests` at.
async fn fake_siteverify() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/siteverify", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 1024];
                // Read until the headers and the whole declared body arrived.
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

/// `test_app`, but with the captcha verifier enabled and pointed at a fake
/// siteverify. The default `test_config` leaves the secret empty, so every
/// other test runs captcha-free.
async fn test_app_with_turnstile() -> (axum::Router, TestPool) {
    let url = fake_siteverify().await;
    let pool = TestPool::migrated().await;
    let db: DatabaseConnection = pool.db.clone();
    let mut state = App::new(db, test_config());
    state.turnstile = dashboard_api::turnstile::TurnstileVerifier::for_tests("secret", &url);
    (dashboard_api::app(Arc::new(state)), pool)
}

/// `post`, with the client identity Cloudflare's tunnel would attach.
fn post_as_ip(path: &str, ip: &str, body: serde_json::Value) -> Request<Body> {
    with_peer(
        Request::builder()
            .method("POST")
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .header("CF-Connecting-IP", ip)
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
}

#[tokio::test]
async fn register_demands_a_captcha_when_the_verifier_is_enabled() {
    let (app, _pool) = test_app_with_turnstile().await;

    // No token at all: the SPA is told to render the widget.
    let missing = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        body_json(missing).await["error"]["code"],
        "captcha_required"
    );

    // A token siteverify rejects.
    let bad = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({
                "email": "alice@example.com",
                "password": "correct-horse",
                "captchaToken": "stale-token",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(bad).await["error"]["code"], "captcha_failed");

    // A token siteverify accepts.
    let good = app
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({
                "email": "alice@example.com",
                "password": "correct-horse",
                "captchaToken": "good-token",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(good.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn forgot_password_works_without_a_captcha_when_disabled() {
    // The plain 202 contract, captcha unconfigured — the default deployment
    // shape for local dev, and a guard that the gate really is a no-op.
    let (app, pool) = test_app().await;
    verified_master(&pool, &app, "alice@example.com").await;

    let response = app
        .oneshot(post(
            "/api/v1/auth/forgot-password",
            serde_json::json!({ "email": "alice@example.com" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn forgot_password_requires_a_captcha_and_is_rate_limited() {
    let (app, _pool) = test_app_with_turnstile().await;

    let missing = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/forgot-password",
            serde_json::json!({ "email": "alice@example.com" }),
        ))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        body_json(missing).await["error"]["code"],
        "captcha_required"
    );

    // With a valid token the answer is 202 whether or not the account exists —
    // the captcha must not become an enumeration oracle.
    for _ in 0..5 {
        let accepted = app
            .clone()
            .oneshot(post(
                "/api/v1/auth/forgot-password",
                serde_json::json!({ "email": "ghost@example.com", "captchaToken": "good-token" }),
            ))
            .await
            .unwrap();
        assert_eq!(accepted.status(), StatusCode::ACCEPTED);
    }

    // The 6th request from the same IP trips the mail budget even with a
    // perfectly good captcha: solving challenges must not buy unlimited mail.
    let throttled = app
        .oneshot(post(
            "/api/v1/auth/forgot-password",
            serde_json::json!({ "email": "ghost@example.com", "captchaToken": "good-token" }),
        ))
        .await
        .unwrap();
    assert_eq!(throttled.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body_json(throttled).await["error"]["code"], "rate_limited");
}

/// `/auth/resend-verification` for the session, as the caller behind `ip`.
async fn resend_as(app: &axum::Router, ip: &str, cookie: &str) -> StatusCode {
    let mut request = post_as_ip(
        "/api/v1/auth/resend-verification",
        ip,
        serde_json::json!({}),
    );
    request
        .headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    app.clone().oneshot(request).await.unwrap().status()
}

/// Registers `email` from an address of its own and returns its session cookie.
async fn register_from(app: &axum::Router, ip: &str, email: &str) -> String {
    let registered = app
        .clone()
        .oneshot(post_as_ip(
            "/api/v1/auth/register",
            ip,
            serde_json::json!({ "email": email, "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(registered.status(), StatusCode::CREATED);
    session_cookie(&registered)
}

#[tokio::test]
async fn an_account_can_ask_for_three_verification_mails_an_hour() {
    let (app, _pool) = test_app().await;
    let alice = register_from(&app, "198.51.100.1", "alice@example.com").await;
    let bob = register_from(&app, "198.51.100.2", "bob@example.com").await;

    // A new address each time: the account's own budget is what runs out.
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

    // Three accounts with three mails each, and one more: no account is over
    // its own budget, the address has spent its ten.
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
    let registered = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/register",
            serde_json::json!({
                "email": "alice@example.com",
                "password": "correct-horse",
                "captchaToken": "good-token",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(registered.status(), StatusCode::CREATED);

    // Burn the login budget (5 in test_config) with wrong passwords.
    for _ in 0..5 {
        let attempt = app
            .clone()
            .oneshot(post(
                "/api/v1/auth/login",
                serde_json::json!({ "email": "alice@example.com", "password": "wrong-horse" }),
            ))
            .await
            .unwrap();
        assert_eq!(attempt.status(), StatusCode::UNAUTHORIZED);
    }

    // Throttled and tokenless: the SPA's cue to render the widget.
    let challenged = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(challenged.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        body_json(challenged).await["error"]["code"],
        "captcha_required"
    );

    // A rejected token does not get past the limiter.
    let bad = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({
                "email": "alice@example.com",
                "password": "correct-horse",
                "captchaToken": "stale-token",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(bad).await["error"]["code"], "captcha_failed");

    // A good token buys the attempt; the right password then logs in and
    // resets the budget.
    let assisted = app
        .clone()
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({
                "email": "alice@example.com",
                "password": "correct-horse",
                "captchaToken": "good-token",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(assisted.status(), StatusCode::OK);

    // The reset is observable: the next plain login needs no captcha.
    let plain = app
        .oneshot(post(
            "/api/v1/auth/login",
            serde_json::json!({ "email": "alice@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(plain.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_cf_header_separates_rate_limit_buckets() {
    // Captcha disabled — this exercises the client-ip fix on its own. The
    // register budget is 5/hour per IP; behind the tunnel every request used
    // to look like 127.0.0.1 and share one bucket.
    let (app, _pool) = test_app().await;

    for i in 0..5 {
        let response = app
            .clone()
            .oneshot(post_as_ip(
                "/api/v1/auth/register",
                "203.0.113.7",
                serde_json::json!({
                    "email": format!("user{i}@example.com"),
                    "password": "correct-horse",
                }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    // Same forwarded IP: budget spent.
    let throttled = app
        .clone()
        .oneshot(post_as_ip(
            "/api/v1/auth/register",
            "203.0.113.7",
            serde_json::json!({ "email": "user5@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(throttled.status(), StatusCode::TOO_MANY_REQUESTS);

    // A different visitor behind the same tunnel: its own budget.
    let other = app
        .oneshot(post_as_ip(
            "/api/v1/auth/register",
            "198.51.100.2",
            serde_json::json!({ "email": "bob@example.com", "password": "correct-horse" }),
        ))
        .await
        .unwrap();
    assert_eq!(other.status(), StatusCode::CREATED);
}

// ---------------------------------------------------------------------------
// Server monitoring (docs/MONITORING.md §5)
// ---------------------------------------------------------------------------

/// `test_app` with a monitor attached: an in-memory `metrics.db` and the
/// given targets. Nothing polls on its own; tests call `Monitor::poll`.
async fn test_app_with_monitor(
    targets: &str,
) -> (axum::Router, TestPool, Arc<dashboard_api::monitor::Monitor>) {
    let pool = TestPool::migrated().await;
    let db: DatabaseConnection = pool.db.clone();
    let monitor = Arc::new(dashboard_api::monitor::Monitor::new(
        dashboard_api::monitor::store::MetricsDb::in_memory()
            .await
            .unwrap(),
        dashboard_api::monitor::parse_targets(targets).unwrap(),
        5,
        7,
    ));
    let state = Arc::new(App::new(db, test_config()).with_monitor(Some(monitor.clone())));
    (dashboard_api::app(state), pool, monitor)
}

/// Stand in for a server's monitor channel: record each request line, answer
/// with `body`. Returns the address and the recorded requests.
async fn fake_monitor_channel(body: String) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = requests.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (read, mut write) = stream.into_split();
            let mut line = String::new();
            BufReader::new(read).read_line(&mut line).await.unwrap();
            seen.lock().unwrap().push(line);
            let _ = write.write_all(body.as_bytes()).await;
            let _ = write.shutdown().await;
        }
    });
    (addr, requests)
}

/// A sample line exactly as `commons::monitor` writes it.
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

const MONITOR_ROUTES: [&str; 3] = [
    "/api/v1/admin/monitor/services",
    "/api/v1/admin/monitor/series?service=game_server",
    "/api/v1/admin/monitor/clients",
];

#[tokio::test]
async fn monitor_routes_are_admin_only() {
    let (app, pool, _monitor) = test_app_with_monitor("game_server=127.0.0.1:1").await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    for route in MONITOR_ROUTES {
        let anonymous = app
            .clone()
            .oneshot(with_peer(
                Request::builder().uri(route).body(Body::empty()).unwrap(),
            ))
            .await
            .unwrap();
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED, "{route}");
        let ordinary = app
            .clone()
            .oneshot(get_with_cookie(route, &player))
            .await
            .unwrap();
        assert_eq!(ordinary.status(), StatusCode::FORBIDDEN, "{route}");
    }
}

#[tokio::test]
async fn monitor_routes_say_disabled_rather_than_not_found() {
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    for route in MONITOR_ROUTES {
        let response = app
            .clone()
            .oneshot(get_with_cookie(route, &admin))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "{route}"
        );
        assert_eq!(body_json(response).await["error"]["code"], "unavailable");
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
    // Second poll resumes from the newest stored sample.
    monitor.poll(&targets[0]).await;
    assert_eq!(
        *requests.lock().unwrap(),
        vec!["since 0\n".to_string(), "since 1759000010000\n".to_string()]
    );

    let services = body_json(
        app.clone()
            .oneshot(get_with_cookie("/api/v1/admin/monitor/services", &admin))
            .await
            .unwrap(),
    )
    .await;
    let game = &services["services"][0];
    assert_eq!(game["service"], "game_server");
    assert_eq!(game["up"], true);
    assert_eq!(game["lastSampleTs"], 1_759_000_010_000i64);
    assert!(game["uptimeSeconds"].as_i64().unwrap() > 0);
    let login = &services["services"][1];
    assert_eq!(login["up"], false, "nothing listens on port 1");
    assert!(login["lastError"].is_string());
    assert!(login["uptimeSeconds"].is_null());

    let series = body_json(
        app.clone()
            .oneshot(get_with_cookie(
                "/api/v1/admin/monitor/series?service=game_server\
                 &from=1759000000000&to=1759000015000&maxPoints=2\
                 &metrics=packets_in,connections_open",
                &admin,
            ))
            .await
            .unwrap(),
    )
    .await;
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

/// A `clients` line as a server's monitor channel writes it.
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
    // Ports swapped in MonitorTargets: the "login" port answers as the game.
    let (swapped, _) = fake_monitor_channel(client_line("game_server", 9, "lobby", None)).await;
    let (app, pool, _monitor) = test_app_with_monitor(&format!(
        "game_server={game},login_server={swapped},other=127.0.0.1:1"
    ))
    .await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let response = body_json(
        app.clone()
            .oneshot(get_with_cookie("/api/v1/admin/monitor/clients", &admin))
            .await
            .unwrap(),
    )
    .await;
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

/// A server's monitor channel that lists `clients` and kicks whatever it is
/// asked to whose id is in `kickable`. Returns its address and the request
/// lines it saw.
async fn fake_kicking_channel(
    clients: String,
    kickable: Vec<u64>,
) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = requests.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (read, mut write) = stream.into_split();
            let mut line = String::new();
            BufReader::new(read).read_line(&mut line).await.unwrap();
            seen.lock().unwrap().push(line.clone());
            let answer = match line.trim().strip_prefix("kick ") {
                Some(rest) => {
                    let id: u64 = rest.split_whitespace().next().unwrap().parse().unwrap();
                    format!("{{\"kicked\":{}}}\n", kickable.contains(&id))
                }
                None => clients.clone(),
            };
            let _ = write.write_all(answer.as_bytes()).await;
            let _ = write.shutdown().await;
        }
    });
    (addr, requests)
}

fn request_with_cookie(
    method: &str,
    path: &str,
    cookie: &str,
    body: Option<serde_json::Value>,
) -> Request<Body> {
    with_peer(
        Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .header(header::COOKIE, cookie)
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap(),
    )
}

#[tokio::test]
async fn an_admin_disconnects_one_client_by_id_and_start() {
    let (game, requests) = fake_kicking_channel(String::new(), vec![2]).await;
    let (app, pool, _monitor) = test_app_with_monitor(&format!("game_server={game}")).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    let disconnect = |cookie: &str, service: &str, id: u64| {
        post_with_cookie(
            "/api/v1/admin/monitor/clients/disconnect",
            cookie,
            serde_json::json!({ "service": service, "id": id, "connectedMs": 1_759_000_000_000i64 }),
        )
    };

    let refused = app
        .clone()
        .oneshot(disconnect(&player, "game_server", 2))
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);

    let ok = app
        .clone()
        .oneshot(disconnect(&admin, "game_server", 2))
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        *requests.lock().unwrap(),
        vec!["kick 2 1759000000000\n".to_string()]
    );

    let gone = app
        .clone()
        .oneshot(disconnect(&admin, "game_server", 3))
        .await
        .unwrap();
    assert_eq!(gone.status(), StatusCode::NOT_FOUND, "already disconnected");
    let unknown = app
        .clone()
        .oneshot(disconnect(&admin, "nope", 2))
        .await
        .unwrap();
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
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

    // `10.1.2.0` is the 10.1.2.* subnet: ids 1 and 5, not 2.
    let response = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/ip-bans",
            &admin,
            serde_json::json!({ "ip": "10.1.2.0", "reason": "bots", "disconnect": true }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = body_json(response).await;
    assert_eq!(body["disconnected"], 2, "{body}");
    assert_eq!(body["disconnectErrors"], serde_json::json!([]));
    assert_eq!(body["ban"]["ip"], "10.1.2.0");
    assert_eq!(body["ban"]["expiresAt"], serde_json::Value::Null);
    assert_eq!(body["ban"]["bannedBy"], "admin@example.com");

    let kicks = |r: &Arc<std::sync::Mutex<Vec<String>>>| -> Vec<String> {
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
        .as_millis() as i64
        + 3_600_000;

    let list = app
        .clone()
        .oneshot(get_with_cookie("/api/v1/admin/ip-bans", &player))
        .await
        .unwrap();
    assert_eq!(list.status(), StatusCode::FORBIDDEN);

    // No monitor: the ban still lands, and says nobody could be disconnected.
    let created = body_json(
        app.clone()
            .oneshot(post_with_cookie(
                "/api/v1/admin/ip-bans",
                &admin,
                serde_json::json!({ "ip": " 1.2.3.4 ", "expiresAt": in_an_hour, "disconnect": true }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(created["ban"]["ip"], "1.2.3.4");
    assert_eq!(created["ban"]["expiresAt"], in_an_hour);
    assert_eq!(created["disconnected"], 0);
    assert_eq!(created["disconnectErrors"].as_array().unwrap().len(), 1);

    let bad = app
        .clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/ip-bans",
            &admin,
            serde_json::json!({ "ip": "1.2.3.*" }),
        ))
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    app.clone()
        .oneshot(post_with_cookie(
            "/api/v1/admin/ip-bans",
            &admin,
            serde_json::json!({ "ip": "5.6.7.8" }),
        ))
        .await
        .unwrap();

    // Edit: new address, made permanent, new reason.
    let edited = app
        .clone()
        .oneshot(request_with_cookie(
            "PUT",
            "/api/v1/admin/ip-bans/1.2.3.4",
            &admin,
            Some(serde_json::json!({ "ip": "1.2.3.0", "expiresAt": null, "reason": "subnet" })),
        ))
        .await
        .unwrap();
    assert_eq!(edited.status(), StatusCode::OK);
    let edited = body_json(edited).await;
    assert_eq!(edited["ip"], "1.2.3.0");
    assert_eq!(edited["expiresAt"], serde_json::Value::Null);

    // Renaming onto another ban is refused rather than merging the two.
    let clash = app
        .clone()
        .oneshot(request_with_cookie(
            "PUT",
            "/api/v1/admin/ip-bans/1.2.3.0",
            &admin,
            Some(serde_json::json!({ "ip": "5.6.7.8" })),
        ))
        .await
        .unwrap();
    assert_eq!(clash.status(), StatusCode::BAD_REQUEST);
    let missing = app
        .clone()
        .oneshot(request_with_cookie(
            "PUT",
            "/api/v1/admin/ip-bans/9.9.9.9",
            &admin,
            Some(serde_json::json!({ "ip": "9.9.9.9" })),
        ))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let list = body_json(
        app.clone()
            .oneshot(get_with_cookie("/api/v1/admin/ip-bans", &admin))
            .await
            .unwrap(),
    )
    .await;
    let ips: Vec<&str> = list["bans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["ip"].as_str().unwrap())
        .collect();
    assert_eq!(ips.len(), 2);
    assert!(ips.contains(&"1.2.3.0") && ips.contains(&"5.6.7.8"));
    assert!(list["nowMs"].as_i64().unwrap() > 0);

    let lifted = app
        .clone()
        .oneshot(request_with_cookie(
            "DELETE",
            "/api/v1/admin/ip-bans/1.2.3.0",
            &admin,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(lifted.status(), StatusCode::NO_CONTENT);
    let again = app
        .clone()
        .oneshot(request_with_cookie(
            "DELETE",
            "/api/v1/admin/ip-bans/1.2.3.0",
            &admin,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(again.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn series_rejects_unknown_services_and_metrics() {
    let (app, pool, _monitor) = test_app_with_monitor("game_server=127.0.0.1:1").await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let unknown_service = app
        .clone()
        .oneshot(get_with_cookie(
            "/api/v1/admin/monitor/series?service=dashboard_api",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(unknown_service.status(), StatusCode::NOT_FOUND);
    let unknown_metric = app
        .clone()
        .oneshot(get_with_cookie(
            "/api/v1/admin/monitor/series?service=game_server&metrics=password",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(unknown_metric.status(), StatusCode::BAD_REQUEST);
    let missing = app
        .oneshot(get_with_cookie("/api/v1/admin/monitor/series", &admin))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_target_answering_as_another_service_is_refused_not_stored() {
    // Ports swapped in MonitorTargets: the "login" port is the game server.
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

// ---------------------------------------------------------------------------
// Log search (docs/MONITORING.md §6)
// ---------------------------------------------------------------------------

/// A scratch datapack root, removed on drop.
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

/// `test_app` with log search: `root`'s files are the game server's,
/// searched by a real monitor channel the dashboard reaches over TCP, and
/// `root`'s `dashboard_api` files are the dashboard's own, searched in-process.
async fn test_app_with_logs(
    root: &ScratchRoot,
    concurrency: usize,
) -> (
    axum::Router,
    TestPool,
    Arc<dashboard_api::logsearch::LogSearch>,
) {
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
    test_app_with_logs_at(root, concurrency, &format!("game_server={addr}")).await
}

/// [`test_app_with_logs`] with `targets` as `MonitorTargets`, for targets
/// that are down or misbehave.
async fn test_app_with_logs_at(
    root: &ScratchRoot,
    concurrency: usize,
    targets: &str,
) -> (
    axum::Router,
    TestPool,
    Arc<dashboard_api::logsearch::LogSearch>,
) {
    let pool = TestPool::migrated().await;
    let db: DatabaseConnection = pool.db.clone();
    let monitor = Arc::new(dashboard_api::monitor::Monitor::new(
        dashboard_api::monitor::store::MetricsDb::in_memory()
            .await
            .unwrap(),
        dashboard_api::monitor::parse_targets(targets).unwrap(),
        5,
        7,
    ));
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
    let state = Arc::new(
        App::new(db, test_config())
            .with_log_search(Some(ls.clone()))
            .with_monitor(Some(monitor)),
    );
    (dashboard_api::app(state), pool, ls)
}

fn write_game_log(root: &ScratchRoot) {
    let lines: String = (0..5)
        .map(|i| {
            format!(
                "{{\"timestamp\":\"2026-08-14T0{i}:00:00Z\",\"level\":\"{}\",\"message\":\"event {i}\",\"target\":\"gameserver\"}}\n",
                if i == 3 { "ERROR" } else { "INFO" }
            )
        })
        .collect();
    std::fs::write(root.0.join("log/game_server.2026-08-14.json"), lines).unwrap();
    std::fs::write(
        root.0.join("log/audit/chat.2026-08-14.ndjson"),
        "{\"event\":\"say\",\"text\":\"hello from bob\",\"ip\":\"203.0.113.9\",\"ts\":\"2026-08-14T01:30:00Z\"}\n",
    )
    .unwrap();
    // The dashboard writes beside the game server, under its own prefix.
    std::fs::write(
        root.0.join("log/dashboard_api.2026-08-14.json"),
        "{\"timestamp\":\"2026-08-14T06:00:00Z\",\"level\":\"INFO\",\"message\":\"dashboard up\"}\n",
    )
    .unwrap();
}

const DAY: &str = "from=1786665600000&to=1786752000000"; // 2026-08-14, UTC

#[tokio::test]
async fn log_routes_are_admin_only_and_say_when_disabled() {
    let root = ScratchRoot::new("logs-auth");
    let (app, pool, _) = test_app_with_logs(&root, 2).await;
    let player = verified_master(&pool, &app, "player@example.com").await;
    for route in [
        "/api/v1/admin/logs/streams".to_string(),
        format!("/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}"),
    ] {
        let anonymous = app
            .clone()
            .oneshot(with_peer(
                Request::builder().uri(&route).body(Body::empty()).unwrap(),
            ))
            .await
            .unwrap();
        assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED, "{route}");
        let ordinary = app
            .clone()
            .oneshot(get_with_cookie(&route, &player))
            .await
            .unwrap();
        assert_eq!(ordinary.status(), StatusCode::FORBIDDEN, "{route}");
    }

    let (plain, pool) = test_app().await;
    let admin = admin_master(&pool, &plain, "admin@example.com").await;
    let disabled = plain
        .oneshot(get_with_cookie("/api/v1/admin/logs/streams", &admin))
        .await
        .unwrap();
    assert_eq!(disabled.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn admins_list_streams_and_page_through_a_search() {
    let root = ScratchRoot::new("logs-search");
    write_game_log(&root);
    let (app, pool, _) = test_app_with_logs(&root, 2).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let streams = body_json(
        app.clone()
            .oneshot(get_with_cookie("/api/v1/admin/logs/streams", &admin))
            .await
            .unwrap(),
    )
    .await;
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

    let first = body_json(
        app.clone()
            .oneshot(get_with_cookie(
                &format!(
                    "/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}&limit=2"
                ),
                &admin,
            ))
            .await
            .unwrap(),
    )
    .await;
    let msgs = |v: &serde_json::Value| -> Vec<String> {
        v["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["line"]["message"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(msgs(&first), vec!["event 4", "event 3"]);
    assert_eq!(first["stopped"], "limit");
    assert_eq!(first["truncated"], false);
    let cursor = first["cursor"].as_str().unwrap();

    let rest = body_json(
        app.clone()
            .oneshot(get_with_cookie(
                &format!(
                    "/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}&cursor={cursor}"
                ),
                &admin,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(msgs(&rest), vec!["event 2", "event 1", "event 0"]);
    assert!(rest["cursor"].is_null());

    let errors = body_json(
        app.clone()
            .oneshot(get_with_cookie(
                &format!(
                    "/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}&level=warn"
                ),
                &admin,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(msgs(&errors), vec!["event 3"]);

    let chat = body_json(
        app.clone()
            .oneshot(get_with_cookie(
                &format!(
                    "/api/v1/admin/logs/search?service=game_server&stream=audit:chat&{DAY}&q=BOB"
                ),
                &admin,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(chat["hits"][0]["line"]["text"], "hello from bob");
    assert_eq!(chat["service"], "game_server");
    assert_eq!(chat["stream"], "audit:chat");

    // The dashboard's own log, searched here rather than over a channel.
    let own = body_json(
        app.oneshot(get_with_cookie(
            &format!("/api/v1/admin/logs/search?service=dashboard_api&stream=diagnostic&{DAY}"),
            &admin,
        ))
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(msgs(&own), vec!["dashboard up"]);
}

#[tokio::test]
async fn a_server_that_is_down_is_named_not_mistaken_for_one_without_logs() {
    let root = ScratchRoot::new("logs-down");
    write_game_log(&root);
    // Nothing listens on port 1.
    let (app, pool, _) = test_app_with_logs_at(&root, 2, "game_server=127.0.0.1:1").await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let streams = body_json(
        app.clone()
            .oneshot(get_with_cookie("/api/v1/admin/logs/streams", &admin))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(streams["sources"][0]["service"], "game_server");
    assert_eq!(streams["sources"][0]["up"], false);
    assert!(streams["sources"][0]["error"].is_string());
    // The dashboard's own logs are still listed.
    assert_eq!(streams["streams"][0]["service"], "dashboard_api");

    let search = app
        .oneshot(get_with_cookie(
            &format!("/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}"),
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(search.status(), StatusCode::BAD_GATEWAY);
}

/// The GM audit log under `root`, oldest record first. Drop the guard of
/// `audit::init` before, so that everything is written.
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
    let audit_root = ScratchRoot::new("bans-gmaudit");
    let guard = commons::audit::init(
        &audit_root.slash(),
        &commons::audit::AuditConfig::load(&audit_root.slash()),
    );
    let (app, pool) = test_app().await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    verified_master(&pool, &app, "alice@example.com").await;
    add_game_account(&pool, "alice@example.com", "alice1").await;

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
        let response = app
            .clone()
            .oneshot(request_with_cookie(
                method,
                &format!("/api/v1/admin/{path}"),
                &admin,
                body,
            ))
            .await
            .unwrap();
        assert!(response.status().is_success(), "{method} {path}");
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
    let audit_root = ScratchRoot::new("logs-gmaudit");
    let guard = commons::audit::init(
        &audit_root.slash(),
        &commons::audit::AuditConfig::load(&audit_root.slash()),
    );
    let root = ScratchRoot::new("logs-gmaudit-data");
    write_game_log(&root);
    let (app, pool, _) = test_app_with_logs(&root, 2).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;
    let response = app
        .oneshot(get_with_cookie(
            &format!("/api/v1/admin/logs/search?service=game_server&stream=audit:chat&{DAY}&q=bob"),
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    drop(guard); // flushes and joins the writer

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
    let response = app
        .oneshot(get_with_cookie(
            &format!("/api/v1/admin/logs/search?service=game_server&stream=diagnostic&{DAY}"),
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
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
        let response = app
            .clone()
            .oneshot(get_with_cookie(
                &format!("/api/v1/admin/logs/search?{query}"),
                &admin,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), status, "{query}");
    }
}

#[tokio::test]
async fn logs_from_a_target_answering_as_another_service_are_refused() {
    let root = ScratchRoot::new("logs-swapped");
    write_game_log(&root);
    // Ports swapped in MonitorTargets: the "login" port is the game server.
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
    let (app, pool, _) = test_app_with_logs_at(&root, 2, &format!("login_server={addr}")).await;
    let admin = admin_master(&pool, &app, "admin@example.com").await;

    let streams = body_json(
        app.clone()
            .oneshot(get_with_cookie("/api/v1/admin/logs/streams", &admin))
            .await
            .unwrap(),
    )
    .await;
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

    let search = app
        .oneshot(get_with_cookie(
            &format!("/api/v1/admin/logs/search?service=login_server&stream=diagnostic&{DAY}"),
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(search.status(), StatusCode::BAD_GATEWAY);
    let body = body_json(search).await;
    assert!(
        body.to_string().contains("check MonitorTargets"),
        "got {body}"
    );
}
