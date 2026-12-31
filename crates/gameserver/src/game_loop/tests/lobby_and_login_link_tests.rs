//! The lobby: which names a new character may take, where it starts, the PIN
//! window, and what goes over the login link for them.
//! Deterministic: no roll, the clock pinned where it is read.

use super::*;
use crate::game_loop::client::secondary_auth;

const ME: i32 = 41_101;

fn lobby(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let (out, rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out, "acct", vec![dummy_char(ME, "Lobbyist")]);
    world.clients.insert(9, ClientSession::InLobby(s));
    rx
}

// --- A new character ---------------------------------------------------------------

/// What a client in the [`lobby`] is sent when `handler` gets `body` from it.
fn lobby_answer(
    world: &mut World,
    handler: fn(&mut World, u32, &[u8]),
    body: &[u8],
) -> Vec<Vec<u8>> {
    let mut rx = lobby(world);
    handler(world, 9, body);
    drain(&mut rx)
}

/// The lobby's answer to creating a character called `name`; nothing once the
/// name has gone on to the DB.
fn create(world: &mut World, name: &str) -> Vec<Vec<u8>> {
    let body = character_create_body(name, 0);
    lobby_answer(world, handle_character_create, &body)
}

/// The same for `RequestCharacterNameCreatable`.
fn probe(world: &mut World, name: &str) -> Vec<Vec<u8>> {
    let handler = handle_request_character_name_creatable;
    lobby_answer(world, handler, &name_body(name))
}

/// `CharacterCreate`: `StringUtil.isAlphaNumeric` (letters and decimal
/// digits of the BMP), then `CnameTemplate` in full; the 16 limit counts
/// UTF-16 units.
#[test]
fn character_names_take_is_alpha_numeric_and_the_name_template() {
    use network::server_packets::char_create_fail as fail;
    let (mut world, ..) = combat_test_world();
    assert_eq!(create(&mut world, "Ⅻking"), vec![fail(4)], "Nl is no digit");
    assert_eq!(create(&mut world, "x²"), vec![fail(4)], "No is no digit");
    assert_eq!(
        create(&mut world, &"𝐀".repeat(9)),
        vec![fail(3)],
        "18 UTF-16 units"
    );
    assert_eq!(create(&mut world, "𝐀"), vec![fail(4)], "outside the BMP");
    assert!(
        create(&mut world, "名前2").is_empty(),
        "on to the DB thread"
    );

    world.cfg.server.char_name_template = "[A-Z][a-z]*".into();
    assert_eq!(create(&mut world, "lower"), vec![fail(4)]);
    commons::assert_empty!(create(&mut world, "Upper"));
    // A broken pattern falls back to `.*`.
    world.cfg.server.char_name_template = "[".into();
    commons::assert_empty!(create(&mut world, "lower"));
}

/// `RequestCharacterNameCreatable` runs the same two checks.
#[test]
fn the_name_creatable_probe_takes_the_same_checks() {
    let (mut world, ..) = combat_test_world();
    let invalid = server_packets::ex_is_char_name_creatable(4);
    assert_eq!(probe(&mut world, "Ⅻ"), vec![invalid.clone()]);
    assert_eq!(probe(&mut world, ""), vec![invalid.clone()]);
    world.cfg.server.char_name_template = "[A-Z][a-z]*".into();
    assert_eq!(probe(&mut world, "lower"), vec![invalid]);
    assert!(probe(&mut world, "Upper").is_empty(), "asked of the DB");
}

/// `FakePlayerData.getProperName(_name) != null`: a fake player's name, any
/// case, is `INCORRECT_NAME` at creation and `NAME_ALREADY_EXISTS` at the probe.
/// Only a kept `<fakePlayer>` template (`EnableFakePlayers` on) names one.
#[test]
fn a_fake_players_name_is_refused() {
    use network::server_packets::char_create_fail as fail;
    let (mut world, ..) = combat_test_world();
    assert!(
        create(&mut world, "Evi").is_empty(),
        "no fake players: on to the DB"
    );
    commons::assert_empty!(probe(&mut world, "Evi"));

    world.data.npc_data.insert_fake_player_name_for_test("Evi");
    assert_eq!(create(&mut world, "eVI"), vec![fail(4)]);
    assert_eq!(
        probe(&mut world, "EVI"),
        vec![server_packets::ex_is_char_name_creatable(2)]
    );
    // The 16-character limit is still tested first.
    world
        .data
        .npc_data
        .insert_fake_player_name_for_test("Abcdefghijklmnopq");
    assert_eq!(create(&mut world, "Abcdefghijklmnopq"), vec![fail(3)]);
}

/// `initNewChar`: `StartingLocation.ini`'s point comes first, then, with the
/// faction system on, its `StartingLocation`; neither on the dist.
#[test]
fn a_new_character_starts_at_the_custom_then_the_faction_start() {
    const CUSTOM: (i32, i32, i32) = (1, 2, 3);
    const FACTION: (i32, i32, i32) = (85332, 16199, -1252);
    let start = |custom: bool, faction: bool| {
        let (mut world, mut db, _link) = combat_test_world();
        world.cfg.custom_misc.custom_starting_location_enabled = custom;
        world.cfg.custom_misc.custom_starting_location = CUSTOM;
        world.cfg.custom_misc.faction_system_enabled = faction;
        drain_db(&mut db);
        create(&mut world, "Newbie");
        drain_db(&mut db)
            .into_iter()
            .find_map(|cmd| match cmd {
                db::DbCommand::CreateCharacter { data, .. } => Some((data.x, data.y, data.z)),
                _ => None,
            })
            .expect("created")
    };
    let plain = start(false, false);
    assert!(plain != CUSTOM && plain != FACTION, "neither: {plain:?}");
    assert_eq!(start(false, true), FACTION, "the faction system on");
    assert_eq!(start(true, true), CUSTOM, "both: the custom point wins");
}

// --- The login link: SecondaryAuth and ChangePassword -------------------------

fn sa_world() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, link_rx) = admin_world();
    world.cfg.secondary_auth = data::config::SecondaryAuthConfig::load_from(data::DIST_GAME);
    world.cfg.secondary_auth.enabled = true;
    world.forced_now_millis = Some(1_000_000);
    let rx = lobby(&mut world);
    (world, db_rx, link_rx, rx)
}

fn select_slot_0(world: &mut World) {
    let mut w = PacketWriter::new();
    w.write_i32(0);
    crate::game_loop::client::lobby::select::handle_character_select(world, 9, &w.into_bytes());
}

fn verify(world: &mut World, pin: &str) {
    let mut w = PacketWriter::new();
    w.write_string(pin);
    secondary_auth::handle_verify(world, 9, &w.into_bytes());
}

fn pin_vars(db_rx: &mut db::CmdRx) -> Vec<(String, String)> {
    drain_db(db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreAccountVar { var, value, .. } => Some((var, value)),
            _ => None,
        })
        .collect()
}

/// The PIN check answers OK, and nothing stops the character select.
#[track_caller]
fn assert_let_through(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) {
    secondary_auth::handle_check(world, 9);
    assert_eq!(drain(rx), vec![server_packets::ex_2nd_password_check(2)]);
    assert!(!secondary_auth::gate_character_select(world, 9));
}

/// With `SecondaryAuth.xml` on, `CharacterSelect` opens the PIN window
/// instead of selecting: NEW without a stored PIN. A forbidden or short PIN
/// is a `WRONG_PATTERN` ack; a good one is stored hashed and acked. A wrong
/// PIN counts a try, the right one authes the client and the select goes on.
#[test]
fn the_pin_gates_character_select() {
    let (mut world, mut db_rx, _link, mut rx) = sa_world();
    secondary_auth::on_loaded(&mut world, 9, None, None);
    select_slot_0(&mut world);
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_check(0)]
    );

    let set = |world: &mut World, pin: &str| {
        let mut w = PacketWriter::new();
        w.write_u8(0);
        w.write_string(pin);
        secondary_auth::handle_req(world, 9, &w.into_bytes());
    };
    set(&mut world, "123456");
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_ack(0, true)]
    );
    set(&mut world, "12345");
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_ack(0, true)]
    );
    set(&mut world, "246813");
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_ack(0, false)]
    );
    let hash = commons::crypt::sha1_password("246813");
    assert_eq!(pin_vars(&mut db_rx), vec![("secauth_pwd".into(), hash)]);

    // A set PIN prompts.
    select_slot_0(&mut world);
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_check(1)]
    );
    verify(&mut world, "111222");
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_verify(1, 1)]
    );
    assert_eq!(
        pin_vars(&mut db_rx),
        vec![("secauth_wte".into(), "1".into())]
    );
    verify(&mut world, "246813");
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_verify(0, 1)],
        "Java reports the tries without resetting them"
    );
    assert_eq!(
        pin_vars(&mut db_rx),
        vec![("secauth_wte".into(), "0".into())]
    );

    // Authed: the check answers OK and the select is no longer stopped.
    assert_let_through(&mut world, &mut rx);
}

/// The `maxAttempts`-th wrong PIN bans the account and the IP at the login
/// server for `banTime` minutes, sends the `SATempBan` mail, and closes the
/// client with `PASSWORD_BAN`.
#[test]
fn the_last_wrong_pin_bans_at_the_login_server() {
    let (mut world, mut db_rx, mut link, mut rx) = sa_world();
    world.cfg.secondary_auth.max_attempts = 2;
    world.cfg.secondary_auth.ban_time = 7;
    world.cfg.secondary_auth.recovery_link = "http://recover.test".into();
    secondary_auth::on_loaded(
        &mut world,
        9,
        Some(commons::crypt::sha1_password("246813")),
        Some("1".into()),
    );
    verify(&mut world, "111222");
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_verify(2, 2)]
    );
    assert!(world.clients.get(&9).is_none(), "closed");
    assert_eq!(
        pin_vars(&mut db_rx),
        vec![("secauth_wte".into(), "0".into())]
    );
    let sent = drain_rx(&mut link);
    assert!(sent.iter().any(|c| matches!(
        c,
        LoginLinkCommand::TempBan { account, ip, until_millis }
            if account == "acct" && ip == "127.0.0.1" && *until_millis == 1_000_000 + 7 * 60_000
    )));
    assert!(sent.iter().any(|c| matches!(
        c,
        LoginLinkCommand::SendMail { account, mail_id, args }
            if account == "acct" && mail_id == "SATempBan"
                && args == &["127.0.0.1", "2", "7", "http://recover.test"]
    )));
}

/// With the system off, which is the default, the check answers OK and nothing
/// is gated.
#[test]
fn the_pin_is_off_by_default_and_lets_the_lobby_through() {
    let (mut world, ..) = admin_world();
    assert!(!world.cfg.secondary_auth.enabled);
    let mut rx = lobby(&mut world);
    assert_let_through(&mut world, &mut rx);
}

/// `.changepassword` (registered with `AllowChangePassword`): the three
/// tokens are checked here and sent to the login server; its
/// `ChangePasswordResponse` line reaches the named player.
#[test]
fn change_password_goes_to_the_login_server() {
    let (mut world, _db_tx, _db_rx, mut link) = admin_world();
    let mut me = ingame_player_access(&mut world, 1, ME, 0);
    drain(&mut me);
    let say = |world: &mut World, text: &str| {
        crate::game_loop::social::chat::handle_say2(world, 1, &say2_body(text, 0, None));
    };
    say(&mut world, ".changepassword old newpw newpw");
    assert!(drain_rx(&mut link).is_empty(), "unregistered: said aloud");

    world.cfg.custom_misc.allow_change_password = true;
    say(&mut world, ".changepassword old newpw other");
    assert!(
        texts(&drain(&mut me))
            .contains(&"The new password doesn't match with the repeated one!".to_string())
    );
    say(&mut world, ".changepassword old ab ab");
    assert!(texts(&drain(&mut me)).contains(
        &"The new password is shorter than 3 chars! Please try with a longer one.".to_string()
    ));
    say(&mut world, ".changepassword old");
    assert!(
        texts(&drain(&mut me))
            .contains(&"Invalid password data! You have to fill all boxes.".to_string())
    );
    assert!(drain_rx(&mut link).is_empty());

    say(&mut world, ".changepassword \u{a0}old newpw\u{a0} newpw");
    let sent = drain_rx(&mut link);
    assert!(sent.iter().any(|c| matches!(
        c,
        LoginLinkCommand::ChangePassword { account, character, old_password, new_password }
            if account == "bob" && character == "P41101" && old_password == "old"
                && new_password == "newpw"
    )));

    crate::game_loop::net::handle_login_link_event(
        &mut world,
        network::loginlink::LoginLinkEvent::ChangePasswordResponse {
            character: "P41101".into(),
            message: "You have successfully changed your password!".into(),
        },
    );
    assert!(
        texts(&drain(&mut me))
            .contains(&"You have successfully changed your password!".to_string())
    );
}

/// The three login-link packets, byte for byte as Java writes them.
#[test]
fn the_login_link_packets_are_javas() {
    use network::loginlink::packets;
    let mut w = PacketWriter::new();
    w.write_u8(0x0A);
    w.write_string("acct");
    w.write_string("1.2.3.4");
    w.write_i64(42);
    w.write_u8(0);
    assert_eq!(packets::temp_ban("acct", "1.2.3.4", 42), w.into_bytes());

    let mut w = PacketWriter::new();
    w.write_u8(0x09);
    w.write_string("acct");
    w.write_string("SATempBan");
    w.write_u8(1);
    w.write_string("x");
    assert_eq!(
        packets::send_mail("acct", "SATempBan", &["x".into()]),
        w.into_bytes()
    );

    let mut w = PacketWriter::new();
    w.write_u8(0x0B);
    for s in ["acct", "Char", "old", "new"] {
        w.write_string(s);
    }
    assert_eq!(
        packets::change_password("acct", "Char", "old", "new"),
        w.into_bytes()
    );
}

/// A `CharacterSelect` (or a `RequestEx2ndPasswordCheck`) before the PIN rows
/// are in opens the window once they arrive, as Java's synchronous read
/// opens it at once.
#[test]
fn the_pin_window_waits_for_the_rows() {
    let (mut world, ..) = admin_world();
    world.cfg.secondary_auth.enabled = true;
    let mut rx = lobby(&mut world);

    select_slot_0(&mut world);
    secondary_auth::handle_check(&mut world, 9);
    assert!(drain(&mut rx).is_empty(), "nothing to show yet");
    secondary_auth::on_loaded(&mut world, 9, Some("hash".into()), None);
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_check(1)],
        "one PROMPT window"
    );
    assert!(world.secondary_auth_waiting.is_empty());
    assert!(matches!(
        world.clients.get(&9),
        Some(ClientSession::InLobby(_))
    ));
}
