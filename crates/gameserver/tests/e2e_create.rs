use data::config::geoengine::PathConfig;
use entities::sea_orm;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use commons::network::{PacketWriter, read_frame, write_frame};
use commons::number::ToNumber;
use commons::tls::ServerKey;
use fake_client::{auth_login, tls};
use tokio::io::{ReadHalf, WriteHalf};

fn tls_key() -> &'static ServerKey {
    static KEY: OnceLock<ServerKey> = OnceLock::new();
    KEY.get_or_init(ServerKey::generate)
}

async fn connect(addr: std::net::SocketAddr) -> tls::Stream {
    let connected = tls::connect(addr, &tls_key().fingerprint()).await;
    connected.expect("the handshake succeeds")
}

async fn register_gameserver(db: &sea_orm::DatabaseConnection) {
    entities::repo::gameservers::register(db, 1, "-2ad66b3f483c22be097019f55c8abdf0", "")
        .await
        .unwrap();
}

fn login_config() -> loginserver::config::LoginConfig {
    use loginserver::config::LoginConfig;
    LoginConfig {
        internal_status_bind_address: "127.0.0.1".to_string(),
        internal_status_port: 0,
        login_bind_address: "127.0.0.1".into(),
        port_login: 0,
        tls_key_file: PathBuf::default(),
        game_server_login_host: "127.0.0.1".into(),
        game_server_login_port: 0,
        database_url: String::new(),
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

async fn start_login() -> (std::net::SocketAddr, std::net::SocketAddr) {
    use loginserver::controller::{ControllerSettings, spawn};
    let db = migration::testing::migrated_in_memory().await;
    register_gameserver(&db).await;
    let mut gs_table = loginserver::gs_table::GameServerTable::load(&db).await;
    gs_table.server_names.insert(1, "Bartz".to_string());
    let config = login_config();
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
    let ctx = Arc::new(loginserver::context::LoginContext::new(
        config,
        db,
        controller,
        tls_key().acceptor(),
    ));

    let (listener, addr) = listen().await;
    let (gs_listener, gs_addr) = listen().await;
    loginserver::serve(ctx, listener, gs_listener);
    (addr, gs_addr)
}

async fn listen() -> (tokio::net::TcpListener, std::net::SocketAddr) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
}

async fn read_packet(from: &mut (impl tokio::io::AsyncRead + Unpin)) -> Vec<u8> {
    read_frame(from, 65535).await.unwrap().unwrap()
}

struct LoginClient {
    read: ReadHalf<tls::Stream>,
    write: WriteHalf<tls::Stream>,
}

impl LoginClient {
    async fn send(&mut self, body: &[u8]) {
        write_frame(&mut self.write, body).await.unwrap();
    }
    async fn recv(&mut self) -> Vec<u8> {
        read_packet(&mut self.read).await
    }
    async fn ask(&mut self, opcode: u8, (ok1, ok2): (i32, i32), rest: &[u8]) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_u8(opcode);
        w.write_i32(ok1);
        w.write_i32(ok2);
        w.write_bytes(rest);
        self.send(&w.into_bytes()).await;
        self.recv().await
    }
}

/// Returns loginOk1/2 and playOk1/2. `PlayFail` and "account in use" are
/// retried: the game server may not have registered yet, and an account stays
/// in use until its `PlayerLogout` arrives.
async fn do_login(addr: std::net::SocketAddr, user: &str, password: &str) -> (i32, i32, i32, i32) {
    for _ in 0..400 {
        if let Some(keys) = try_login(addr, user, password).await {
            return keys;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("PlayOk: the game server never became available, or never let go of the account");
}

async fn try_login(
    addr: std::net::SocketAddr,
    user: &str,
    password: &str,
) -> Option<(i32, i32, i32, i32)> {
    let (read, write) = tokio::io::split(connect(addr).await);
    let mut c = LoginClient { read, write };

    c.send(&auth_login(user, password)).await;
    let reply = c.recv().await;
    // LoginFail, REASON_ACCOUNT_IN_USE.
    if reply[..2] == [0x01, 0x07] {
        return None;
    }
    assert_eq!(reply[0], 0x03, "LoginOk");
    let login_ok = (int_at(&reply, 1), int_at(&reply, 5));

    let list = c.ask(0x05, login_ok, &[]).await;
    assert_eq!(list[0], 0x04, "ServerList");

    let play = c.ask(0x02, login_ok, &[1]).await;
    if play[0] == 0x06 {
        return None;
    }
    assert_eq!(play[0], 0x07, "PlayOk");
    Some((login_ok.0, login_ok.1, int_at(&play, 1), int_at(&play, 5)))
}

struct Ground {
    db: commons::db::testing::TestDb,
    data: data::GameData,
    login_addr: std::net::SocketAddr,
    gs_addr: std::net::SocketAddr,
}

async fn prepare(db_tag: &str) -> Ground {
    std::env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game")).unwrap();
    let data = tokio::task::spawn_blocking(data::GameData::load);
    let (db, (login_addr, gs_addr)) =
        tokio::join!(migration::testing::migrated_db(db_tag), start_login());
    Ground {
        db,
        data: data.await.unwrap(),
        login_addr,
        gs_addr,
    }
}

async fn start_game(
    gs_login_addr: std::net::SocketAddr,
    db_url: String,
    cfg: data::config::CombatConfig,
    data: data::GameData,
    security: data::config::SecurityConfig,
) -> std::net::SocketAddr {
    use gameserver::game_loop::channel::GameEvent;
    use gameserver::game_loop::{self, GameThreadChannels, Shutdown};
    use network::connection::{self, NetworkConfig};
    use network::loginlink::{self, LoginLinkConfig};

    let (events_tx, events_rx) = std::sync::mpsc::channel::<GameEvent>();
    let net_tx = gameserver::game_loop::channel::net_event_tx(events_tx.clone());
    let login_tx = gameserver::game_loop::channel::login_event_tx(events_tx.clone());
    let db_event_tx = gameserver::game_loop::channel::db_event_tx(events_tx.clone());
    let path_event_tx = gameserver::game_loop::channel::path_event_tx(events_tx);
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();

    let (db_tx, _db_thread) = db::spawn_with_defaults(db_url, db_event_tx);

    let geo = Arc::new(geo::GeoEngine::empty());
    let (path_tx, path_req_rx) = std::sync::mpsc::channel();
    geo::worker::spawn(
        geo.clone(),
        PathConfig::default(),
        path_req_rx,
        path_event_tx,
    );

    let (login_ready_tx, login_ready_rx) = tokio::sync::oneshot::channel::<()>();
    let _game = game_loop::spawn(
        Shutdown::new(),
        GameThreadChannels {
            events_rx,
            link_tx: link_tx.clone(),
            login_ready_tx,
            db_tx,
            data,
            geo,
            path_tx,
            path_finding: 2,
            path_cfg: PathConfig::default(),
            geoedit_path: "saves/".to_string(),
            max_characters_per_account: 7,
            delete_days: 3,
            starting_adena: 100,
            cfg,
            security: security.clone(),
            install_scripts: gameserver::scripts::install,
            heartbeat: gameserver::game_loop::watchdog::Heartbeat::default(),
        },
    );

    let hex = data::config::HexId::load(1);
    let link_cfg = LoginLinkConfig {
        host: gs_login_addr.ip().to_string(),
        port: gs_login_addr.port(),
        game_port: 0,
        hex_id: hex.hex_id,
        // The test's cwd is the repo's dist/game: never rewrite its hexid.txt.
        hexid_path: None,
        request_id: hex.server_id,
        accept_alternate: false,
        reserve_host: false,
        max_players: 100,
        hosts: vec![("0.0.0.0/0".into(), "127.0.0.1".into())],
        server_list_type: 0x400,
        server_list_bracket: false,
        server_list_age: 0,
        gmonly: false,
    };
    tokio::spawn(loginlink::run(link_cfg, link_rx, login_tx, login_ready_rx));

    let (listener, addr) = listen().await;
    let net_cfg = Arc::new(NetworkConfig {
        tls: tls_key().acceptor(),
        protocol_list: vec![110],
        server_id: 1,
        is_classic: true,
        security,
        drop_packets: true,
        drop_packet_threshold: 2500,
    });
    tokio::spawn(connection::accept_loop(listener, net_tx, net_cfg, None));
    addr
}

struct GameClient {
    stream: tls::Stream,
}

impl GameClient {
    async fn connect(addr: std::net::SocketAddr) -> Self {
        let mut stream = connect(addr).await;
        let mut w = PacketWriter::new();
        w.write_u8(0x0E);
        w.write_i32(110);
        write_frame(&mut stream, &w.into_bytes()).await.unwrap();
        let kp = read_frame(&mut stream, 65535).await.unwrap().unwrap();
        assert_eq!(kp[0], 0x2E, "KeyPacket");
        Self { stream }
    }
    async fn send(&mut self, body: &[u8]) {
        write_frame(&mut self.stream, body).await.unwrap();
    }
    async fn recv(&mut self) -> Vec<u8> {
        read_packet(&mut self.stream).await
    }
    async fn create_character(&mut self, name: &str, race: i32, female: bool, class_id: i32) {
        let mut w = PacketWriter::new();
        w.write_u8(0x0C); // CharacterCreate
        w.write_bytes(&u16str(name));
        w.write_i32(race);
        w.write_i32(i32::from(female));
        w.write_i32(class_id);
        for _ in 0..9 {
            w.write_i32(0); // six stats, hair style, hair colour, face
        }
        self.send(&w.into_bytes()).await;
    }
    async fn select_character(&mut self, slot: i32) {
        let mut w = PacketWriter::new();
        w.write_u8(0x12); // CharacterSelect
        w.write_i32(slot);
        w.write_i16(0);
        for _ in 0..3 {
            w.write_i32(0);
        }
        self.send(&w.into_bytes()).await;
    }
    /// Like `recv`, but skips packets a live world can push at any time.
    async fn recv_skip_status_update(&mut self) -> Vec<u8> {
        const SKIP: &[u8] = &[0x18, 0x0C, 0x08, 0x2F, 0x47, 0x27, 0xCF];
        loop {
            let pkt = self.recv().await;
            let ex_sub =
                (pkt[0] == 0xFE && pkt.len() >= 3).then(|| u16::from_le_bytes([pkt[1], pkt[2]]));
            let skipped_ex = matches!(ex_sub, Some(0x33 | 0x179 | 0x15F | 0x175));
            if !SKIP.contains(&pkt[0]) && !skipped_ex {
                return pkt;
            }
        }
    }
}

fn parse_userinfo_hpmp(ui: &[u8]) -> (i32, i32) {
    // opcode(1) + objectId(4) + initSize(4) + maskCount(2) + mask(3) = 14.
    let mut pos = 14;
    pos += 4; // RELATION block: a bare int, no length prefix.
    let block_len = |b: &[u8], p: usize| u16::from_le_bytes([b[p], b[p + 1]]) as usize;
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    // MAX_HPCPMP: short(len) then maxHp, maxMp, maxCp.
    let hp = i32::from_le_bytes(ui[pos + 2..pos + 6].try_into().unwrap());
    let mp = i32::from_le_bytes(ui[pos + 6..pos + 10].try_into().unwrap());
    (hp, mp)
}

/// Returns `(p_atk, p_def, m_atk_spd)`. STATS block: len(2), i16, then 13 i32s
/// with `p_atk` at 0, `p_def` at 2, `m_atk_spd` at 7.
fn parse_userinfo_stats(ui: &[u8]) -> (i32, i32, i32) {
    let block_len = |b: &[u8], p: usize| u16::from_le_bytes([b[p], b[p + 1]]) as usize;
    let mut pos = 14;
    pos += 4;
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    pos += block_len(ui, pos);
    let field =
        |i: usize| i32::from_le_bytes(ui[pos + 4 + i * 4..pos + 8 + i * 4].try_into().unwrap());
    (field(0), field(2), field(7))
}

fn int_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

fn ex_opcode(pkt: &[u8]) -> i16 {
    assert_eq!(pkt[0], 0xFE, "an extended packet");
    i16::from_le_bytes([pkt[1], pkt[2]])
}

fn u16str(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    v.extend_from_slice(&[0, 0]);
    v
}

async fn enter_lobby(
    login_addr: std::net::SocketAddr,
    game_addr: std::net::SocketAddr,
    account: &str,
) -> GameClient {
    let (lo1, lo2, po1, po2) = do_login(login_addr, account, "pw").await;
    let mut g = GameClient::connect(game_addr).await;
    let mut w = PacketWriter::new();
    w.write_u8(0x2B); // AuthLogin
    w.write_bytes(&u16str(account));
    w.write_i32(po2);
    w.write_i32(po1);
    w.write_i32(lo1);
    w.write_i32(lo2);
    g.send(&w.into_bytes()).await;
    assert_eq!(g.recv().await[0], 0x0A, "LOGIN_SUCCESS");
    g
}

/// The connection flood rule is off here: the classes connect at once from one
/// address.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_starting_class_creates_and_enters_the_world() {
    let Ground {
        db: test_db,
        data,
        login_addr,
        gs_addr,
    } = prepare("e2e_classes").await;
    let templates = Arc::new(data.player_templates.clone());
    let security = data::config::SecurityConfig {
        enable_connection_flood_protection: false,
        ..Default::default()
    };
    let game_addr = start_game(
        gs_addr,
        test_db.url.clone(),
        {
            let mut cfg = data::config::CombatConfig::default();
            cfg.character.disable_tutorial = true;
            cfg
        },
        data,
        security,
    )
    .await;

    let mut classes = tokio::task::JoinSet::new();
    for (n, &(class_id, race, _)) in data::player_template::CREATABLE_CLASSES.iter().enumerate() {
        let templates = templates.clone();
        classes.spawn(async move {
            create_and_enter(login_addr, game_addr, n, class_id, race as i32, &templates).await;
        });
    }
    while let Some(done) = classes.join_next().await {
        if let Err(e) = done {
            std::panic::resume_unwind(e.into_panic());
        }
    }
}

async fn create_and_enter(
    login_addr: std::net::SocketAddr,
    game_addr: std::net::SocketAddr,
    n: usize,
    class_id: i32,
    race: i32,
    templates: &data::player_template::PlayerTemplateData,
) {
    // Ertheia is female-only, and class 124 is the female Kamael soldier.
    let female = race == 6 || class_id == 124;
    let account = format!("cls{}x{n}", std::process::id() % 10000);
    let name = format!("C{}x{n}", std::process::id() % 10000);

    let mut g = enter_lobby(login_addr, game_addr, &account).await;
    assert_eq!(g.recv().await[0], 0x09, "CharSelectionInfo");
    g.create_character(&name, race, female, class_id).await;
    let created = g.recv().await;
    assert_eq!(created[0], 0x0F, "class {class_id}: CharCreateOk");
    drop(g);

    let mut g = enter_lobby(login_addr, game_addr, &account).await;
    let sel = g.recv().await;
    assert_eq!(sel[0], 0x09, "CharSelectionInfo on relogin");
    assert_eq!(int_at(&sel, 1), 1);
    g.select_character(0).await;
    assert_eq!(g.recv().await[0], 0x0B, "class {class_id}: CharSelected");
    g.send(&[0xD0, 0x21, 0x00]).await;
    assert_eq!(g.recv().await[0], 0xFE, "ExUISetting");
    g.send(&[0x11]).await; // EnterWorld
    let ui = g.recv().await;
    assert_eq!(ui[0], 0x32, "class {class_id}: UserInfo");

    // RELATION (4) then BASIC_INFO: len, name, gm, race, sex, base class,
    // class, level; then BASE_STATS: len and eight shorts, LUC and CHA last.
    let short = |p: usize| i16::from_le_bytes([ui[p], ui[p + 1]]);
    let basic = 18;
    let name_units = short(basic + 2).to_usize();
    let p = basic + 4 + name_units * 2;
    assert_eq!(i32::from(ui[p + 1]), race, "class {class_id}: race");
    assert_eq!(ui[p + 2] != 0, female, "class {class_id}: sex");
    assert_eq!(
        (int_at(&ui, p + 3), int_at(&ui, p + 7)),
        (class_id, class_id)
    );
    assert_eq!(ui[p + 11], 1, "class {class_id}: level 1");
    let stats = basic + short(basic).to_usize();
    let t = templates.get(class_id).unwrap();
    assert_eq!(
        (short(stats + 14), short(stats + 16)),
        (t.base_luc.to_i16(), t.base_cha.to_i16()),
        "class {class_id}: LUC/CHA"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn full_login_to_character_create() {
    let Ground {
        db: test_db,
        data,
        login_addr,
        gs_addr,
    } = prepare("e2e").await;
    let db_url = test_db.url.clone();
    let game_addr = start_game(
        gs_addr,
        db_url.clone(),
        {
            // Vitality must be on: the enter-world burst walked below includes
            // `ExVitalityEffectInfo`.
            let mut cfg = data::config::CombatConfig::default();
            cfg.character.enable_vitality = true;
            // The client re-selects its character at once, and the 3 s
            // `CharacterSelect` flood window would silently swallow that, so
            // this one protector is off.
            cfg.flood_protector
                .disable(data::config::flood_protector::FloodAction::CharacterSelect);
            // No tutorial: it fires 5 s after login and pushes packets into the
            // middle of the exchange.
            cfg.character.disable_tutorial = true;
            cfg
        },
        data.clone(),
        { data::config::SecurityConfig::default() },
    )
    .await;

    let account = format!("e2e{}", std::process::id() % 100_000);
    let mut g = enter_lobby(login_addr, game_addr, &account).await;
    let connected_at = tokio::time::Instant::now();
    let sel = g.recv().await;
    assert_eq!(sel[0], 0x09, "expected CharSelectionInfo");
    assert_eq!(int_at(&sel, 1), 0, "no characters yet");

    // NewCharacter → NewCharacterSuccess (0x0D).
    g.send(&[0x13]).await;
    let templates = g.recv().await;
    assert_eq!(templates[0], 0x0D, "expected NewCharacterSuccess");
    assert!(int_at(&templates, 1) >= 9, "creatable templates offered");

    let name = format!("Hero{}", std::process::id() % 10000);
    let mut w = PacketWriter::new();
    w.write_u8(0xD0);
    w.write_i16(0xA9); // REQUEST_CHARACTER_NAME_CREATABLE
    w.write_bytes(&u16str(&name));
    g.send(&w.into_bytes()).await;
    let creatable = g.recv().await;
    assert_eq!(ex_opcode(&creatable), 0x10B, "EX_IS_CHAR_NAME_CREATABLE");
    assert_eq!(int_at(&creatable, 3), -1, "name should be creatable");

    g.create_character(&name, 1, false, 10).await;

    // `CharSelectionInfo` is not sent again after a creation: `CharCreateOk` is
    // the only reply.
    let created = g.recv().await;
    assert_eq!(
        created[0], 0x0F,
        "expected CharCreateOk, got opcode 0x{:02x}",
        created[0]
    );
    assert_eq!(int_at(&created, 1), 1);

    drop(g);
    // The listener refuses a second connection from one address within
    // `FastConnectionTime` of the first.
    let window = data::config::SecurityConfig::default().fast_connection_time;
    tokio::time::sleep_until(connected_at + Duration::from_millis(window.to_u64())).await;
    let mut g2 = enter_lobby(login_addr, game_addr, &account).await;
    let sel2 = g2.recv().await;
    assert_eq!(sel2[0], 0x09, "CharSelectionInfo on relogin");
    assert_eq!(int_at(&sel2, 1), 1, "the created character persisted");

    g2.select_character(0).await;
    let selected = g2.recv().await;
    assert_eq!(selected[0], 0x0B, "CharSelected");

    // The client requests its key mapping while entering (0xD0 / 0x21) → ExUISetting.
    g2.send(&[0xD0, 0x21, 0x00]).await;
    let ui_setting = g2.recv().await;
    assert_eq!(ex_opcode(&ui_setting), 0x71, "EX_UI_SETTING");

    g2.send(&[0x11]).await; // EnterWorld
    let ui = g2.recv().await;
    assert_eq!(ui[0], 0x32, "UserInfo");
    check_enter_world_user_info(&ui, &data);

    check_enter_world_burst(&mut g2, ui[0]).await;

    // In-game, the client requests the manor list (0xD0 / 0x01) → ExSendManorList.
    g2.send(&[0xD0, 0x01, 0x00]).await;
    let manor = g2.recv_skip_status_update().await;
    assert_eq!(ex_opcode(&manor), 0x22, "EX_SEND_MANOR_LIST");

    // `RequestUserBanInfo` gets no reply; the answered `SkillCoolTime` request
    // after it proves the stream stayed aligned.
    g2.send(&[0xD0, 0x38, 0x01]).await;
    g2.send(&[0xA6]).await;
    let cool = g2.recv_skip_status_update().await;
    assert_eq!(cool[0], 0xC7, "SkillCoolTime reply to RequestSkillCoolTime");

    g2.send(&[0x57]).await;
    let restart = g2.recv_skip_status_update().await;
    assert_eq!(restart[0], 0x71, "RestartResponse");
    assert_eq!(int_at(&restart, 1), 1, "RestartResponse.TRUE");
    let sel3 = g2.recv_skip_status_update().await;
    assert_eq!(sel3[0], 0x09, "CharSelectionInfo re-sent after restart");
    assert_eq!(int_at(&sel3, 1), 1, "character still listed");

    g2.select_character(0).await;
    assert_eq!(
        g2.recv_skip_status_update().await[0],
        0x0B,
        "CharSelected after restart"
    );
    g2.send(&[0x11]).await; // EnterWorld
    assert_eq!(
        g2.recv_skip_status_update().await[0],
        0x32,
        "UserInfo after re-enter"
    );
    let mut n = 0;
    loop {
        let op = g2.recv().await[0];
        if op == 0x62 {
            break;
        }
        if op == 0x0C {
            continue;
        }
        n += 1;
        assert!(n < 60, "re-enter burst did not terminate");
    }

    g2.send(&[0x00]).await;
    assert_eq!(g2.recv_skip_status_update().await[0], 0x84, "LeaveWorld");

    check_stored_character(&db_url, &name).await;

    test_db.remove();
}

async fn check_stored_character(db_url: &str, name: &str) {
    // 8 skills: 5 level-1 auto-get skills of the class tree plus Lucky, Common
    // Craft and Change Hair Accessory of the common tree.
    use entities::entity::{character_skills, characters};
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
    let check = commons::db::connect(db_url, 1).await.unwrap();
    // The store lands on the database thread after `LeaveWorld`.
    let mut stored;
    let mut waits = 0;
    loop {
        stored = characters::Entity::find()
            .filter(characters::Column::CharName.eq(name))
            .one(&check)
            .await
            .unwrap()
            .expect("the created character");
        if (stored.online == Some(0) && stored.last_access > 0) || waits == 200 {
            break;
        }
        waits += 1;
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let skill_count = character_skills::Entity::find()
        .filter(character_skills::Column::CharId.eq(stored.char_id))
        .count(&check)
        .await
        .unwrap();
    assert_eq!(skill_count, 8, "Human Mystic should start with 8 skills");

    assert_eq!(
        stored.online,
        Some(0),
        "character marked offline after logout"
    );
    assert!(stored.last_access > 0, "lastAccess written on logout");
    check.close().await.unwrap();
}

fn check_enter_world_user_info(ui: &[u8], data: &data::GameData) {
    // Level-1 Human Mystic (STR 0.699, WIT 1.197, CHA 1.002, level mod 0.9).
    // p_atk: staff 30 * STR * level * CHA = 18; p_def: armor 125 (incl.
    // template cloak 1) * level * CHA = 112; cast speed: 333 * WIT * CHA * 1.5
    // (Spellcraft in a robe) = 599.
    let (p_atk, p_def, cast_speed) = parse_userinfo_stats(ui);
    assert_eq!(
        (p_atk, p_def, cast_speed),
        (18, 112, 599),
        "enter-world UserInfo STATS block"
    );
    let (max_hp, max_mana) = parse_userinfo_hpmp(ui);
    let mystic = data.player_templates.get(10).unwrap();
    let gear_bonus = |stat: data::model::stats::Stat| -> f64 {
        data.initial_equipment
            .get(10)
            .iter()
            .filter(|i| i.equipped)
            .filter_map(|i| data.item_data.item_stats(i.item_id))
            .flat_map(|s| s.bonuses.iter())
            .filter(|(st, _)| *st == stat)
            .map(|(_, v)| *v)
            .sum()
    };
    let expected_hp = (data::model::max_vitals::calc_max_hp(
        data,
        mystic,
        &data::model::components::stats::BaseStats::from_template(mystic),
        1,
        None,
        &data::model::components::stats::StatModifiers::default(),
    ) + gear_bonus(data::model::stats::Stat::MaxHp))
    .to_i32();
    let expected_mana = (data::model::max_vitals::calc_max_mp(
        data,
        mystic,
        &data::model::components::stats::BaseStats::from_template(mystic),
        1,
        None,
        &data::model::components::stats::StatModifiers::default(),
    ) + gear_bonus(data::model::stats::Stat::MaxMp))
    .to_i32();
    assert_eq!(
        max_hp, expected_hp,
        "UserInfo max HP matches the calc ({expected_hp})"
    );
    assert_eq!(
        max_mana, expected_mana,
        "UserInfo max MP matches the gear-inclusive calc ({expected_mana})"
    );
    assert!(
        max_hp > 90 && max_hp < 110,
        "Human Mystic level 1 HP is ~99"
    );
    assert!(
        expected_mana
            > data::model::max_vitals::calc_max_mp(
                data,
                mystic,
                &data::model::components::stats::BaseStats::from_template(mystic),
                1,
                None,
                &data::model::components::stats::StatModifiers::default()
            )
            .to_i32(),
        "equipped gear raised Max MP above the naked value"
    );
}

async fn check_enter_world_burst(g2: &mut GameClient, ui_opcode: u8) {
    // The welcome SystemMessage (0x62) is the last packet of entering the
    // world.
    let mut opcodes = vec![ui_opcode];
    let mut item_list_pkt = None;
    let mut equip_slot_pkt = None;
    let mut shortcut_init_pkt = None;
    loop {
        let pkt = g2.recv().await;
        if pkt[0] == 0x0C {
            continue;
        }
        opcodes.push(pkt[0]);
        // `ItemList` comes twice: `sendType` 1 is the header (byte 1, int 0,
        // int n), 2 carries the items (byte 2, int n, int n, items).
        if pkt[0] == 0x11 && pkt[1] == 2 {
            item_list_pkt = Some(pkt.clone());
        }
        if pkt[0] == 0x45 {
            shortcut_init_pkt = Some(pkt.clone());
        }
        if pkt[0] == 0xFE && pkt.len() >= 3 && i16::from_le_bytes([pkt[1], pkt[2]]) == 0x156 {
            equip_slot_pkt = Some(pkt.clone());
        }
        if pkt[0] == 0x62 {
            break;
        }
        assert!(opcodes.len() < 60, "enter-world burst did not terminate");
    }
    assert!(opcodes.contains(&0x11), "ItemList");
    assert!(opcodes.contains(&0x45), "ShortCutInit");
    assert!(opcodes.contains(&0xE8), "SendMacroList");
    assert!(opcodes.contains(&0x86), "QuestList");
    assert!(opcodes.contains(&0x5F), "SkillList");
    assert!(opcodes.contains(&0x75), "L2FriendList");
    assert!(
        opcodes.iter().filter(|&&o| o == 0x32).nth(1).is_some(),
        "UserInfo sent twice"
    );

    // Self Heal lands on slot 10, as does the global Sit/Stand, and the class
    // list overwrites the global entry; the disabled macro preset is dropped.
    let shortcut_init = shortcut_init_pkt.expect("ShortCutInit packet");
    let shortcut_count = i32::from_le_bytes([
        shortcut_init[1],
        shortcut_init[2],
        shortcut_init[3],
        shortcut_init[4],
    ]);
    assert_eq!(shortcut_count, 5, "Human Mystic starting panel");

    let item_list = item_list_pkt.expect("ItemList packet");
    let item_count = i32::from_le_bytes(item_list[2..6].try_into().unwrap());
    assert!(
        item_count >= 13,
        "Human Mystic should start with at least 13 items, got {item_count}"
    );

    let equip_slot = equip_slot_pkt.expect("ExUserInfoEquipSlot packet");
    let rhand_wire_index = data::enums::InventorySlot::VALUES
        .iter()
        .position(|s| matches!(s, data::enums::InventorySlot::RHand))
        .unwrap();
    let block_start = 14 + rhand_wire_index * 22; // marker+sub+objectId+count+mask(5) header
    let rhand_item_id = i32::from_le_bytes(
        equip_slot[block_start + 6..block_start + 10]
            .try_into()
            .unwrap(),
    );
    assert_eq!(rhand_item_id, 177, "Mage Staff equipped in RHand");
}
