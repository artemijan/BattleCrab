use super::*;
use crate::game_loop::client::flood;
use data::config::flood_protector::FloodAction;
use data::model::punishment::{PunishmentAffect, PunishmentType};
use network::client_packets::ex_opcodes as exop;

/// In ticks: 6000 is 10 minutes, so both packets land in one window however
/// slowly the test runs.
const LONG_WINDOW: &str = "FloodProtectorPlayerActionInterval = 6000\n";

const FOLK: i32 = 9001;

fn by_a_folk(config: &str) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, config);
    let mut rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    add_test_npc(&mut world, FOLK, 70001, "Folk", 10, 20, 0, 0);
    drain(&mut rx);
    (world, rx)
}

#[test]
fn a_second_action_inside_the_window_is_dropped() {
    let (mut world, mut rx) = by_a_folk(LONG_WINDOW);

    send(&mut world, 1, cop::ACTION, action_body(FOLK, 0));
    assert!(
        !drain(&mut rx).is_empty(),
        "the first click is answered (target selected)"
    );

    send(&mut world, 1, cop::ACTION, action_body(FOLK, 0));
    assert!(
        drain(&mut rx).is_empty(),
        "the second click inside the interval is dropped by the flood gate"
    );
}

#[test]
fn a_gm_is_exempt_from_the_gate() {
    let (mut world, ..) = admin_world();
    set_flood_config(&mut world, LONG_WINDOW);
    let mut rx = ingame_player_access(&mut world, 1, 5002, 100);
    add_test_npc(&mut world, 9002, 70002, "Folk", 10, 20, 0, 0);
    drain(&mut rx);

    for i in 0..3 {
        send(&mut world, 1, cop::ACTION, action_body(9002, 0));
        assert!(
            !drain(&mut rx).is_empty(),
            "GM click {i} answered — no flood limit applies"
        );
    }
}

#[test]
fn flooding_one_slot_does_not_gate_another() {
    let (mut world, mut rx) = by_a_folk(
        "FloodProtectorPlayerActionInterval = 6000\nFloodProtectorTransactionInterval = 6000\n",
    );

    send(&mut world, 1, cop::ACTION, action_body(FOLK, 0));
    send(&mut world, 1, cop::ACTION, action_body(FOLK, 0));
    drain(&mut rx);

    assert_eq!(
        flood::action_for_opcode(cop::REQUEST_HENNA_EQUIP),
        Some(FloodAction::Transaction)
    );
    assert!(
        flood::gate(&mut world, 1, FloodAction::Transaction),
        "the Transaction window is untouched by the PlayerAction flood"
    );
    assert!(
        !flood::gate(&mut world, 1, FloodAction::Transaction),
        "…but it is a real window: the second request inside it is refused"
    );
}

#[test]
fn the_kick_punishment_drops_the_session() {
    let (mut world, _rx) = by_a_folk(
        "FloodProtectorPlayerActionInterval = 6000\n\
         FloodProtectorPlayerActionPunishmentLimit = 2\n\
         FloodProtectorPlayerActionPunishmentType = kick\n",
    );

    let click = |world: &mut World| {
        send(world, 1, cop::ACTION, action_body(FOLK, 0));
    };
    click(&mut world);
    click(&mut world);
    assert!(
        world.clients.contains_key(&1),
        "under the limit, the client stays connected"
    );
    click(&mut world);
    assert!(
        !world.clients.contains_key(&1),
        "reaching the punishment limit kicks the client"
    );
}

#[test]
fn the_ban_punishment_records_an_account_ban() {
    let (mut world, _rx) = by_a_folk(
        "FloodProtectorPlayerActionInterval = 6000\n\
         FloodProtectorPlayerActionPunishmentLimit = 1\n\
         FloodProtectorPlayerActionPunishmentType = ban\n\
         FloodProtectorPlayerActionPunishmentTime = 5\n",
    );

    let click = [vec![cop::ACTION], action_body(FOLK, 0)].concat();
    on_packet(&mut world, 1, &click.clone());
    let before = commons::util::now_millis();
    on_packet(&mut world, 1, &click);
    let after = commons::util::now_millis();

    let ban = world
        .punishments
        .get("bob", PunishmentAffect::Account, PunishmentType::Ban)
        .expect("the flooding account is banned");
    let five_minutes = 5 * 60_000;
    assert!(
        (before + five_minutes..=after + five_minutes).contains(&ban.expiration),
        "for five minutes"
    );
}

#[test]
fn the_jail_punishment_jails_the_character() {
    let (mut world, _rx) = by_a_folk(
        "FloodProtectorPlayerActionInterval = 6000\n\
         FloodProtectorPlayerActionPunishmentLimit = 1\n\
         FloodProtectorPlayerActionPunishmentType = jail\n",
    );
    let jailed = |world: &World| world.player(5001).jailed;

    let click = [vec![cop::ACTION], action_body(FOLK, 0)].concat();
    on_packet(&mut world, 1, &click.clone());
    assert!(!jailed(&world), "one click is no flood");
    on_packet(&mut world, 1, &click);
    assert!(jailed(&world));
    assert!(world.clients.contains_key(&1), "still connected");
    let task = world
        .punishments
        .get("5001", PunishmentAffect::Character, PunishmentType::Jail)
        .expect("jailed by character id");
    assert_eq!(task.expiration, 0, "forever");
}

#[test]
fn the_ex_packet_path_is_gated_by_sub_opcode() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    let mut rx = ingame_player(&mut world, 1, 5006, 0, 0, 0);
    let body = [&1i32.to_le_bytes()[..], &100i64.to_le_bytes()[..]].concat();
    let mut refused = |world: &mut World| {
        drain(&mut rx);
        send_ex(world, 1, exop::REQUEST_BID_ITEM_AUCTION, &body);
        texts(&drain(&mut rx)).contains(&"You are bidding too fast.".to_string())
    };

    assert!(!refused(&mut world), "the first bid reaches its handler");
    assert!(refused(&mut world), "the second inside the window does not");
    assert!(
        !flood::gate(&mut world, 1, FloodAction::Transaction),
        "the slot is the shared Transaction one"
    );
    world.tick += 6000;
    assert!(!refused(&mut world), "an interval later one passes again");
}

#[test]
fn the_flood_budget_survives_a_state_transition() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorCharacterSelectInterval = 6000\n");
    let _rx = ingame_player(&mut world, 1, 5007, 0, 0, 0);

    assert!(flood::gate(&mut world, 1, FloodAction::CharacterSelect));
    assert!(!flood::gate(&mut world, 1, FloodAction::CharacterSelect));

    let ClientSession::InGame(session) = world.clients.remove(&1).unwrap() else {
        panic!("in-game session expected");
    };
    world.clients.insert(
        1,
        ClientSession::Authenticated(session.into_authenticated()),
    );

    assert!(
        !flood::gate(&mut world, 1, FloodAction::CharacterSelect),
        "the window carried across the transition — a relog cannot reset it"
    );
}

#[test]
fn a_macro_of_chat_lines_passes_and_a_flood_does_not() {
    use data::enums::ChatType::{General, Shout};
    let (mut world, ..) = test_world();
    set_flood_config(
        &mut world,
        "FloodProtectorChatInterval = 7\nFloodProtectorChatBurst = 4\n",
    );
    let mut speaker = ingame_player(&mut world, 1, 5010, 0, 0, 0);
    let mut listener = ingame_player(&mut world, 2, 5011, 0, 0, 0);
    let mut say = |world: &mut World, ty: data::enums::ChatType, lines: usize| {
        drain(&mut speaker);
        drain(&mut listener);
        for _ in 0..lines {
            let line = say2_body("hello", ty.client_id(), None);
            send(world, 1, cop::SAY2, line);
        }
        let heard = drain(&mut listener)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::SAY2)
            .count();
        let refused = ids_after_opcode(
            &drain(&mut speaker),
            server_packets::opcodes::SYSTEM_MESSAGE,
        )
        .iter()
        .filter(|&&id| id == server_packets::sm_ids::S1_2)
        .count();
        (heard, refused)
    };

    assert_eq!(say(&mut world, General, 4), (4, 0), "a macro passes");
    assert_eq!(say(&mut world, General, 20), (0, 20), "the flood does not");
    assert_eq!(say(&mut world, Shout, 1), (0, 1), "nor on another channel");
    world.tick += 6;
    assert_eq!(say(&mut world, General, 1), (0, 1), "a tick too early");
    world.tick += 1;
    assert_eq!(say(&mut world, General, 2), (1, 1), "one line per interval");
}

#[test]
fn a_flood_of_clan_searches_is_cut_off() {
    let (mut world, ..) = test_world();
    set_flood_config(
        &mut world,
        "FloodProtectorClanSearchInterval = 7\nFloodProtectorClanSearchBurst = 3\n",
    );
    let mut rx = ingame_player(&mut world, 1, 5012, 0, 0, 0);
    let mut w = PacketWriter::new();
    w.write_u8(cop::EX_PACKET);
    w.write_i16(exop::REQUEST_PLEDGE_DRAFT_LIST_SEARCH.cast_signed());
    w.write_i32(0);
    w.write_i32(107);
    w.write_i32(0);
    w.write_string("");
    w.write_i32(3);
    w.write_i32(1);
    let search = w.into_bytes();
    let mut answered = |world: &mut World| {
        drain(&mut rx);
        for _ in 0..50 {
            on_packet(world, 1, &search.clone());
        }
        drain(&mut rx).iter().filter(|p| is_ex(p, 0x0146)).count()
    };

    assert_eq!(answered(&mut world), 3);
    world.tick += 6;
    assert_eq!(answered(&mut world), 0, "a tick too early");
    world.tick += 1;
    assert_eq!(answered(&mut world), 1);
}
