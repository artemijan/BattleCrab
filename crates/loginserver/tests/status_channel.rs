mod common;

use std::sync::Arc;

use loginserver::context::LoginContext;
use loginserver::controller::{ControllerSettings, spawn};
use tokio::io::AsyncReadExt;

async fn ctx_with_no_game_server() -> Arc<LoginContext> {
    let db = migration::testing::migrated_in_memory().await;
    let gs_table = common::stock_gs_table(&db).await;
    let controller = spawn(
        ControllerSettings {
            auto_create_accounts: true,
            login_try_before_ban: 5,
            login_block_after_ban_ms: 900_000,
            show_licence: true,
            accept_new_gameserver: true,
        },
        db.clone(),
        gs_table,
    );
    Arc::new(LoginContext::new(
        common::test_config(),
        db,
        controller,
        commons::tls::ServerKey::generate().acceptor(),
    ))
}

async fn read_channel(ctx: Arc<LoginContext>) -> serde_json::Value {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(loginserver::status_channel::accept_loop(listener, ctx));

    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    serde_json::from_slice(&buf).expect("one line of JSON")
}

#[tokio::test]
async fn a_registered_game_server_with_no_link_is_down() {
    let mut body = read_channel(ctx_with_no_game_server().await).await;
    let max_players = body["servers"][0]["maxPlayers"].take();
    assert!(max_players.is_i64(), "maxPlayers: {max_players}");
    assert_eq!(
        body,
        serde_json::json!({
            "login": "up",
            "servers": [
                { "id": 1, "name": "Bartz", "up": false, "players": 0, "maxPlayers": null },
            ],
        })
    );
}
