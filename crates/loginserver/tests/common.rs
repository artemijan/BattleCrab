//! What the login server's tests share: the server itself, its database, a
//! client and a game server that talk to it.

// Each test binary compiles this module separately and uses a different
// subset of it, so per-binary dead_code warnings are false positives.
#![allow(dead_code)]

use std::sync::{Arc, OnceLock};

use commons::crypt::NewCrypt;
use commons::network::{PacketReader, PacketWriter, read_frame, write_frame};
use commons::tls::ServerKey;
use entities::entity::{account_data, accounts, ip_bans};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::sea_query::Expr;
use entities::sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use fake_client::{login_cipher, tls};
use loginserver::config::LoginConfig;
use loginserver::context::{LoginContext, Timeouts};
use loginserver::controller::{ControllerHandle, ControllerSettings, spawn};
use loginserver::gs_link::packets::{GS_STATIC_BLOWFISH_KEY, gs_decrypt, gs_encrypt};
use loginserver::network::client_connection;
use num_bigint_dig::BigUint;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

/// The key of every login server in a test.
pub fn tls_key() -> &'static ServerKey {
    static KEY: OnceLock<ServerKey> = OnceLock::new();
    KEY.get_or_init(ServerKey::generate)
}

/// A client's connection to the login server.
pub async fn connect(addr: std::net::SocketAddr) -> tls::Stream {
    let connected = tls::connect(addr, &tls_key().fingerprint()).await;
    connected.expect("the handshake succeeds")
}

pub fn test_config() -> LoginConfig {
    LoginConfig {
        // Status channel off in tests: nothing binds a monitoring port.
        internal_status_bind_address: "127.0.0.1".into(),
        internal_status_port: 0,
        login_bind_address: "127.0.0.1".into(),
        port_login: 0,
        tls_key_file: Default::default(),
        game_server_login_host: "127.0.0.1".into(),
        game_server_login_port: 0,
        database_url: "sqlite::memory:".into(),
        database_max_connections: 1,
        login_try_before_ban: 5,
        login_block_after_ban: 900,
        accept_new_gameserver: true,
        enable_flood_protection: false,
        fast_connection_limit: 15,
        normal_connection_time: 700,
        fast_connection_time: 350,
        max_connection_per_ip: 50,
        enable_cmd_line_login: false,
        only_cmd_line_login: false,
        show_licence: true,
        show_pi_agreement: false,
        auto_create_accounts: true,
        datapack_root: ".".into(),
        login_server_schedule_restart: false,
        login_server_schedule_restart_time: 24,
        backup_database: false,
        backup_path: "../backup/".into(),
        backup_days: 30,
        backup_interval_hours: 24,
    }
}

pub struct TestServer {
    pub addr: std::net::SocketAddr,
    pub gs_addr: std::net::SocketAddr,
    /// The server's database, for tests that set up fixtures or assert on rows.
    pub db: DatabaseConnection,
    pub controller: ControllerHandle,
    /// SQLite, or PostgreSQL under `L2R_TEST_DATABASE_URL`; removed on drop.
    _test_db: commons::db::testing::TestDb,
}

pub async fn start_server(config: LoginConfig) -> TestServer {
    start_server_with(config, Timeouts::default()).await
}

pub async fn start_server_with(config: LoginConfig, timeouts: Timeouts) -> TestServer {
    let test_db = migration::testing::migrated_db("login").await;
    let db = commons::db::connect(&test_db.url, 2).await.unwrap();
    // Seed the stock gameservers row + server names like dist data.
    entities::repo::gameservers::register(&db, 1, "-2ad66b3f483c22be097019f55c8abdf0", "")
        .await
        .unwrap();
    let mut gs_table = loginserver::gs_table::GameServerTable::load(&db).await;
    gs_table.server_names.insert(1, "Bartz".to_string());
    gs_table.server_names.insert(2, "Sieghardt".to_string());

    let controller = spawn(
        ControllerSettings {
            auto_create_accounts: config.auto_create_accounts,
            login_try_before_ban: config.login_try_before_ban,
            login_block_after_ban_ms: config.login_block_after_ban as i64 * 1000,
            show_licence: config.show_licence,
            accept_new_gameserver: config.accept_new_gameserver,
        },
        db.clone(),
        gs_table,
    );
    let mut ctx = LoginContext::new(config, db.clone(), controller.clone(), tls_key().acceptor());
    ctx.timeouts = timeouts;
    let ctx = Arc::new(ctx);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(client_connection::accept_loop(ctx.clone(), listener));

    let gs_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gs_addr = gs_listener.local_addr().unwrap();
    tokio::spawn(loginserver::gs_link::listener::accept_loop(
        ctx,
        gs_listener,
    ));

    TestServer {
        addr,
        gs_addr,
        db,
        controller,
        _test_db: test_db,
    }
}

/// Waits for `done`, for work that another task does after a packet. Fails when
/// it has not happened after five seconds.
pub async fn wait_until(what: &str, done: impl AsyncFn() -> bool) {
    for _ in 0..200 {
        if done().await {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("never happened: {what}");
}

/// Waits until game server 1 has reported one player in game.
pub async fn wait_for_player_in_game(server: &TestServer) {
    wait_until("a player in game", async || {
        server.controller.status_snapshot().await[0].players == 1
    })
    .await;
}

/// The game account `login`.
pub async fn account(db: &DatabaseConnection, login: &str) -> accounts::Model {
    accounts::Entity::find()
        .filter(accounts::Column::Login.eq(login))
        .one(db)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("no account {login}"))
}

/// A game account with `password_hash` at `access_level`; every other column
/// takes its schema default, as an auto-created one does.
pub async fn insert_account(
    db: &DatabaseConnection,
    login: &str,
    password_hash: &str,
    access_level: i32,
) {
    accounts::Entity::insert(accounts::ActiveModel {
        login: Set(Some(login.to_string())),
        password: Set(Some(password_hash.to_string())),
        access_level: Set(access_level),
        ..Default::default()
    })
    .exec_without_returning(db)
    .await
    .unwrap();
}

pub async fn insert_account_data(db: &DatabaseConnection, account: &str, var: &str, value: &str) {
    account_data::Entity::insert(account_data::ActiveModel {
        account_name: Set(account.to_string()),
        var: Set(var.to_string()),
        value: Set(Some(value.to_string())),
    })
    .exec_without_returning(db)
    .await
    .unwrap();
}

pub async fn account_data_value(
    db: &DatabaseConnection,
    account: &str,
    var: &str,
) -> Option<String> {
    account_data::Entity::find_by_id((account.to_string(), var.to_string()))
        .one(db)
        .await
        .unwrap()
        .and_then(|row| row.value)
}

/// The one row on the ban list.
pub async fn only_ip_ban(db: &DatabaseConnection) -> ip_bans::Model {
    ip_bans::Entity::find()
        .one(db)
        .await
        .unwrap()
        .expect("an IP ban is stored")
}

pub async fn insert_ip_ban(db: &DatabaseConnection, ip: &str, expires_at: i64) {
    ip_bans::Entity::insert(ip_bans::ActiveModel {
        ip: Set(ip.to_string()),
        expires_at: Set(expires_at),
        ..Default::default()
    })
    .exec_without_returning(db)
    .await
    .unwrap();
}

/// Moves every ban's expiry to `expires_at` (`0` = permanent).
pub async fn set_ip_ban_expiry(db: &DatabaseConnection, expires_at: i64) {
    ip_bans::Entity::update_many()
        .col_expr(ip_bans::Column::ExpiresAt, Expr::value(expires_at))
        .exec(db)
        .await
        .unwrap();
}

/// The game server's end of its link to the login server.
pub struct SimGameServer {
    read: OwnedReadHalf,
    write: OwnedWriteHalf,
    pub crypt: NewCrypt,
}

impl SimGameServer {
    pub async fn send(&mut self, body: Vec<u8>) {
        let data = gs_encrypt(&self.crypt, body);
        write_frame(&mut self.write, &data).await.unwrap();
    }

    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        let mut data = read_frame(&mut self.read, 65533).await.unwrap()?;
        assert!(gs_decrypt(&self.crypt, &mut data), "GS-link checksum");
        Some(data)
    }
}

/// Connects and reads `InitLS`: the link and the login server's RSA modulus. A
/// connection hung up on at once is tried again, since the login server gives a
/// closed link's slot back just after it closes the socket.
pub async fn open_link(gs_addr: std::net::SocketAddr) -> (SimGameServer, BigUint) {
    for _ in 0..200 {
        let (read, write) = TcpStream::connect(gs_addr).await.unwrap().into_split();
        let mut gs = SimGameServer {
            read,
            write,
            crypt: NewCrypt::new(GS_STATIC_BLOWFISH_KEY),
        };
        let Some(init) = gs.recv().await else {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            continue;
        };
        // Protocol rev + RSA modulus (BigInteger.toByteArray()).
        let mut r = PacketReader::new(&init);
        assert_eq!(r.read_u8().unwrap(), 0x00, "InitLS opcode");
        assert_eq!(r.read_i32().unwrap(), 0x0106, "protocol rev");
        let key_len = r.read_i32().unwrap() as usize;
        let modulus = BigUint::from_bytes_be(r.read_bytes(key_len).unwrap());
        return (gs, modulus);
    }
    panic!("no InitLS: the login server refuses every connection");
}

/// Connect and send `key` as the session Blowfish key, the first half of the
/// handshake. The link still uses the static key afterwards.
pub async fn connect_with_key(gs_addr: std::net::SocketAddr, key: &[u8]) -> SimGameServer {
    let (mut gs, modulus) = open_link(gs_addr).await;

    let c = BigUint::from_bytes_be(key).modpow(&BigUint::from(65537u32), &modulus);
    let cb = c.to_bytes_be();
    let mut block = vec![0u8; 64];
    block[64 - cb.len()..].copy_from_slice(&cb);
    let mut w = PacketWriter::new();
    w.write_u8(0x00);
    w.write_i32(block.len() as i32);
    w.write_bytes(&block);
    gs.send(w.into_bytes()).await;
    gs
}

pub struct HandshakedClient {
    pub read: ReadHalf<tls::Stream>,
    pub write: WriteHalf<tls::Stream>,
    pub session_id: i32,
    pub crypt: NewCrypt,
    pub modulus: BigUint,
}

impl HandshakedClient {
    pub async fn send(&mut self, body: &[u8]) {
        let data = login_cipher::encrypt(&self.crypt, body);
        write_frame(&mut self.write, &data).await.unwrap();
    }

    /// Reads and decrypts the next server packet; None on connection close.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        let mut data = read_frame(&mut self.read, 8192).await.unwrap()?;
        self.crypt.decrypt(&mut data);
        assert!(NewCrypt::verify_checksum(&data), "server packet checksum");
        Some(data)
    }
}

/// The first packet of a connection the login server does not want.
pub async fn refusal(addr: std::net::SocketAddr) -> Vec<u8> {
    let mut stream = connect(addr).await;
    let packet = read_frame(&mut stream, 8192).await.unwrap();
    let mut packet = packet.expect("no packet");
    login_cipher::open_first_packet(&mut packet);
    packet
}

/// Connect + decode Init + complete the GameGuard exchange.
pub async fn handshake(addr: std::net::SocketAddr) -> HandshakedClient {
    let (mut read, write) = tokio::io::split(connect(addr).await);

    let mut init = read_frame(&mut read, 8192)
        .await
        .unwrap()
        .expect("no Init frame");
    login_cipher::open_first_packet(&mut init);
    assert_eq!(init[0], 0x00, "Init opcode");
    let session_id = i32::from_le_bytes(init[1..5].try_into().unwrap());
    assert_eq!(
        i32::from_le_bytes(init[5..9].try_into().unwrap()),
        0x0000c621
    );
    let (crypt, modulus) = login_cipher::read_init(&init);

    let mut client = HandshakedClient {
        read,
        write,
        session_id,
        crypt,
        modulus,
    };

    let mut gg = vec![0x07u8];
    gg.extend_from_slice(&session_id.to_le_bytes());
    gg.extend_from_slice(&[0u8; 16]);
    client.send(&gg).await;

    let reply = client.recv().await.expect("no GGAuth");
    assert_eq!(reply[0], 0x0b, "GGAuth opcode");
    client
}

/// Handshake + RequestAuthLogin; returns the first auth reply packet.
pub async fn login(
    addr: std::net::SocketAddr,
    user: &str,
    password: &str,
) -> (HandshakedClient, Vec<u8>) {
    let mut client = handshake(addr).await;
    let block = login_cipher::encrypt_credentials(&client.modulus, user, password);
    let mut body = vec![0x00u8];
    body.extend_from_slice(&block);
    client.send(&body).await;
    let reply = client.recv().await.expect("no auth reply");
    (client, reply)
}
