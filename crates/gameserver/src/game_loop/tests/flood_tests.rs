//! `FloodProtector.ini` end-to-end: the dispatch gate, the GM bypass and the
//! punishment arms, driven through `on_packet` rather than the counter's own
//! API — the counter is unit-tested in `game_loop::client::flood`, what these pin is
//! that it is actually *wired* to every packet Java protects.

use super::*;
use crate::game_loop::client::flood;
use commons::config::PropertiesParser;
use data::config::flood_protector::{FloodAction, FloodProtectorsConfig};
use data::model::punishment::{PunishmentAffect, PunishmentType};
use network::client_packets::ex_opcodes as exop;

/// Overwrite the world's flood config from an ini body, so a test sets exactly
/// the keys it cares about and inherits Java's code defaults for the rest.
pub(crate) fn set_flood_config(world: &mut World, ini: &str) {
    world.cfg.flood_protector = FloodProtectorsConfig::from_parser(
        &PropertiesParser::from_content("FloodProtector.ini", ini),
    );
}

/// A long interval makes the window deterministic regardless of how fast the
/// test runs: 6000 ticks = 10 minutes, so both packets land inside it.
const LONG_WINDOW: &str = "FloodProtectorPlayerActionInterval = 6000\n";

/// The gate is reached from `on_packet`: two `Action` clicks inside one
/// interval, and only the first is answered.
#[test]
fn a_second_action_inside_the_window_is_dropped() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, LONG_WINDOW);
    let mut rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    add_test_npc(&mut world, 9001, 70001, "Folk", 10, 20, 0, 0);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::ACTION], action_body(9001, 0)].concat(),
    );
    assert!(
        !drain(&mut rx).is_empty(),
        "the first click is answered (target selected)"
    );

    on_packet(
        &mut world,
        1,
        [vec![cop::ACTION], action_body(9001, 0)].concat(),
    );
    assert!(
        drain(&mut rx).is_empty(),
        "the second click inside the interval is dropped by the flood gate"
    );
}

/// Java's `isGM()` escape hatch — a GM is never rate-limited.
#[test]
fn a_gm_is_exempt_from_the_gate() {
    let (mut world, ..) = admin_world();
    set_flood_config(&mut world, LONG_WINDOW);
    let mut rx = ingame_player_access(&mut world, 1, 5002, 100);
    add_test_npc(&mut world, 9002, 70002, "Folk", 10, 20, 0, 0);
    drain(&mut rx);

    for i in 0..3 {
        on_packet(
            &mut world,
            1,
            [vec![cop::ACTION], action_body(9002, 0)].concat(),
        );
        assert!(
            !drain(&mut rx).is_empty(),
            "GM click {i} answered — no flood limit applies"
        );
    }
}

/// Slots are independent end-to-end, not just in the counter: flooding
/// `PlayerAction` must not spend the `Transaction` budget.
#[test]
fn flooding_one_slot_does_not_gate_another() {
    let (mut world, ..) = test_world();
    set_flood_config(
        &mut world,
        "FloodProtectorPlayerActionInterval = 6000\nFloodProtectorTransactionInterval = 6000\n",
    );
    let mut rx = ingame_player(&mut world, 1, 5003, 0, 0, 0);
    add_test_npc(&mut world, 9003, 70003, "Folk", 10, 20, 0, 0);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::ACTION], action_body(9003, 0)].concat(),
    );
    on_packet(
        &mut world,
        1,
        [vec![cop::ACTION], action_body(9003, 0)].concat(),
    );
    drain(&mut rx);

    // A Transaction-slot packet still gets through on its own fresh window,
    // and that window is live — the *second* one is refused, which is what
    // separates "independent slot" from "gate not running at all".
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

/// `PunishmentType = kick` closes the connection once `PunishmentLimit`
/// refusals pile up inside one interval (Java `kickPlayer`).
#[test]
fn the_kick_punishment_drops_the_session() {
    let (mut world, ..) = test_world();
    set_flood_config(
        &mut world,
        "FloodProtectorPlayerActionInterval = 6000\n\
         FloodProtectorPlayerActionPunishmentLimit = 2\n\
         FloodProtectorPlayerActionPunishmentType = kick\n",
    );
    let mut rx = ingame_player(&mut world, 1, 5004, 0, 0, 0);
    add_test_npc(&mut world, 9004, 70004, "Folk", 10, 20, 0, 0);
    drain(&mut rx);

    let click = |world: &mut World| {
        on_packet(world, 1, [vec![cop::ACTION], action_body(9004, 0)].concat());
    };
    click(&mut world); // allowed
    click(&mut world); // refusal 1
    assert!(
        world.clients.contains_key(&1),
        "under the limit, the client stays connected"
    );
    click(&mut world); // refusal 2 == limit
    assert!(
        !world.clients.contains_key(&1),
        "reaching the punishment limit kicks the client"
    );
}

/// `PunishmentType = ban` records an ACCOUNT/BAN punishment for the flooding
/// account (Java `banAccount`), for `PunishmentTime` minutes.
#[test]
fn the_ban_punishment_records_an_account_ban() {
    let (mut world, ..) = test_world();
    set_flood_config(
        &mut world,
        "FloodProtectorPlayerActionInterval = 6000\n\
         FloodProtectorPlayerActionPunishmentLimit = 1\n\
         FloodProtectorPlayerActionPunishmentType = ban\n\
         FloodProtectorPlayerActionPunishmentTime = 5\n",
    );
    let mut rx = ingame_player(&mut world, 1, 5005, 0, 0, 0);
    add_test_npc(&mut world, 9005, 70005, "Folk", 10, 20, 0, 0);
    drain(&mut rx);

    let click = [vec![cop::ACTION], action_body(9005, 0)].concat();
    on_packet(&mut world, 1, click.clone());
    let before = commons::util::now_millis();
    on_packet(&mut world, 1, click);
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

/// `PunishmentType = jail` jails the character, not the account (Java
/// `jailChar`), and leaves them connected. No time set means forever.
#[test]
fn the_jail_punishment_jails_the_character() {
    let (mut world, ..) = test_world();
    set_flood_config(
        &mut world,
        "FloodProtectorPlayerActionInterval = 6000\n\
         FloodProtectorPlayerActionPunishmentLimit = 1\n\
         FloodProtectorPlayerActionPunishmentType = jail\n",
    );
    let _rx = ingame_player(&mut world, 1, 5008, 0, 0, 0);
    add_test_npc(&mut world, 9008, 70008, "Folk", 10, 20, 0, 0);
    let jailed = |world: &World| world.objects.get_component::<Player>(&5008).unwrap().jailed;

    let click = [vec![cop::ACTION], action_body(9008, 0)].concat();
    on_packet(&mut world, 1, click.clone());
    assert!(!jailed(&world), "one click is no flood");
    on_packet(&mut world, 1, click);
    assert!(jailed(&world));
    assert!(world.clients.contains_key(&1), "still connected");
    let task = world
        .punishments
        .get("5008", PunishmentAffect::Character, PunishmentType::Jail)
        .expect("jailed by character id");
    assert_eq!(task.expiration, 0, "forever");
}

/// The extended (`0xD0`) path is gated too: the sub-opcode decides the slot,
/// and a refused bid is told so.
#[test]
fn the_ex_packet_path_is_gated_by_sub_opcode() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    let mut rx = ingame_player(&mut world, 1, 5006, 0, 0, 0);
    // instance id, bid
    let body = [&1i32.to_le_bytes()[..], &100i64.to_le_bytes()[..]].concat();
    let mut refused = |world: &mut World| {
        drain(&mut rx);
        on_packet(world, 1, ex_packet(exop::REQUEST_BID_ITEM_AUCTION, &body));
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

/// The shipped `dist/game/config/FloodProtector.ini`, end to end: a legitimate
/// sequence *is* throttled under the real values, and the window really does
/// reopen. This is the case the (deliberately protector-less) game-loop
/// fixtures no longer cover, so it is pinned here against the actual file.
#[test]
fn the_dist_config_throttles_a_burst_and_then_reopens() {
    let (mut world, ..) = test_world();
    world.cfg.flood_protector = FloodProtectorsConfig::load_from(data::DIST_GAME);
    assert_eq!(
        world
            .cfg
            .flood_protector
            .get(FloodAction::Transaction)
            .interval,
        10,
        "the shipped Transaction window is 10 ticks = 1 s"
    );
    let _rx = ingame_player(&mut world, 1, 5009, 0, 0, 0);

    assert!(flood::gate(&mut world, 1, FloodAction::Transaction));
    assert!(
        !flood::gate(&mut world, 1, FloodAction::Transaction),
        "a second transaction in the same second is refused"
    );

    // One second later (the game loop's own 100 ms tick), it is allowed again.
    world.tick += 10;
    assert!(
        flood::gate(&mut world, 1, FloodAction::Transaction),
        "the window reopens after the configured interval"
    );

    // …and `UseItem` ships disabled ("to match retail"), so it never refuses.
    for _ in 0..20 {
        assert!(
            flood::gate(&mut world, 1, FloodAction::UseItem),
            "UseItem ships at interval 0 and must stay unlimited"
        );
    }
}

/// The protectors hang off the connection, not the player: Java keeps them on
/// `GameClient`, so bouncing to character select and back must not hand the
/// client a fresh budget.
#[test]
fn the_flood_budget_survives_a_state_transition() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorCharacterSelectInterval = 6000\n");
    let _rx = ingame_player(&mut world, 1, 5007, 0, 0, 0);

    assert!(flood::gate(&mut world, 1, FloodAction::CharacterSelect));
    assert!(!flood::gate(&mut world, 1, FloodAction::CharacterSelect));

    // InGame → Authenticated, the `RequestRestart` path.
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

/// The shipped limits on chat: a twelve-line macro reaches everyone, the flood
/// behind it does not and its sender is told, and an interval later the next
/// line passes. Every channel draws on the same budget.
#[test]
fn a_macro_of_chat_lines_passes_and_a_flood_does_not() {
    let (mut world, ..) = test_world();
    world.cfg.flood_protector = FloodProtectorsConfig::load_from(data::DIST_GAME);
    let mut speaker = ingame_player(&mut world, 1, 5010, 0, 0, 0);
    let mut listener = ingame_player(&mut world, 2, 5011, 0, 0, 0);
    let mut say = |world: &mut World, ty: data::enums::ChatType, lines: usize| {
        drain(&mut speaker);
        drain(&mut listener);
        for _ in 0..lines {
            let line = say2_body("hello", ty.client_id(), None);
            on_packet(world, 1, [vec![cop::SAY2], line].concat());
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

    use data::enums::ChatType::{General, Shout};
    assert_eq!(say(&mut world, General, 12), (12, 0), "a macro passes");
    assert_eq!(say(&mut world, General, 50), (0, 50), "the flood does not");
    assert_eq!(say(&mut world, Shout, 1), (0, 1), "nor on another channel");
    world.tick += 5;
    assert_eq!(say(&mut world, General, 2), (1, 1), "one line per interval");
}

/// The shipped limits on the clan entry board: ten searches at once, then one
/// per interval.
#[test]
fn a_flood_of_clan_searches_is_cut_off() {
    let (mut world, ..) = test_world();
    world.cfg.flood_protector = FloodProtectorsConfig::load_from(data::DIST_GAME);
    let mut rx = ingame_player(&mut world, 1, 5012, 0, 0, 0);
    let mut w = PacketWriter::new();
    w.write_u8(cop::EX_PACKET);
    w.write_i16(exop::REQUEST_PLEDGE_DRAFT_LIST_SEARCH as i16);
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
            on_packet(world, 1, search.clone());
        }
        drain(&mut rx).iter().filter(|p| is_ex(p, 0x0146)).count()
    };

    assert_eq!(answered(&mut world), 10);
    world.tick += 5;
    assert_eq!(answered(&mut world), 1);
}
