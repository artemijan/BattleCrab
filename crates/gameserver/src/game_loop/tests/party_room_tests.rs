//! Party matching rooms (G30): the waiting list, room creation and editing, the
//! two browse lists, and joining, leaving, kicking, disbanding and inviting.

use super::*;

use data::model::components::social::InMatchingRoom;
use data::model::matching_room::MatchingMemberType;
use network::server_packets::opcodes;
use network::server_packets::sm_ids;

/// `N` players of level 40 standing together, clients 1.. and objects 3001..;
/// their queues are empty.
fn room_world<const N: usize>() -> (World, [UnboundedReceiver<bytes::Bytes>; N]) {
    let (mut world, ..) = test_world();
    let mut rxs =
        std::array::from_fn(|i| ingame_player(&mut world, i as u32 + 1, 3001 + i as i32, 0, 0, 0));
    for (i, rx) in rxs.iter_mut().enumerate() {
        set_level(&mut world, 3001 + i as i32, 40);
        drain(rx);
    }
    for rx in &mut rxs {
        drain(rx);
    }
    (world, rxs)
}

/// `RequestPartyMatchConfig` body: page, location, level-filter.
fn match_config_body(page: i32, location: i32, level_filter: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(page);
    w.write_i32(location);
    w.write_i32(level_filter);
    w.into_bytes()
}

/// `RequestPartyMatchList` body: room id, max members, min/max level, loot, title.
fn match_list_body(
    room_id: i32,
    max_members: i32,
    min_level: i32,
    max_level: i32,
    loot: i32,
    title: &str,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(room_id);
    w.write_i32(max_members);
    w.write_i32(min_level);
    w.write_i32(max_level);
    w.write_i32(loot);
    w.write_string(title);
    w.into_bytes()
}

/// `RequestListPartyMatchingWaitingRoom` body.
fn waiting_list_body(
    page: i32,
    min_level: i32,
    max_level: i32,
    class_ids: &[i32],
    query: Option<&str>,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(page);
    w.write_i32(min_level);
    w.write_i32(max_level);
    w.write_i32(class_ids.len() as i32);
    for c in class_ids {
        w.write_i32(*c);
    }
    if let Some(q) = query {
        w.write_string(q);
    }
    w.into_bytes()
}

fn open_board(world: &mut World, client_id: u32) {
    send(
        world,
        client_id,
        cop::REQUEST_PARTY_MATCH_CONFIG,
        match_config_body(1, -1, 1),
    );
}

fn create_room(world: &mut World, client_id: u32, min: i32, max: i32, cap: i32, title: &str) {
    send(
        world,
        client_id,
        cop::REQUEST_PARTY_MATCH_LIST,
        match_list_body(0, cap, min, max, 0, title),
    );
}

/// Decode `ListPartyWaiting` (0x9C) into `(total, [(room id, title, leader)])`.
fn parse_room_list(p: &[u8]) -> (i32, Vec<(i32, String, String)>) {
    assert_eq!(p[0], opcodes::LIST_PARTY_WAITING);
    let mut r = commons::network::PacketReader::new(&p[1..]);
    let total = r.read_i32().unwrap();
    let page = r.read_i32().unwrap();
    let mut rooms = Vec::new();
    for _ in 0..page {
        let id = r.read_i32().unwrap();
        let title = r.read_string().unwrap();
        let _location = r.read_i32().unwrap();
        let _min = r.read_i32().unwrap();
        let _max = r.read_i32().unwrap();
        let _cap = r.read_i32().unwrap();
        let leader = r.read_string().unwrap();
        let members = r.read_i32().unwrap();
        for _ in 0..members {
            r.read_i32().unwrap();
            r.read_string().unwrap();
        }
        rooms.push((id, title, leader));
    }
    // Salvation's tail: the world's party and party-member counts.
    r.read_i32().unwrap();
    r.read_i32().unwrap();
    assert_eq!(r.remaining(), 0, "ListPartyWaiting read to its end");
    (total, rooms)
}

/// The per-player block of re-entry penalties: a count, then
/// `(template id, seconds left)` pairs.
fn skip_instance_times(r: &mut commons::network::PacketReader) {
    for _ in 0..r.read_i32().unwrap() {
        r.read_i32().unwrap();
        r.read_i32().unwrap();
    }
}

/// Decode `ExListPartyMatchingWaitingRoom` (0xFE 0x36) into `(total, names)`.
fn parse_waiting_list(p: &[u8]) -> (i32, Vec<String>) {
    assert_eq!(p[0], opcodes::EX);
    assert_eq!(
        i16::from_le_bytes([p[1], p[2]]),
        opcodes::EX_LIST_PARTY_MATCHING_WAITING_ROOM
    );
    let mut r = commons::network::PacketReader::new(&p[3..]);
    let total = r.read_i32().unwrap();
    let page = r.read_i32().unwrap();
    let mut names = Vec::new();
    for _ in 0..page {
        names.push(r.read_string().unwrap());
        r.read_i32().unwrap(); // class
        r.read_i32().unwrap(); // level
        r.read_i32().unwrap(); // instance template, -1 for none
        skip_instance_times(&mut r);
    }
    assert_eq!(r.remaining(), 0, "the waiting list read to its end");
    (total, names)
}

/// Decode `ExPartyRoomMember` (0xFE 0x08) into `(recipient type, [(oid, type)])`.
fn parse_room_members(p: &[u8]) -> (i32, Vec<(i32, i32)>) {
    assert_eq!(p[0], opcodes::EX);
    assert_eq!(
        i16::from_le_bytes([p[1], p[2]]),
        opcodes::EX_PARTY_ROOM_MEMBER
    );
    let mut r = commons::network::PacketReader::new(&p[3..]);
    let recipient_type = r.read_i32().unwrap();
    let count = r.read_i32().unwrap();
    let mut members = Vec::new();
    for _ in 0..count {
        let oid = r.read_i32().unwrap();
        r.read_string().unwrap(); // name
        r.read_i32().unwrap(); // class
        r.read_i32().unwrap(); // level
        r.read_i32().unwrap(); // location
        let mtype = r.read_i32().unwrap();
        skip_instance_times(&mut r);
        members.push((oid, mtype));
    }
    assert_eq!(r.remaining(), 0, "ExPartyRoomMember read to its end");
    (recipient_type, members)
}

#[test]
fn the_board_lists_a_player_as_looking_for_party_until_it_is_closed() {
    let (mut world, [mut rx]) = room_world();

    assert!(!world.matching_rooms.is_waiting(3001));
    open_board(&mut world, 1);

    assert!(
        world.matching_rooms.is_waiting(3001),
        "RequestPartyMatchConfig is Java's only LFP-registration entry point"
    );
    let pkts = drain(&mut rx);
    let list = pkts
        .iter()
        .find(|p| p[0] == opcodes::LIST_PARTY_WAITING)
        .expect("the board answers with the room list");
    assert_eq!(parse_room_list(list).0, 0, "no rooms exist yet");

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EXIT_PARTY_MATCHING_WAITING_ROOM,
        &[],
    );
    assert!(!world.matching_rooms.is_waiting(3001), "closed again");
}

#[test]
fn a_party_member_who_is_not_the_leader_cannot_browse() {
    let (mut world, [mut leader_rx, mut member_rx]) = room_world();
    make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    drain(&mut leader_rx);
    drain(&mut member_rx);

    open_board(&mut world, 2);
    assert_eq!(
        ids_after_opcode(&drain(&mut member_rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::THE_LIST_OF_PARTY_ROOMS_CAN_ONLY_BE_VIEWED_BY_A_PERSON_WHO_IS_NOT_PART_OF_A_PARTY]
    );
    assert!(!world.matching_rooms.is_waiting(3002));

    // The leader may browse.
    open_board(&mut world, 1);
    assert!(world.matching_rooms.is_waiting(3001));
}

/// The creator leads the new room and is no longer looking for a party. The
/// packets go out in Java's order: the constructor's `addMember` (room info,
/// member list) before `onRoomCreation` (room list, then the "created"
/// message). The title is kept whole; only the history column is 21 wide.
#[test]
fn creating_a_room_leaves_the_waiting_list_and_sends_the_room_windows() {
    let (mut world, [mut rx]) = room_world();
    open_board(&mut world, 1);
    drain(&mut rx);

    let title = "A party room title of thirty-two";
    create_room(&mut world, 1, 20, 60, 9, title);

    let room_id = world
        .matching_rooms
        .room_id_of(3001)
        .expect("the creator leads the new room");
    let room = world.matching_rooms.get(room_id).unwrap();
    assert_eq!(room.title, title);
    assert_eq!((room.min_level, room.max_level), (20, 60));
    assert_eq!(room.max_members, 9);
    assert_eq!(room.all_members(), vec![3001]);
    assert!(
        !world.matching_rooms.is_waiting(3001),
        "a room leader is no longer looking for a party"
    );

    let pkts = drain(&mut rx);
    let sent = |what: &str, is: fn(&[u8]) -> bool| {
        pkts.iter()
            .position(|p| is(p))
            .unwrap_or_else(|| panic!("no {what}"))
    };
    let info = sent("room info", |p| p[0] == opcodes::PARTY_ROOM_INFO);
    let members = sent("members", |p| is_ex(p, opcodes::EX_PARTY_ROOM_MEMBER));
    let list = sent("room list", |p| p[0] == opcodes::LIST_PARTY_WAITING);
    let created = sent("message", |p| p[0] == opcodes::SYSTEM_MESSAGE);
    assert!(info < members, "room info, then the member list");
    assert!(members < list, "the room window before the room list");
    assert!(list < created, "the list, then the message");
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_HAVE_CREATED_A_PARTY_ROOM]
    );

    // The creator is the room's PARTY_LEADER in its own member list.
    let members = parse_room_members(&pkts[members]);
    assert_eq!(members.0, MatchingMemberType::PartyLeader.id());
    assert_eq!(
        members.1,
        vec![(3001, MatchingMemberType::PartyLeader.id())]
    );
}

#[test]
fn a_second_player_sees_the_room_in_the_list() {
    let (mut world, [_a_rx, mut b_rx]) = room_world();

    create_room(&mut world, 1, 20, 60, 9, "hunting");
    drain(&mut b_rx);

    open_board(&mut world, 2);
    let pkts = drain(&mut b_rx);
    let (total, rooms) = parse_room_list(
        pkts.iter()
            .find(|p| p[0] == opcodes::LIST_PARTY_WAITING)
            .unwrap(),
    );
    assert_eq!(total, 1);
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0].1, "hunting");
    assert_eq!(rooms[0].2, "P3001", "the leader's name is carried");
}

#[test]
fn my_level_range_filter_hides_rooms_that_do_not_span_the_browser() {
    // Guards the fix for Java's inverted MY_LEVEL_RANGE test, which would show
    // no room here at all.
    let (mut world, [_a_rx, _b_rx, mut c_rx]) = room_world();
    set_level(&mut world, 3002, 70);

    create_room(&mut world, 1, 20, 60, 9, "low"); // spans 40
    create_room(&mut world, 2, 65, 80, 9, "high"); // does not
    drain(&mut c_rx);

    // level_filter 0 = MY_LEVEL_RANGE
    send(
        &mut world,
        3,
        cop::REQUEST_PARTY_MATCH_CONFIG,
        match_config_body(1, -1, 0),
    );
    let pkts = drain(&mut c_rx);
    let (total, rooms) = parse_room_list(
        pkts.iter()
            .find(|p| p[0] == opcodes::LIST_PARTY_WAITING)
            .unwrap(),
    );
    assert_eq!(total, 1, "only the room whose band contains level 40");
    assert_eq!(rooms[0].1, "low");

    // ALL shows both.
    open_board(&mut world, 3);
    let pkts = drain(&mut c_rx);
    let (total, _) = parse_room_list(
        pkts.iter()
            .find(|p| p[0] == opcodes::LIST_PARTY_WAITING)
            .unwrap(),
    );
    assert_eq!(total, 2);
}

#[test]
fn the_leader_can_edit_the_room_and_everyone_gets_the_new_info() {
    let (mut world, [mut rx]) = room_world();
    create_room(&mut world, 1, 20, 60, 9, "hunting");
    let room_id = world.matching_rooms.room_id_of(3001).unwrap();
    drain(&mut rx);

    send(
        &mut world,
        1,
        cop::REQUEST_PARTY_MATCH_LIST,
        match_list_body(room_id, 5, 30, 45, 2, "renamed"),
    );

    let room = world.matching_rooms.get(room_id).unwrap();
    assert_eq!(room.title, "renamed");
    assert_eq!((room.min_level, room.max_level), (30, 45));
    assert_eq!(room.max_members, 5);
    assert_eq!(room.loot, 2);
    assert!(has_opcode(&drain(&mut rx), opcodes::PARTY_ROOM_INFO));
    assert_eq!(
        world.matching_rooms.rooms.len(),
        1,
        "editing must not create a second room"
    );
}

#[test]
fn a_non_leader_can_neither_edit_nor_disband_the_room() {
    let (mut world, [_a_rx, _b_rx]) = room_world();
    let room_id = two_player_room(&mut world);

    send(
        &mut world,
        2,
        cop::REQUEST_PARTY_MATCH_LIST,
        match_list_body(room_id, 5, 30, 45, 2, "hijacked"),
    );
    assert_eq!(world.matching_rooms.get(room_id).unwrap().title, "hunting");

    disband_room(&mut world, 2, room_id);
    assert_eq!(world.matching_rooms.rooms.len(), 1);
}

#[test]
fn browsing_the_waiting_list_filters_by_level_class_and_name() {
    let (mut world, [mut a_rx, _b_rx, _c_rx]) = room_world();
    set_level(&mut world, 3002, 70);
    for (oid, class) in [(3001, 10), (3002, 10), (3003, 20)] {
        world.player_mut(oid).class_id = class;
    }
    for cid in [1, 2, 3] {
        open_board(&mut world, cid);
    }
    drain(&mut a_rx);

    // Level band 1..=50 keeps 3001 and 3003.
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_LIST_PARTY_MATCHING_WAITING_ROOM,
        &waiting_list_body(1, 1, 50, &[], None),
    );
    let (total, names) = parse_waiting_list(&drain(&mut a_rx)[0]);
    assert_eq!(total, 2);
    assert_eq!(names, vec!["P3001", "P3003"]);

    // Class filter narrows to 3001.
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_LIST_PARTY_MATCHING_WAITING_ROOM,
        &waiting_list_body(1, 1, 50, &[10], None),
    );
    assert_eq!(parse_waiting_list(&drain(&mut a_rx)[0]).1, vec!["P3001"]);

    // Name query is case-insensitive on both sides (Java only lowercases the
    // name, so an upper-case query never matched there).
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_LIST_PARTY_MATCHING_WAITING_ROOM,
        &waiting_list_body(1, 1, 80, &[], Some("P3002")),
    );
    assert_eq!(parse_waiting_list(&drain(&mut a_rx)[0]).1, vec!["P3002"]);
}

/// Drive a join of `room_id` (or, with 0, a location+level lookup).
fn join_room(world: &mut World, client_id: u32, room_id: i32, location: i32, level: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(room_id);
    w.write_i32(location);
    w.write_i32(level);
    send(
        world,
        client_id,
        cop::REQUEST_PARTY_MATCH_DETAIL,
        w.into_bytes(),
    );
}

fn two_player_room(world: &mut World) -> i32 {
    create_room(world, 1, 1, 80, 9, "hunting");
    let room_id = world.matching_rooms.room_id_of(3001).unwrap();
    join_room(world, 2, room_id, -1, 40);
    room_id
}

fn disband_room(world: &mut World, client_id: u32, room_id: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(room_id);
    w.write_i32(0); // Java reads and discards a second int
    send_ex(
        world,
        client_id,
        cp::ex_opcodes::REQUEST_DISMISS_PARTY_ROOM,
        &w.into_bytes(),
    );
}

fn invite_to_room(world: &mut World, client_id: u32, name: &str) {
    send_ex(
        world,
        client_id,
        cp::ex_opcodes::REQUEST_ASK_JOIN_PARTY_ROOM,
        &name_body(name),
    );
}

#[test]
fn joining_a_room_notifies_both_sides() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();

    create_room(&mut world, 1, 20, 60, 9, "hunting");
    let room_id = world.matching_rooms.room_id_of(3001).unwrap();
    open_board(&mut world, 2);
    drain(&mut a_rx);
    drain(&mut b_rx);

    join_room(&mut world, 2, room_id, -1, 40);

    let room = world.matching_rooms.get(room_id).unwrap();
    assert_eq!(room.all_members(), vec![3001, 3002]);
    assert!(
        !world.matching_rooms.is_waiting(3002),
        "joining leaves the looking-for-party list"
    );
    assert!(world.objects.has_component::<InMatchingRoom>(&3002));

    // The leader is told someone entered and gets a refreshed member list.
    let a_pkts = drain(&mut a_rx);
    assert!(has_sm(&a_pkts, sm_ids::C1_HAS_ENTERED_THE_PARTY_ROOM));
    assert!(got(&a_pkts, opcodes::EX_PARTY_ROOM_MEMBER));

    // The joiner gets the room window + the member list, listed as a plain
    // waiting player (they are not in the leader's party).
    let b_pkts = drain(&mut b_rx);
    assert!(has_opcode(&b_pkts, opcodes::PARTY_ROOM_INFO));
    let (recipient_type, members) = b_pkts
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PARTY_ROOM_MEMBER))
        .map(|p| parse_room_members(p))
        .unwrap();
    assert_eq!(recipient_type, MatchingMemberType::WaitingPlayer.id());
    assert_eq!(
        members,
        vec![
            (3001, MatchingMemberType::PartyLeader.id()),
            (3002, MatchingMemberType::WaitingPlayer.id()),
        ]
    );
}

/// A joiner outside the level band is refused, and so is one too many: the cap
/// of 2 counts the leader.
#[test]
fn a_joiner_who_does_not_fit_the_room_is_refused() {
    for (label, level, seats) in [("above the level band", 75, 9), ("no seat left", 40, 2)] {
        let (mut world, [_a_rx, _b_rx, mut c_rx]) = room_world();
        set_level(&mut world, 3003, level);
        create_room(&mut world, 1, 20, 60, seats, "hunting");
        let room_id = world.matching_rooms.room_id_of(3001).unwrap();
        join_room(&mut world, 2, room_id, -1, 40);
        drain(&mut c_rx);

        join_room(&mut world, 3, room_id, -1, level);

        assert_eq!(
            world.matching_rooms.get(room_id).unwrap().all_members(),
            vec![3001, 3002],
            "{label}"
        );
        assert_eq!(
            ids_after_opcode(&drain(&mut c_rx), opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_ENTER_THAT_PARTY_ROOM],
            "{label}"
        );
    }
}

#[test]
fn withdrawing_returns_the_member_to_the_waiting_list() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();
    let room_id = two_player_room(&mut world);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_WITHDRAW_PARTY_ROOM,
        &int_body(room_id),
    );

    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001]
    );
    assert!(
        world.matching_rooms.is_waiting(3002),
        "leaving a room re-registers you as looking-for-party"
    );
    assert!(!world.objects.has_component::<InMatchingRoom>(&3002));

    let b_pkts = drain(&mut b_rx);
    assert!(has_sm(&b_pkts, sm_ids::YOU_HAVE_EXITED_THE_PARTY_ROOM));
    assert!(got(&b_pkts, opcodes::EX_CLOSE_PARTY_ROOM));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::C1_HAS_LEFT_THE_PARTY_ROOM
    ));
}

#[test]
fn the_leader_can_kick_a_member() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();
    let room_id = two_player_room(&mut world);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_OUST_FROM_PARTY_ROOM,
        &int_body(3002),
    );

    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001]
    );
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::YOU_HAVE_BEEN_OUSTED_FROM_THE_PARTY_ROOM
    ));
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::C1_HAS_BEEN_KICKED_FROM_THE_PARTY_ROOM
    ));
}

#[test]
fn a_member_cannot_kick_and_a_partymate_cannot_be_kicked() {
    let (mut world, [mut a_rx, _b_rx]) = room_world();
    let room_id = two_player_room(&mut world);

    // A non-leader kicking is ignored outright.
    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_OUST_FROM_PARTY_ROOM,
        &int_body(3001),
    );
    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001, 3002]
    );

    // Once they share a party, the leader is refused too. (Java compares the
    // kicker's party with itself, so this rule never fires there.)
    make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    drain(&mut a_rx);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_OUST_FROM_PARTY_ROOM,
        &int_body(3002),
    );
    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001, 3002],
        "a party-mate must be removed through the party UI"
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_CANNOT_DISMISS_A_PARTY_MEMBER_BY_FORCE
    ));
}

#[test]
fn the_leader_can_disband_the_room() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();
    let room_id = two_player_room(&mut world);
    drain(&mut a_rx);
    drain(&mut b_rx);

    disband_room(&mut world, 1, room_id);

    assert!(world.matching_rooms.rooms.is_empty());
    for (rx, oid) in [(&mut a_rx, 3001), (&mut b_rx, 3002)] {
        let pkts = drain(rx);
        assert!(has_sm(&pkts, sm_ids::THE_PARTY_ROOM_HAS_BEEN_DISBANDED));
        assert!(got(&pkts, opcodes::EX_CLOSE_PARTY_ROOM));
        assert!(world.matching_rooms.is_waiting(oid));
        assert!(!world.objects.has_component::<InMatchingRoom>(&oid));
    }
}

#[test]
fn the_leader_leaving_promotes_the_next_member_and_announces_it() {
    let (mut world, [_a_rx, mut b_rx]) = room_world();
    let room_id = two_player_room(&mut world);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_WITHDRAW_PARTY_ROOM,
        &int_body(room_id),
    );

    let room = world.matching_rooms.get(room_id).unwrap();
    assert_eq!(room.leader, 3002);
    assert_eq!(room.all_members(), vec![3002]);
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::THE_LEADER_OF_THE_PARTY_ROOM_HAS_CHANGED
    ));
}

#[test]
fn a_solo_leader_leaving_deletes_the_room_without_a_leader_change_message() {
    // Java leaks the room here (see MatchingRoomManager::remove_member) and
    // still announces a leader change.
    let (mut world, [mut rx]) = room_world();
    create_room(&mut world, 1, 1, 80, 9, "solo");
    let room_id = world.matching_rooms.room_id_of(3001).unwrap();
    drain(&mut rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_WITHDRAW_PARTY_ROOM,
        &int_body(room_id),
    );

    assert!(world.matching_rooms.rooms.is_empty());
    let sms = ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE);
    assert!(sms.contains(&sm_ids::YOU_HAVE_EXITED_THE_PARTY_ROOM));
    assert!(!sms.contains(&sm_ids::THE_LEADER_OF_THE_PARTY_ROOM_HAS_CHANGED));
}

/// The invited player gets the dialog with the inviter's name and the room's
/// title. A yes puts them in the room, a no is told to the inviter; either
/// frees both sides for the next request.
#[test]
fn a_room_invitation_is_accepted_or_declined() {
    for accept in [true, false] {
        let (mut world, [mut a_rx, mut b_rx]) = room_world();
        create_room(&mut world, 1, 1, 80, 9, "hunting");
        let room_id = world.matching_rooms.room_id_of(3001).unwrap();
        drain(&mut b_rx);

        invite_to_room(&mut world, 1, "P3002");
        let b_pkts = drain(&mut b_rx);
        let ask = b_pkts
            .iter()
            .find(|p| is_ex(p, opcodes::EX_ASK_JOIN_PARTY_ROOM))
            .expect("the invitation dialog");
        let mut r = commons::network::PacketReader::new(&ask[3..]);
        assert_eq!(r.read_string().unwrap(), "P3001");
        assert_eq!(r.read_string().unwrap(), "hunting");
        assert!(requester_of(&world, 3002).is_some());
        drain(&mut a_rx);

        send_ex(
            &mut world,
            2,
            cp::ex_opcodes::ANSWER_JOIN_PARTY_ROOM,
            &int_body(i32::from(accept)),
        );

        let members = world.matching_rooms.get(room_id).unwrap().all_members();
        assert_eq!(members.contains(&3002), accept);
        assert!(members.contains(&3001));
        assert_eq!(
            ids_after_opcode(&drain(&mut a_rx), opcodes::SYSTEM_MESSAGE).contains(
                &sm_ids::THE_RECIPIENT_OF_YOUR_INVITATION_DID_NOT_ACCEPT_THE_PARTY_MATCHING_INVITATION
            ),
            !accept
        );
        assert!(requester_of(&world, 3002).is_none(), "accept {accept}");
        assert!(!own_request_pending(&world, 3001), "accept {accept}");
    }
}

/// Inviting without a room is dropped: Java builds `ExAskJoinPartyRoom` from
/// `getMatchingRoom().getTitle()` with no null check. The target is looked up
/// before anything else, so an unknown name still answers "not online".
#[test]
fn inviting_without_a_room_is_dropped() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();

    invite_to_room(&mut world, 1, "P3002");
    assert!(drain(&mut b_rx).is_empty());
    assert!(requester_of(&world, 3002).is_none());

    drain(&mut a_rx);
    invite_to_room(&mut world, 1, "Nobody");
    assert!(has_sm(&drain(&mut a_rx), sm_ids::THAT_PLAYER_IS_NOT_ONLINE));
}

#[test]
fn logging_out_removes_the_player_from_the_room_and_the_waiting_list() {
    let (mut world, [mut a_rx, _b_rx]) = room_world();
    let room_id = two_player_room(&mut world);
    drain(&mut a_rx);

    store_and_remove_player(&mut world, 3002);

    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001]
    );
    assert!(
        !world.matching_rooms.is_waiting(3002),
        "the leaver must not be left advertising themselves"
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::C1_HAS_LEFT_THE_PARTY_ROOM
    ));
}

#[test]
fn leaving_the_party_also_leaves_the_room() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();
    let room_id = two_player_room(&mut world);
    make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    drain(&mut a_rx);
    drain(&mut b_rx);

    on_packet(&mut world, 2, vec![cop::REQUEST_WITH_DRAWAL_PARTY]);

    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001]
    );
}

#[test]
fn accepting_a_party_invite_from_a_room_leader_joins_the_room() {
    let (mut world, [mut a_rx, mut b_rx]) = room_world();
    create_room(&mut world, 1, 1, 80, 9, "hunting");
    let room_id = world.matching_rooms.room_id_of(3001).unwrap();
    drain(&mut a_rx);
    drain(&mut b_rx);

    send(
        &mut world,
        1,
        cop::REQUEST_JOIN_PARTY,
        join_party_body("P3002", 1),
    );
    send(&mut world, 2, cop::REQUEST_ANSWER_JOIN_PARTY, int_body(1));

    assert_eq!(
        world.matching_rooms.get(room_id).unwrap().all_members(),
        vec![3001, 3002],
        "a party invite from the room leader also joins his room"
    );
    // ...and now they read as a real party member in the room.
    let party_id = world
        .objects
        .get_component::<PartyRef>(&3002)
        .map(|PartyRef(id)| *id);
    assert!(party_id.is_some());
}

#[test]
fn room_chat_reaches_every_member_and_nobody_else() {
    let (mut world, [mut a_rx, mut b_rx, mut c_rx]) = room_world();
    two_player_room(&mut world);
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain(&mut c_rx);

    let mut w = PacketWriter::new();
    w.write_string("hello room");
    w.write_i32(data::enums::ChatType::PartyMatchRoom.client_id());
    send(&mut world, 1, cop::SAY2, w.into_bytes());

    // Both members hear it (the speaker included), the outsider does not.
    for rx in [&mut a_rx, &mut b_rx] {
        let pkts = drain(rx);
        assert!(
            has_opcode(&pkts, opcodes::SAY2),
            "every room member hears room chat"
        );
    }
    assert!(!has_opcode(&drain(&mut c_rx), opcodes::SAY2));
}

/// Java `_activeRequester`: who asked `oid`.
fn requester_of(world: &World, oid: i32) -> Option<i32> {
    world.player(oid).active_request.map(|r| r.requester)
}

/// Java `_requestExpireTime > now`: `oid`'s own request is still running.
fn own_request_pending(world: &World, oid: i32) -> bool {
    world.player(oid).request_expire_tick > world.tick
}

/// A room leader outside his own level band is refused, and no room is made
/// (J, fixed: Java registers a leader-less room).
#[test]
fn a_room_leader_outside_his_band_is_refused() {
    let (mut world, [mut rx]) = room_world();
    create_room(&mut world, 1, 90, 99, 9, "hunt");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_ENTER_THAT_PARTY_ROOM
    ));
    assert!(world.matching_rooms.room_id_of(3001).is_none());
}

/// J, fixed: Java's oust reads the *leader's* party for both sides, so a room
/// leader in any party could kick nobody. Only a partymate is protected.
#[test]
fn a_room_leader_in_a_party_can_kick_a_member_outside_it() {
    let (mut world, [mut a_rx, mut b_rx, _c_rx]) = room_world();
    make_party(&mut world, &[3001, 3003], LootRule::FindersKeepers);
    let room_id = two_player_room(&mut world);
    assert_eq!(world.matching_rooms.room_id_of(3002), Some(room_id));
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_OUST_FROM_PARTY_ROOM,
        &int_body(3002),
    );
    assert_eq!(world.matching_rooms.room_id_of(3002), None);
    assert!(!has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_CANNOT_DISMISS_A_PARTY_MEMBER_BY_FORCE
    ));
    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::YOU_HAVE_BEEN_OUSTED_FROM_THE_PARTY_ROOM
    ));
}
