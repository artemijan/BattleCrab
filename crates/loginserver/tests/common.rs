//! What the login server's tests share: the server itself, its database, a
//! client and a game server that talk to it.

// Each test binary compiles this module separately and uses a different
// subset of it, so per-binary dead_code warnings are false positives.
#![allow(dead_code)]

use commons::number::ToNumber;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use commons::crypt::NewCrypt;
use commons::network::{PacketReader, PacketWriter, read_frame, write_frame};
use commons::tls::ServerKey;
use entities::entity::{account_data, accounts, ip_bans};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::sea_query::Expr;
use entities::sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use fake_client::{auth_login, tls};
use loginserver::config::LoginConfig;
use loginserver::context::{LoginContext, Timeouts};
use loginserver::controller::{ControllerHandle, ControllerSettings, spawn};
use loginserver::gs_link::packets::{GS_STATIC_BLOWFISH_KEY, gs_decrypt, gs_encrypt};
use loginserver::gs_table::{GameServerTable, hexid_from_string};
use num_bigint_dig::BigUint;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};

/// The stock hexid of game server 1 (same as dist).
pub const HEXID: &str = "-2ad66b3f483c22be097019f55c8abdf0";

/// The key of every login server in a test.
pub fn tls_key() -> &'static ServerKey {
    static KEY: OnceLock<ServerKey> = OnceLock::new();
    KEY.get_or_init(ServerKey::generate)
}

/// A client's connection to the login server.
///
/// # Panics
///
/// When the handshake fails.
pub async fn connect(addr: std::net::SocketAddr) -> tls::Stream {
    let connected = tls::connect(addr, &tls_key().fingerprint()).await;
    connected.expect("the handshake succeeds")
}

#[must_use]
pub fn test_config() -> LoginConfig {
    LoginConfig {
        // Status channel off in tests: nothing binds a monitoring port.
        internal_status_bind_address: "127.0.0.1".into(),
        internal_status_port: 0,
        login_bind_address: "127.0.0.1".into(),
        port_login: 0,
        tls_key_file: PathBuf::default(),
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

/// The game server table with the stock row of server 1, named as in dist.
///
/// # Panics
///
/// When the database refuses the row.
pub async fn stock_gs_table(db: &DatabaseConnection) -> GameServerTable {
    let registered = entities::repo::gameservers::register(db, 1, HEXID, "").await;
    registered.unwrap();
    let mut table = GameServerTable::load(db).await;
    table.server_names.insert(1, "Bartz".to_string());
    table
}

/// A listener on a free local port, and its address.
async fn listen() -> (TcpListener, std::net::SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

pub async fn start_server(config: LoginConfig) -> TestServer {
    start_server_with(config, Timeouts::default()).await
}

/// # Panics
///
/// When the database or a listener does not start.
pub async fn start_server_with(config: LoginConfig, timeouts: Timeouts) -> TestServer {
    let test_db = migration::testing::migrated_db("login").await;
    let db = commons::db::connect(&test_db.url, 2).await.unwrap();
    let mut gs_table = stock_gs_table(&db).await;
    gs_table.server_names.insert(2, "Sieghardt".to_string());

    let controller = spawn(
        ControllerSettings {
            auto_create_accounts: config.auto_create_accounts,
            login_try_before_ban: config.login_try_before_ban,
            login_block_after_ban_ms: i64::from(config.login_block_after_ban) * 1000,
            show_licence: config.show_licence,
            accept_new_gameserver: config.accept_new_gameserver,
        },
        db.clone(),
        gs_table,
    );
    let mut ctx = LoginContext::new(config, db.clone(), controller.clone(), tls_key().acceptor());
    ctx.timeouts = timeouts;
    let ctx = Arc::new(ctx);

    let (listener, addr) = listen().await;
    let (gs_listener, gs_addr) = listen().await;
    loginserver::serve(ctx, listener, gs_listener);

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
///
/// # Panics
///
/// When five seconds pass without it.
pub async fn wait_until(what: &str, done: impl AsyncFn() -> bool) {
    for _ in 0..200 {
        if done().await {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("never happened: {what}");
}

/// Game server 1 reports `account` as its one player (`PlayerInGame`), and the
/// login server has taken note.
pub async fn report_in_game(server: &TestServer, gs: &mut SimGameServer, account: &str) {
    let mut w = PacketWriter::new();
    w.write_u8(0x02);
    w.write_i16(1);
    w.write_string(account);
    gs.send(w.into_bytes()).await;
    wait_until("a player in game", async || {
        server.controller.status_snapshot().await[0].players == 1
    })
    .await;
}

/// The game account `login`.
///
/// # Panics
///
/// When there is no such account.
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
///
/// # Panics
///
/// When the database refuses the row.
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

/// # Panics
///
/// When the database refuses the row.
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

/// # Panics
///
/// When the database fails.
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
///
/// # Panics
///
/// When no ban is stored.
pub async fn only_ip_ban(db: &DatabaseConnection) -> ip_bans::Model {
    ip_bans::Entity::find()
        .one(db)
        .await
        .unwrap()
        .expect("an IP ban is stored")
}

/// # Panics
///
/// When the database refuses the row.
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
///
/// # Panics
///
/// When the database fails.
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
    /// # Panics
    ///
    /// When the socket fails.
    pub async fn send(&mut self, body: Vec<u8>) {
        let data = gs_encrypt(&self.crypt, body);
        write_frame(&mut self.write, &data).await.unwrap();
    }

    /// # Panics
    ///
    /// When the socket fails or the checksum is wrong.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        let mut data = read_frame(&mut self.read, 65533).await.unwrap()?;
        assert!(gs_decrypt(&self.crypt, &mut data), "GS-link checksum");
        Some(data)
    }
}

/// Connects and reads `InitLS`: the link and the login server's RSA modulus. A
/// connection hung up on at once is tried again, since the login server gives a
/// closed link's slot back just after it closes the socket.
///
/// # Panics
///
/// When the login server refuses every connection.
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
        let key_len = usize::try_from(r.read_i32().unwrap()).unwrap();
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
    w.write_i32(block.len().to_i32());
    w.write_bytes(&block);
    gs.send(w.into_bytes()).await;
    gs
}

/// Connect + key exchange: the link uses `key` from here on.
pub async fn link_with_key(gs_addr: std::net::SocketAddr, key: &[u8]) -> SimGameServer {
    let mut gs = connect_with_key(gs_addr, key).await;
    gs.crypt = NewCrypt::new(key);
    gs
}

/// `GameServerAuth` (the `AuthRequest` sender layout) as far as the hexid,
/// which comes next with its length and then the hosts.
#[must_use]
pub fn game_server_auth(
    desired_id: u8,
    accept_alternate: bool,
    port: u16,
    max_players: i32,
) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(0x01);
    w.write_u8(desired_id);
    w.write_u8(u8::from(accept_alternate));
    w.write_u8(0); // reserveHost
    w.write_i16(port.cast_signed());
    w.write_i32(max_players);
    w
}

/// Connect + key exchange + `auth` finished with `hexid` and one host, exactly
/// like `LoginServerThread`. Returns the link and the answer.
///
/// # Panics
///
/// When the link closes before the answer.
pub async fn send_registration(
    gs_addr: std::net::SocketAddr,
    mut auth: PacketWriter,
    hexid: &str,
) -> (SimGameServer, Vec<u8>) {
    let mut new_key = [0u8; 16];
    new_key[0] = 0x42;
    for (i, b) in (1..=u8::MAX).zip(&mut new_key[1..]) {
        *b = i.wrapping_mul(29).wrapping_add(3);
    }
    let mut gs = link_with_key(gs_addr, &new_key).await;

    let hexid = hexid_from_string(hexid).unwrap();
    auth.write_i32(hexid.len().to_i32());
    auth.write_bytes(&hexid);
    auth.write_i32(1); // subnet/host pair count
    auth.write_string("0.0.0.0/0");
    auth.write_string("127.0.0.1");
    gs.send(auth.into_bytes()).await;
    let answer = gs.recv().await.expect("no AuthResponse");
    (gs, answer)
}

pub struct Client {
    pub read: ReadHalf<tls::Stream>,
    pub write: WriteHalf<tls::Stream>,
}

impl Client {
    pub async fn connect(addr: std::net::SocketAddr) -> Self {
        let (read, write) = tokio::io::split(connect(addr).await);
        Self { read, write }
    }

    /// # Panics
    ///
    /// When the socket fails.
    pub async fn send(&mut self, body: &[u8]) {
        write_frame(&mut self.write, body).await.unwrap();
    }

    /// The next server packet; None on connection close.
    ///
    /// # Panics
    ///
    /// When the socket fails.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        read_frame(&mut self.read, 8192).await.unwrap()
    }

    /// Asks for the server list with `login_key` and returns it.
    pub async fn server_list(&mut self, login_key: SessionInts) -> Vec<u8> {
        self.send(&request_server_list(login_key)).await;
        self.recv_server_list().await
    }

    /// # Panics
    ///
    /// When the next packet is not the server list.
    pub async fn recv_server_list(&mut self) -> Vec<u8> {
        let list = self.recv().await.expect("no ServerList");
        assert_eq!(list[0], 0x04, "ServerList opcode");
        list
    }
}

/// Half a session key, as `LoginOk` and `PlayOk` carry it.
pub type SessionInts = [i32; 2];

/// The two ints after the opcode.
///
/// # Panics
///
/// When the packet is too short.
#[must_use]
pub fn session_ints(packet: &[u8]) -> SessionInts {
    [1, 5].map(|at| i32::from_le_bytes(packet[at..at + 4].try_into().unwrap()))
}

/// The session ints of `reply`, which has to be `LoginOk`.
///
/// # Panics
///
/// When it is another packet.
#[track_caller]
#[must_use]
pub fn login_ok(reply: &[u8]) -> SessionInts {
    assert_eq!(reply[0], 0x03, "LoginOk");
    session_ints(reply)
}

/// `reply` is `LoginFail` with `reason`, called `name`.
///
/// # Panics
///
/// When it is not.
#[track_caller]
pub fn assert_login_fail(reply: &[u8], reason: u8, name: &str) {
    assert_eq!(reply[0], 0x01, "LoginFail opcode");
    assert_eq!(reply[1], reason, "{name}");
}

/// A client packet that starts with the session ints of `LoginOk`.
#[must_use]
pub fn with_login_key(opcode: u8, login_key: SessionInts) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcode);
    for part in login_key {
        w.write_i32(part);
    }
    w
}

#[must_use]
pub fn request_server_list(login_key: SessionInts) -> Vec<u8> {
    with_login_key(0x05, login_key).into_bytes()
}

/// Connect + `RequestAuthLogin`; returns the first auth reply packet.
///
/// # Panics
///
/// When the server closes without an answer.
pub async fn login(addr: std::net::SocketAddr, user: &str, password: &str) -> (Client, Vec<u8>) {
    let mut client = Client::connect(addr).await;
    client.send(&auth_login(user, password)).await;
    let reply = client.recv().await.expect("no auth reply");
    (client, reply)
}

/// [`login`] with the password "pw", which lets `user` in; the session ints.
pub async fn logged_in(addr: std::net::SocketAddr, user: &str) -> (Client, SessionInts) {
    let (client, reply) = login(addr, user, "pw").await;
    (client, login_ok(&reply))
}

/// [`login`] of a `user` whose account is in use, so it is refused.
pub async fn login_in_use(addr: std::net::SocketAddr, user: &str) -> Client {
    let (client, reply) = login(addr, user, "pw").await;
    assert_login_fail(&reply, 0x07, "REASON_ACCOUNT_IN_USE");
    client
}
