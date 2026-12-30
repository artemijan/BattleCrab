//! `model/BlockList` + `clientpackets/RequestBlock`, and the `isBlocked`
//! filter each consumer applies.

use super::*;
use crate::game_loop::social::chat;
use crate::game_loop::social::chat::block_list;
use data::enums::ChatType;
use data::model::Player;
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

/// Two players who can hear each other, both known to the offline name table
/// (Java's `CharInfoTable`, which is how `RequestBlock` resolves a name).
fn two_players(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a = ingame_player(world, 1, 2001, 0, 0, 0);
    let b = ingame_player(world, 2, 2002, 0, 0, 0);
    for oid in [2001, 2002] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .expect("player")
            .level = 40;
        world
            .objects
            .add_components(&oid, model::components::player::PlayerVariables::default());
        world.char_ids_by_name.insert(format!("p{oid}"), oid);
    }
    (a, b)
}

/// Blocking is one row in one direction, persisted, and both parties are told.
#[test]
fn blocking_adds_one_row_notifies_both_and_is_not_mutual() {
    let (mut world, _tx, mut db_rx, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);
    drain(&mut rx_a);
    drain(&mut rx_b);
    while db_rx.try_recv().is_ok() {}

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

    let mut cmds = Vec::new();
    while let Ok(c) = db_rx.try_recv() {
        cmds.push(c);
    }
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

    // Unblocking removes it and persists the delete.
    block_list::handle_request_block(&mut world, 1, &block_body(UNBLOCK, Some("P2002")));
    assert!(!block_list::is_blocked(&world, 2001, 2002));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::S1_HAS_BEEN_REMOVED_FROM_YOUR_IGNORE_LIST]
    );
    let mut cmds = Vec::new();
    while let Ok(c) = db_rx.try_recv() {
        cmds.push(c);
    }
    assert!(cmds.iter().any(|c| matches!(
        c,
        DbCommand::DeleteBlock {
            owner: 2001,
            target: 2002
        }
    )));
}

/// Java's refusal set, each with its own answer.
#[test]
fn the_block_refusals_each_have_their_own_answer() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);

    // Unknown name — deliberately indistinguishable from a hidden character.
    drain(&mut rx_a);
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("Nobody")));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_HAVE_FAILED_TO_REGISTER_THE_USER_TO_YOUR_IGNORE_LIST]
    );

    // A GM cannot be blocked. `GameData::for_test` ships `AdminData::empty()`,
    // where *no* access level is a GM — so the real table has to be loaded or
    // this case silently exercises the ordinary-player path instead.
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world
        .objects
        .get_component_mut::<Player>(&2002)
        .unwrap()
        .access_level = world.data.admin.highest_level();
    assert!(
        world
            .objects
            .get_component::<Player>(&2002)
            .unwrap()
            .is_gm(&world.data),
        "fixture check: the target really is a GM"
    );
    drain(&mut rx_a);
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2002")));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_MAY_NOT_IMPOSE_A_BLOCK_ON_A_GM]
    );
    assert!(!block_list::is_blocked(&world, 2001, 2002));
    world
        .objects
        .get_component_mut::<Player>(&2002)
        .unwrap()
        .access_level = 0;

    // Blocking yourself: Java returns with **no** message at all.
    drain(&mut rx_a);
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2001")));
    assert!(
        drain(&mut rx_a).is_empty(),
        "self-block is silently ignored"
    );
    assert!(!block_list::is_blocked(&world, 2001, 2001));

    // Unblocking someone who is not blocked answers SM 144.
    drain(&mut rx_a);
    block_list::handle_request_block(&mut world, 1, &block_body(UNBLOCK, Some("P2002")));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::THAT_IS_AN_INCORRECT_TARGET]
    );
}

/// `ALLBLOCK`/`ALLUNBLOCK` drive message-refusal mode — the `isBlockAll` half
/// of `isBlocked`, which blocks everyone while the list itself stays empty.
/// That combination is the reason `is_blocked` exists.
#[test]
fn all_block_blocks_everyone_without_touching_the_list() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    drain(&mut rx_a);

    block_list::handle_request_block(&mut world, 1, &block_body(ALLBLOCK, None));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::MESSAGE_REFUSAL_MODE]
    );
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&2001)
            .is_some_and(|f| f.message_refusal && !f.silence),
        "ALLBLOCK sets message refusal, not the GM's silence mode"
    );
    assert!(
        block_list::is_blocked(&world, 2001, 2002),
        "refusal mode blocks a player who is not on the list"
    );
    assert!(
        !block_list::is_in_block_list(&world, 2001, 2002),
        "…and the persisted list is still empty"
    );

    block_list::handle_request_block(&mut world, 1, &block_body(ALLUNBLOCK, None));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::MESSAGE_ACCEPTANCE_MODE]
    );
    assert!(!block_list::is_blocked(&world, 2001, 2002));
}

/// `BLOCKLIST` answers with the names, sorted so the window does not reshuffle.
#[test]
fn the_block_list_request_answers_with_names() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    let _c = ingame_player(&mut world, 3, 2003, 0, 0, 0);
    world.char_ids_by_name.insert("p2003".into(), 2003);

    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2003")));
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2002")));
    drain(&mut rx_a);

    block_list::handle_request_block(&mut world, 1, &block_body(BLOCKLIST, None));
    let pkts = drain(&mut rx_a);
    let p = pkts
        .iter()
        .find(|p| p[0] == opcodes::BLOCK_LIST)
        .expect("BlockListPacket");
    let mut r = commons::network::PacketReader::new(&p[1..]);
    assert_eq!(r.read_i32().unwrap(), 2, "two entries");
    // Sorted by object id: 2002 then 2003, regardless of insertion order.
    assert_eq!(r.read_string().unwrap(), "P2002");
    assert_eq!(r.read_string().unwrap(), "", "the empty memo slot");
    assert_eq!(r.read_string().unwrap(), "P2003");
}

/// The whole point of the deferral: a blocked speaker is filtered out of every
/// broadcast channel, and **Shout is bidirectional where Trade is not**.
#[test]
fn a_block_filters_every_broadcast_channel() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);

    // 2002 blocks 2001, so 2002 stops hearing 2001.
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

    // The reverse direction: 2001 has NOT blocked 2002, so 2001 still hears
    // 2002 on Trade — but not on Shout, whose in-region branch tests both
    // lists. This asymmetry is Java's, and collapsing the two would hide it.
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

/// A whisper to someone who blocked you is refused with the same message as
/// message-refusal mode, so a blocked sender cannot tell the two apart.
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

/// Mail asks through Java's static `isInBlockList(ownerId, targetId)`, which
/// must work when the addressee is offline — the case a per-player component
/// could not answer, and the reason the list is world state.
#[test]
fn mail_is_refused_by_an_offline_addressees_block_list() {
    let (mut world, ..) = test_world();
    world.id_pool = 0x5000_0000..0x5000_0100;
    insert_adena_template(&mut world);
    let mut rx_a = ingame_player(&mut world, 1, 2001, 0, 0, 0);
    give_to_player(&mut world, 57, 1_000, 0x5000_0200, 2001);
    // 2002 never logs in: it exists only in the name table and the block map.
    world.char_ids_by_name.insert("p2002".into(), 2002);
    world.block_lists.entry(2002).or_default().insert(2001);
    drain(&mut rx_a);

    // `RequestSendPost`: receiver, no COD, subject, text, no items, no price.
    let mut w = PacketWriter::new();
    w.write_string("P2002");
    w.write_i32(0);
    w.write_string("hi");
    w.write_string("there");
    w.write_i32(0);
    w.write_i64(0);
    let mail = ex_packet(cp::ex_opcodes::REQUEST_SEND_POST, &w.into_bytes());

    on_packet(&mut world, 1, mail.clone());
    assert!(has_sm(
        &drain(&mut rx_a),
        sm_ids::C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1
    ));
    assert!(world.mail.inbox(2002).is_empty());
    assert_eq!(count_of_item(&world, 2001, 57), 1_000, "no fee charged");

    // A list naming somebody else lets the same mail through.
    world.block_lists.insert(2002, [2003].into_iter().collect());
    on_packet(&mut world, 1, mail);
    assert_eq!(world.mail.inbox(2002).len(), 1);
}

/// For an owner who is online the static lookup is `isBlocked`: message-refusal
/// mode answers for everyone while the stored list stays empty.
#[test]
fn the_static_lookup_reads_refusal_mode_for_an_online_owner() {
    let (mut world, ..) = test_world();
    let (_rx_a, _rx_b) = two_players(&mut world);
    assert!(!block_list::is_in_block_list_by_id(&world, 2002, 2001));

    block_list::handle_request_block(&mut world, 2, &block_body(ALLBLOCK, None));
    assert!(
        !block_list::is_in_block_list(&world, 2002, 2001),
        "the stored list stays empty"
    );
    assert!(block_list::is_in_block_list_by_id(&world, 2002, 2001));
}

/// `Player.setMessageRefusal` sends `EtcStatusUpdate` after the system message,
/// with mask bit 1 following the flag.
#[test]
fn the_block_all_toggle_refreshes_the_chat_block_icon() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    drain(&mut rx_a);

    for (kind, bit) in [(ALLBLOCK, 1), (ALLUNBLOCK, 0)] {
        block_list::handle_request_block(&mut world, 1, &block_body(kind, None));
        let pkts = drain(&mut rx_a);
        let sm_at = pkts
            .iter()
            .position(|p| p[0] == opcodes::SYSTEM_MESSAGE)
            .expect("system message");
        // 0xF9 = `EtcStatusUpdate`, the opcode `etc_status_mask` reads.
        let etc_at = pkts
            .iter()
            .position(|p| p[0] == 0xF9)
            .expect("EtcStatusUpdate");
        assert!(sm_at < etc_at, "message first, then the icon refresh");
        assert_eq!(etc_status_mask(&pkts).map(|m| m & 1), Some(bit));
    }
}

/// `RequestBlock` runs the same refusals for UNBLOCK as for BLOCK before it
/// reads the list: unknown name, GM, self (silent).
#[test]
fn unblock_runs_the_same_refusals_as_block() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);

    drain(&mut rx_a);
    block_list::handle_request_block(&mut world, 1, &block_body(UNBLOCK, Some("Nobody")));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_HAVE_FAILED_TO_REGISTER_THE_USER_TO_YOUR_IGNORE_LIST]
    );

    block_list::handle_request_block(&mut world, 1, &block_body(UNBLOCK, Some("P2001")));
    assert!(drain(&mut rx_a).is_empty(), "naming yourself is silent");

    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world
        .objects
        .get_component_mut::<Player>(&2002)
        .unwrap()
        .access_level = world.data.admin.highest_level();
    block_list::handle_request_block(&mut world, 1, &block_body(UNBLOCK, Some("P2002")));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx_a), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_MAY_NOT_IMPOSE_A_BLOCK_ON_A_GM]
    );
}

/// A blocked character who is offline is shown under the stored spelling of
/// the name (`CharInfoTable.getNameById`), not the lowercased lookup key.
#[test]
fn an_offline_blocked_character_keeps_the_stored_case_of_its_name() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    // 2003 never logs in; the boot load registers it as stored.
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

    block_list::handle_request_block(&mut world, 1, &block_body(BLOCKLIST, None));
    let pkts = drain(&mut rx_a);
    let p = pkts
        .iter()
        .find(|p| p[0] == opcodes::BLOCK_LIST)
        .expect("BlockListPacket");
    let mut r = commons::network::PacketReader::new(&p[1..]);
    assert_eq!(r.read_i32().unwrap(), 1);
    assert_eq!(r.read_string().unwrap(), "MixedCase");
}

/// Party, clan and command-channel lines skip a member who blocked the
/// speaker (`broadcastCreatureSay(cs, broadcaster)` /
/// `broadcastCSToOnlineMembers`); alliance chat reaches every online member of
/// every allied clan.
#[test]
fn group_channels_skip_a_member_who_blocked_the_speaker() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);

    // One clan for the pair, in alliance 77 with a second clan holding 2003.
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
        let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
        p.clan_id = clan_id;
        p.ally_id = 77;
    }

    // Alliance: both clans hear it, speaker included.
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

    // 2002 blocks 2001: clan chat no longer reaches 2002.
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

    // Alliance chat has no block-list filter in Java.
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

/// A speaker whose clan is in no alliance is told so and nothing is sent.
#[test]
fn alliance_chat_outside_an_alliance_is_refused() {
    let (mut world, ..) = test_world();
    let (mut rx_a, mut rx_b) = two_players(&mut world);
    world.clans.insert(900, test_clan(900, 2001));
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .clan_id = 900;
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
    assert!(drain(&mut rx_b).is_empty());
}

/// `RequestFriendInvite` toward a player you blocked: `YOU_HAVE_BLOCKED_C1`
/// carries `friend.getName()`, the stored spelling, not the typed one.
#[test]
fn a_friend_invite_to_a_blocked_player_names_them_as_stored() {
    let (mut world, ..) = test_world();
    let (mut rx_a, _rx_b) = two_players(&mut world);
    block_list::handle_request_block(&mut world, 1, &block_body(BLOCK, Some("P2002")));
    drain(&mut rx_a);

    on_packet(
        &mut world,
        1,
        [vec![cop::REQUEST_FRIEND_INVITE], name_body("p2002")].concat(),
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
