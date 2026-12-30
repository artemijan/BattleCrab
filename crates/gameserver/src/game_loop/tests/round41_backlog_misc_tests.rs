//! Round 41 backlog, "misc" slice: character creation, inventory grid slots,
//! `//quest_info`'s listener order and the login link.
//! Deterministic: no roll, the clock pinned where it is read.

use super::*;
use crate::game_loop::client::secondary_auth;
use commons::network::PacketReader;
use data::model::inventory::OpenSlots;

const ME: i32 = 41_101;

fn lobby(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let (out, rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out, "acct", vec![dummy_char(ME, "Lobbyist")]);
    world.clients.insert(9, ClientSession::InLobby(s));
    rx
}

// --- 1: CharacterCreate and the fake players -------------------------------------

/// `FakePlayerData.getProperName(_name) != null`: a fake player's name, any
/// case, is INCORRECT_NAME at creation and NAME_ALREADY_EXISTS at the probe.
/// Only a kept `<fakePlayer>` template (`EnableFakePlayers` on) names one.
#[test]
fn a_fake_players_name_is_refused() {
    use network::server_packets::char_create_fail as fail;
    let (mut world, ..) = combat_test_world();
    let create = |world: &mut World, name: &str| {
        let mut rx = lobby(world);
        crate::game_loop::client::lobby::create::handle_character_create(
            world,
            9,
            &character_create_body(name, 0),
        );
        drain(&mut rx)
    };
    let probe = |world: &mut World, name: &str| {
        let mut rx = lobby(world);
        let mut w = PacketWriter::new();
        w.write_string(name);
        crate::game_loop::client::lobby::create::handle_request_character_name_creatable(
            world,
            9,
            &w.into_bytes(),
        );
        drain(&mut rx)
    };
    assert!(
        create(&mut world, "Evi").is_empty(),
        "no fake players: on to the DB"
    );
    assert!(probe(&mut world, "Evi").is_empty());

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

// --- 2: Item._locData and RequestSaveInventoryOrder ----------------------------

const ITEM_LIST: u8 = 0x11;
const SWORD: i32 = 2551;

/// The T1 byte of each `ItemList` phase-2 row, in row order.
fn item_list_t1s(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<u8> {
    crate::game_loop::items::handle_request_item_list(world, 1);
    let out = drain(rx);
    let list = out
        .iter()
        .filter(|p| p[0] == ITEM_LIST)
        .nth(1)
        .expect("ItemList phase 2");
    let mut r = PacketReader::new(&list[1..]);
    r.read_bytes(1 + 4);
    let n = r.read_i32().unwrap();
    (0..n)
        .map(|_| {
            r.read_bytes(1 + 4 + 4);
            let t1 = r.read_u8().unwrap();
            r.read_bytes(43 - 10);
            t1
        })
        .collect()
}

/// `RequestSaveInventoryOrder` sets each bag item's `_locData`, which every
/// later item row carries as T1 and the flush stores in `loc_data`; a worn
/// item is skipped. Equipping makes it the paperdoll slot, and taking the
/// item off resets it to 0 (`setItemLocation(getBaseLocation())`).
#[test]
fn the_saved_grid_slot_is_the_rows_t1() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, ME, 0);
    inventory::add_inventory_item(&mut world, ME, 57, 1000).unwrap();
    inventory::add_inventory_item(&mut world, ME, SWORD, 1).unwrap();
    drain(&mut rx);
    let adena = item_oid(&world, ME, 57);
    let sword = item_oid(&world, ME, SWORD);
    assert_eq!(item_list_t1s(&mut world, &mut rx), vec![0, 0]);

    let mut w = PacketWriter::new();
    w.write_i32(2);
    for (oid, slot) in [(adena, 12), (sword, 7)] {
        w.write_i32(oid);
        w.write_i32(slot);
    }
    crate::game_loop::items::handle_request_save_inventory_order(&mut world, 1, &w.into_bytes());
    assert_eq!(
        item_list_t1s(&mut world, &mut rx),
        vec![12, 7],
        "the list keeps its order"
    );
    let rows = world
        .objects
        .get_component::<Inventory>(&ME)
        .unwrap()
        .to_rows();
    let stored = |oid: i32| rows.iter().find(|r| r.object_id == oid).unwrap().loc_data;
    assert_eq!((stored(adena), stored(sword)), (12, 7));

    let catalog = world.data.item_data.clone();
    let inv = world.objects.get_component_mut::<Inventory>(&ME).unwrap();
    inv.equip_item(&catalog, sword, OpenSlots::BEFORE_ENTER_WORLD);
    let worn = inv.paperdoll_slot_of(sword).expect("worn") as i32;
    assert_eq!(inv.by_object_id(sword).unwrap().loc_data, worn);
    // A worn item is not the grid's: the order packet leaves it alone.
    inv.unequip_item(sword);
    assert_eq!(inv.by_object_id(sword).unwrap().loc_data, 0, "back at 0");
}

// --- 3: //quest_info's listener order ------------------------------------------

fn gm_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut gm = ingame_player_access(&mut world, 1, ME, 100);
    drain(&mut gm);
    (world, gm)
}

/// Java prints the listener types in registration order: `Ruine` registers
/// its start NPC, then the first-talk one, then the talk one.
#[test]
fn quest_info_lists_the_types_in_registration_order() {
    let (mut world, mut gm) = gm_world();
    on_packet(&mut world, 1, build_admin("quest_info Ruine"));
    let page = drain(&mut gm)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the page");
    assert!(
        page.contains("3: ON_NPC_QUEST_START, ON_NPC_FIRST_TALK, ON_NPC_TALK"),
        "{page}"
    );
    // A script whose order is the fixed one is not in the table.
    assert_eq!(
        crate::game_loop::quests::java_listener_order(
            "quests/Q00903_TheCallOfAntharas",
            "Q00903_TheCallOfAntharas"
        ),
        None
    );
    // An annotation listener comes first (`initializeAnnotationListeners`
    // runs in `Quest`'s constructor, ahead of the subclass body).
    assert_eq!(
        crate::game_loop::quests::java_listener_order("ai/areas/CrumaTower", "CrumaTower"),
        Some(
            &[
                "ON_CREATURE_DAMAGE_RECEIVED",
                "ON_NPC_SPAWN",
                "ON_ATTACKABLE_ATTACK"
            ][..]
        )
    );
}

// --- 4: the login link: SecondaryAuth and ChangePassword -------------------------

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

/// With `SecondaryAuth.xml` on, `CharacterSelect` opens the PIN window
/// instead of selecting: NEW without a stored PIN. A forbidden or short PIN
/// is a WRONG_PATTERN ack; a good one is stored hashed and acked. A wrong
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
    secondary_auth::handle_check(&mut world, 9);
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_check(2)]
    );
    assert!(!secondary_auth::gate_character_select(&mut world, 9));
}

/// The `maxAttempts`-th wrong PIN bans the account and the IP at the login
/// server for `banTime` minutes, sends the `SATempBan` mail, and closes the
/// client with PASSWORD_BAN.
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
    secondary_auth::handle_check(&mut world, 9);
    assert_eq!(
        drain(&mut rx),
        vec![server_packets::ex_2nd_password_check(2)]
    );
    assert!(!secondary_auth::gate_character_select(&mut world, 9));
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
