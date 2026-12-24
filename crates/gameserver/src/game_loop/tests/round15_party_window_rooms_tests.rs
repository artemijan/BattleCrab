//! Round 15 parity: party window, party rooms and adena distribution
//! (`parity-audit-2026-12-24-round15-party-window-rooms`).

use super::*;

use crate::model::components::social::RequestKind;
use crate::model::components::summons::{PetOf, ServitorOf, SummonRef};
use crate::network::server_packets::{opcodes, sm_ids};

const OWNER: i32 = 3001;
const PET: i32 = 7101;
const SERVITOR: i32 = 7102;

fn servitor_of(owner: i32) -> ServitorOf {
    ServitorOf {
        owner_object_id: owner,
        reference_skill: 0,
        expires_at_tick: u64::MAX,
        life_time_secs: 0,
        following: false,
        defending: false,
        consume_item_id: 0,
        consume_item_count: 0,
        next_consume_tick: u64::MAX,
        summon_points: 0,
    }
}

/// `PartySmallWindowAll`'s summon rows: a pet writes its own level and its own
/// (here: unset) name, a servitor its template's level and name.
#[test]
fn party_window_summon_rows_use_the_pets_own_level_and_name() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, OWNER, 0, 0, 0);
    add_test_npc(&mut world, PET, 12077, "Pet", 5, 0, 0, 0);
    add_test_npc(&mut world, SERVITOR, 12078, "Servitor", 7, 0, 0, 0);
    world.objects.add_components(&PET, servitor_of(OWNER));
    world.objects.add_components(
        &PET,
        PetOf {
            collar_object_id: 0,
            fed: 0,
            max_fed: 0,
            level: 42,
            exp: 0,
            sp: 0,
            exp_before_death: 0,
        },
    );
    world.objects.add_components(&SERVITOR, servitor_of(OWNER));
    world.objects.add_components(
        &OWNER,
        SummonRef {
            servitors: vec![SERVITOR],
            pet: Some(PET),
        },
    );

    let view = crate::game_loop::party::member_view(&world, OWNER).unwrap();
    assert_eq!(view.summons.len(), 2);
    let pet = &view.summons[0];
    assert_eq!(pet.object_id, PET);
    assert_eq!(pet.summon_type, 2);
    assert_eq!(pet.level, 42, "the pet's own level, not the template's 5");
    assert_eq!(pet.name, "", "an unnamed pet has no name");
    let servitor = &view.summons[1];
    assert_eq!(servitor.object_id, SERVITOR);
    assert_eq!(servitor.summon_type, 1);
    assert_eq!(servitor.level, 7);
    let template_name = world.data.npc_data.get(12078).unwrap().name.clone();
    assert_eq!(servitor.name, template_name);
}

fn pending(other: i32, answerer: bool) -> crate::model::components::social::PendingPartnerRequest {
    crate::model::components::social::PendingPartnerRequest(PendingRequest {
        kind: RequestKind::ClanInvite {
            clan_id: 1,
            pledge_type: 0,
        },
        other,
        answerer,
        seq: 1,
    })
}

/// `RequestPartner.setRequest`: a busy target answers "C1 is on another task";
/// an inviter whose own request is still open gets "Waiting for another
/// reply".
#[test]
fn clan_invite_busy_checks_follow_request_partner() {
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    drain(&mut a_rx);

    world.objects.add_components(&3001, pending(3003, false));
    assert!(crate::game_loop::clans::refuse_if_busy(&world, 3001, 3002));
    let pkts = drain(&mut a_rx);
    assert!(has_sm(&pkts, sm_ids::WAITING_FOR_ANOTHER_REPLY));
    assert!(!has_sm(
        &pkts,
        sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER
    ));

    // The target's check comes first.
    world.objects.add_components(&3002, pending(3003, true));
    assert!(crate::game_loop::clans::refuse_if_busy(&world, 3001, 3002));
    let pkts = drain(&mut a_rx);
    assert!(has_sm(
        &pkts,
        sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER
    ));
    assert!(!has_sm(&pkts, sm_ids::WAITING_FOR_ANOTHER_REPLY));

    world
        .objects
        .remove_component::<crate::model::components::social::PendingPartnerRequest>(&3001);
    world
        .objects
        .remove_component::<crate::model::components::social::PendingPartnerRequest>(&3002);
    assert!(!crate::game_loop::clans::refuse_if_busy(&world, 3001, 3002));
    assert!(drain(&mut a_rx).is_empty());
}

fn create_room_body(min: i32, max: i32, cap: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PARTY_MATCH_LIST);
    w.write_i32(0);
    w.write_i32(cap);
    w.write_i32(min);
    w.write_i32(max);
    w.write_i32(0);
    w.write_string(title);
    w.into_bytes()
}

fn join_room_body(room_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PARTY_MATCH_DETAIL);
    w.write_i32(room_id);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

fn position_of(pkts: &[Vec<u8>], pred: impl Fn(&[u8]) -> bool) -> usize {
    pkts.iter().position(|p| pred(p)).expect("packet not sent")
}

/// Room creation goes out in Java's order: the constructor's `addMember`
/// (room info, member list) before `onRoomCreation` (room list, then the
/// "created" message).
#[test]
fn creating_a_room_sends_the_room_window_before_the_room_list() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    on_packet(&mut world, 1, create_room_body(1, 99, 9, "hunt"));
    let pkts = drain(&mut rx);
    let info = position_of(&pkts, |p| p[0] == opcodes::PARTY_ROOM_INFO);
    let members = position_of(&pkts, |p| {
        p[0] == opcodes::EX && i16::from_le_bytes([p[1], p[2]]) == opcodes::EX_PARTY_ROOM_MEMBER
    });
    let list = position_of(&pkts, |p| p[0] == opcodes::LIST_PARTY_WAITING);
    let created = position_of(&pkts, |p| {
        p[0] == opcodes::SYSTEM_MESSAGE && sm_id(p) == sm_ids::YOU_HAVE_CREATED_A_PARTY_ROOM
    });
    assert!(info < members, "room info, then the member list");
    assert!(members < list, "the room window before the room list");
    assert!(list < created, "the list, then the message");
}

/// `RequestAskJoinPartyRoom` looks the target up before anything else: an
/// unknown name answers "not online" even from a player with no room.
#[test]
fn inviting_an_offline_name_without_a_room_says_not_online() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::REQUEST_ASK_JOIN_PARTY_ROOM,
            &name_body("Nobody"),
        ),
    );
    assert!(has_sm(&drain(&mut rx), sm_ids::THAT_PLAYER_IS_NOT_ONLINE));
}

/// J, fixed: Java's oust reads the *leader's* party for both sides, so a room
/// leader in any party could kick nobody. Only a partymate is protected.
#[test]
fn a_room_leader_in_a_party_can_kick_a_member_outside_it() {
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    make_party(&mut world, &[3001, 3003], LootRule::FindersKeepers);

    on_packet(&mut world, 1, create_room_body(1, 99, 9, "hunt"));
    let room_id = world.matching_rooms.room_id_of(3001).unwrap();
    on_packet(&mut world, 2, join_room_body(room_id));
    assert_eq!(world.matching_rooms.room_id_of(3002), Some(room_id));
    drain(&mut a_rx);
    drain(&mut b_rx);

    let mut body = PacketWriter::new();
    body.write_i32(3002);
    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::REQUEST_OUST_FROM_PARTY_ROOM,
            &body.into_bytes(),
        ),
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
