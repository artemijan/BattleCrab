use super::mail_tests::send_post_body;
use super::*;
use crate::game_loop::social::chat;
use crate::game_loop::social::chat::block_list;
use data::enums::ChatType;
use data::model::components::player::AdminFlags;
use db::DbCommand;
use network::server_packets::{opcodes, sm_ids};

const BLOCK: i32 = 0;
const UNBLOCK: i32 = 1;
const BLOCKLIST: i32 = 2;
const ALLBLOCK: i32 = 3;
const ALLUNBLOCK: i32 = 4;

fn block_body(kind: i32, name: Option<&str>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(kind);
    if let Some(n) = name {
        w.write_string(n);
    }
    w.into_bytes()
}

fn two_players(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a = ingame_player(world, 1, 2001, 0, 0, 0);
    let b = ingame_player(world, 2, 2002, 0, 0, 0);
    for oid in [2001, 2002] {
        world.player_mut(oid).level = 40;
        world
            .objects
            .add_components(&oid, model::components::player::PlayerVariables::default());
        world.char_ids_by_name.insert(format!("p{oid}"), oid);
    }
    (a, b)
}

#[test]
fn blocking_adds_one_row_notifies_both_and_is_not_mutual() {
    let (mut world, _tx, mut db_rx, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);
    drain(&mut rx_a);
    drain(&mut rx_b);
    drain_db(&mut db_rx);

    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2002")));

    assert!(
        block_list::is_blocked(&world, 2001, 2002),
        "2001 now ignores 2002"
    );
    assert!(
        !block_list::is_blocked(&world, 2002, 2001),
        "blocking is one-directional — 2002's own list is untouched"
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_IGNORE_LIST]
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_b), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST],
        "the blocked player is told, if online"
    );

    let cmds = drain_db(&mut db_rx);
    assert_eq!(
        cmds.iter()
            .filter(|c| matches!(
                c,
                DbCommand::InsertBlock {
                    owner: 2001,
                    target: 2002
                }
            ))
            .count(),
        1,
        "exactly one row, owner→target"
    );

    block_list::handle_request_block(&mut world, 1, &block_body(UNBLOCK, Some("P2002")));
    assert!(!block_list::is_blocked(&world, 2001, 2002));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::S1_HAS_BEEN_REMOVED_FROM_YOUR_IGNORE_LIST]
    );
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(
        c,
        DbCommand::DeleteBlock {
            owner: 2001,
            target: 2002
        }
    )));
}

#[test]
fn block_and_unblock_refuse_the_same_names() {
    for kind in [BLOCK, UNBLOCK] {
        let (mut world, ..) = test_world();
        let (mut rx_a, _rx_b) = two_players(&mut world);
        let mut answers = |world: &mut World, name: &str| {
            drain(&mut rx_a);
            block_list::handle_request_block(world, 1, &block_body(kind, Some(name)));
            drain(&mut rx_a)
        };

        // An unknown name is deliberately indistinguishable from a hidden
        // character.
        assert_eq!(
            ids_after_opcode(&answers(&mut world, "Nobody"), opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::YOU_HAVE_FAILED_TO_REGISTER_THE_USER_TO_YOUR_IGNORE_LIST],
            "kind {kind}"
        );

        assert!(answers(&mut world, "P2001").is_empty(), "kind {kind}: self");
        assert!(!block_list::is_blocked(&world, 2001, 2001));

        // `for_test` data has no GM access levels, so the real table is loaded
        // or this case tests an ordinary player.
        world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
        world.player_mut(2002).access_level = world.data.admin.highest_level();
        assert!(
            world.player(2002).is_gm(&world.data),
            "fixture check: the target really is a GM"
        );
        assert_eq!(
            ids_after_opcode(&answers(&mut world, "P2002"), opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::YOU_MAY_NOT_IMPOSE_A_BLOCK_ON_A_GM],
            "kind {kind}"
        );
        assert!(!block_list::is_blocked(&world, 2001, 2002));
        world.player_mut(2002).access_level = 0;

        if kind == UNBLOCK {
            assert_eq!(
                ids_after_opcode(&answers(&mut world, "P2002"), opcodes::SYSTEM_MESSAGE),
                vec![sm_ids::THAT_IS_AN_INCORRECT_TARGET]
            );
        }
    }
}

#[test]
fn all_block_blocks_everyone_without_touching_the_list() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    drain(&mut rx_a);
    assert!(!block_list::is_in_block_list_by_id(&world, 2001, 2002));

    for (kind, on, sm) in [
        (ALLBLOCK, true, sm_ids::MESSAGE_REFUSAL_MODE),
        (ALLUNBLOCK, false, sm_ids::MESSAGE_ACCEPTANCE_MODE),
    ] {
        block_list::handle_request_block(&mut world, 1, &block_body(kind, None));

        let pkts = drain(&mut rx_a);
        assert_eq!(ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE), vec![sm]);
        let at = |opcode: u8| pkts.iter().position(|p| p[0] == opcode);
        let sm_at = at(opcodes::SYSTEM_MESSAGE).expect("system message");
        let etc_at = at(0xF9).expect("EtcStatusUpdate");
        assert!(sm_at < etc_at, "message first, then the icon refresh");
        let icon = etc_status_mask(&pkts).map(|m| m & 1);
        assert_eq!(icon, Some(u8::from(on)), "the icon, on = {on}");

        let flags = world.comp::<AdminFlags>(2001);
        assert_eq!(flags.message_refusal, on);
        assert!(!flags.silence, "not the GM's silence mode");
        assert_eq!(
            block_list::is_blocked(&world, 2001, 2002),
            on,
            "a player who is not on the list, on = {on}"
        );
        assert_eq!(block_list::is_in_block_list_by_id(&world, 2001, 2002), on);
        assert!(
            !block_list::is_in_block_list(&world, 2001, 2002),
            "the stored list stays empty"
        );
    }
}

#[track_caller]
fn listed_names(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<String> {
    block_list::handle_request_block(world, 1, &block_body(BLOCKLIST, None));
    let pkts = drain(rx);
    let mut r = commons::network::PacketReader::new(&packet_of(&pkts, opcodes::BLOCK_LIST)[1..]);
    let count = r.read_i32().unwrap();
    let entry = |_| {
        let name = r.read_string().unwrap();
        assert_eq!(r.read_string().unwrap(), "", "the empty memo slot");
        name
    };
    (0..count).map(entry).collect()
}

#[test]
fn the_block_list_request_answers_with_names() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    let _c = ingame_player(&mut world, 3, 2003, 0, 0, 0);
    world.char_ids_by_name.insert("p2003".into(), 2003);

    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2003")));
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2002")));
    drain(&mut rx_a);

    // Sorted by object id, not insertion order.
    assert_eq!(
        listed_names(&mut world, &mut rx_a),
        ["P2002", "P2003"],
        "two entries"
    );
}

#[test]
fn a_block_filters_every_broadcast_channel() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);

    block_list::handle_request_block(&mut world, 2, &block_body(BLOCK, Some("P2001")));

    for ty in [
        ChatType::General,
        ChatType::Shout,
        ChatType::Trade,
        ChatType::World,
    ] {
        drain(&mut rx_a);
        drain(&mut rx_b);
        chat::handle_say2(&mut world, 1, &say2_body("hi", ty.client_id(), None));
        assert!(
            !drain(&mut rx_b).iter().any(|p| p[0] == opcodes::SAY2),
            "{ty:?} must not reach a listener who blocked the speaker"
        );
    }

    // 2001 has not blocked 2002, so it still hears him on Trade but not on
    // Shout, whose in-region branch tests both lists.
    drain(&mut rx_a);
    chat::handle_say2(
        &mut world,
        2,
        &say2_body("hi", ChatType::Trade.client_id(), None),
    );
    assert!(
        drain(&mut rx_a).iter().any(|p| p[0] == opcodes::SAY2),
        "Trade checks only the listener's list, so 2001 still hears 2002"
    );

    drain(&mut rx_a);
    chat::handle_say2(
        &mut world,
        2,
        &say2_body("hi", ChatType::Shout.client_id(), None),
    );
    assert!(
        !drain(&mut rx_a).iter().any(|p| p[0] == opcodes::SAY2),
        "Shout is bidirectional — the speaker's own list suppresses it too"
    );
}

#[test]
fn a_whisper_to_a_blocker_is_refused_indistinguishably() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);
    block_list::handle_request_block(&mut world, 2, &block_body(BLOCK, Some("P2001")));
    drain(&mut rx_a);
    drain(&mut rx_b);

    chat::handle_say2(
        &mut world,
        1,
        &say2_body("psst", ChatType::Whisper.client_id(), Some("P2002")),
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE]
    );
    assert!(drain(&mut rx_b).is_empty(), "nothing delivered");
}

#[test]
fn mail_is_refused_by_an_offline_addressees_block_list() {
    let (mut world, ..) = test_world();
    world.id_pool = 0x5000_0000..0x5000_0100;
    insert_adena_template(&mut world);
    let mut rx_a = ingame_player(&mut world, 1, 2001, 0, 0, 0);
    give_item(&mut world, 2001, 0x5000_0200, 57, 1_000);
    world.char_ids_by_name.insert("p2002".into(), 2002);
    world.block_lists.entry(2002).or_default().insert(2001);
    drain(&mut rx_a);

    let body = send_post_body("P2002", false, "hi", "there", &[], 0);
    let mail = ex_packet(cp::ex_opcodes::REQUEST_SEND_POST, &body);

    on_packet(&mut world, 1, &mail.clone());
    assert!(has_sm(
        &drain(&mut rx_a),
        sm_ids::C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1
    ));
    assert!(world.mail.inbox(2002).is_empty());
    assert_eq!(count_of_item(&world, 2001, 57), 1_000, "no fee charged");

    world.block_lists.insert(2002, [2003].into_iter().collect());
    on_packet(&mut world, 1, &mail);
    assert_eq!(world.mail.inbox(2002).len(), 1);
}

#[test]
fn an_offline_blocked_character_keeps_the_stored_case_of_its_name() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    crate::game_loop::mail::on_loaded(
        &mut world,
        vec![],
        vec![],
        vec![
            ("P2001".to_string(), 2001, 0),
            ("MixedCase".to_string(), 2003, 0),
        ],
        vec![],
    );
    assert_eq!(
        crate::game_loop::mail::char_id_by_name(&world, "mixedcase"),
        Some(2003),
        "the lookup key stays lowercased"
    );
    assert_eq!(
        crate::game_loop::mail::char_name_by_id(&world, 2003),
        "MixedCase"
    );

    drain(&mut rx_a);
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("mixedcase")));
    let pkts = drain(&mut rx_a);
    let added = pkts
        .iter()
        .find(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .expect("added notice");
    assert_eq!(sm_id(added), sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_IGNORE_LIST);
    assert!(
        contains_utf16(added, "MixedCase"),
        "the notice names the character as stored"
    );

    assert_eq!(listed_names(&mut world, &mut rx_a), ["MixedCase"]);
}

#[test]
fn group_channels_skip_a_member_who_blocked_the_speaker() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);

    let mut rx_c = ingame_player(&mut world, 3, 2003, 0, 0, 0);
    let mut clan = test_clan(900, 2001);
    clan.ally_id = 77;
    clan.members = vec![clan_member_p(2001), clan_member_p(2002)];
    world.clans.insert(900, clan);
    let mut other = test_clan(901, 2003);
    other.ally_id = 77;
    other.members = vec![clan_member_p(2003)];
    world.clans.insert(901, other);
    for (oid, clan_id) in [(2001, 900), (2002, 900), (2003, 901)] {
        let p = world.player_mut(oid);
        p.clan_id = clan_id;
        p.ally_id = 77;
    }

    for rx in [&mut rx_a, &mut rx_b, &mut rx_c] {
        drain(rx);
    }
    chat::handle_say2(
        &mut world,
        1,
        &say2_body("ally", ChatType::Alliance.client_id(), None),
    );
    for (rx, who) in [
        (&mut rx_a, "speaker"),
        (&mut rx_b, "clan mate"),
        (&mut rx_c, "ally"),
    ] {
        assert!(
            drain(rx).iter().any(|p| p[0] == opcodes::SAY2),
            "alliance chat reaches the {who}"
        );
    }

    block_list::handle_request_block(&mut world, 2, &block_body(BLOCK, Some("P2001")));
    drain(&mut rx_a);
    drain(&mut rx_b);
    chat::handle_say2(
        &mut world,
        1,
        &say2_body("clan", ChatType::Clan.client_id(), None),
    );
    assert!(drain(&mut rx_a).iter().any(|p| p[0] == opcodes::SAY2));
    assert!(
        !drain(&mut rx_b).iter().any(|p| p[0] == opcodes::SAY2),
        "clan chat skips the blocker"
    );

    // Alliance chat has no block-list filter.
    chat::handle_say2(
        &mut world,
        1,
        &say2_body("ally", ChatType::Alliance.client_id(), None),
    );
    assert!(
        drain(&mut rx_b).iter().any(|p| p[0] == opcodes::SAY2),
        "alliance chat is not filtered"
    );
}

#[test]
fn alliance_chat_outside_an_alliance_is_refused() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);
    world.clans.insert(900, test_clan(900, 2001));
    world.player_mut(2001).clan_id = 900;
    drain(&mut rx_a);
    drain(&mut rx_b);

    chat::handle_say2(
        &mut world,
        1,
        &say2_body("ally", ChatType::Alliance.client_id(), None),
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_ARE_NOT_IN_AN_ALLIANCE]
    );
    commons::assert_empty!(drain(&mut rx_b));
}

/// `YOU_HAVE_BLOCKED_C1` carries the stored spelling of the name, not the typed
/// one.
#[test]
fn a_friend_invite_to_a_blocked_player_names_them_as_stored() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2002")));
    drain(&mut rx_a);

    send(
        &mut world,
        1,
        cop::REQUEST_FRIEND_INVITE,
        name_body("p2002"),
    );
    let pkts = drain(&mut rx_a);
    let sm = pkts
        .iter()
        .find(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .expect("refusal");
    assert_eq!(sm_id(sm), sm_ids::YOU_HAVE_BLOCKED_C1);
    assert!(contains_utf16(sm, "P2002"));
    assert!(!contains_utf16(sm, "p2002"));
}
