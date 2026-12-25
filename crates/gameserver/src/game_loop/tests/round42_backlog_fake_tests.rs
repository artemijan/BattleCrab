//! Round 42 backlog, "fake" slice: the fake-player subsystem with
//! `EnableFakePlayers` on, and the secondary-auth window asked for before
//! the PIN rows are in
//! (`docs/salvation/parity-audit-2026-12-24-round42-backlog-fake.md`).
//! Deterministic: the world rng is seeded and every answer drawn from it is
//! checked against its whole set.

use super::*;
use crate::game_loop::combat::duel;
use crate::game_loop::npc::fake_player;
use crate::game_loop::scheduler::ScheduledTask;
use data::NpcData;
use network::server_packets::{SmParam, sm_ids};

const ME: i32 = 3001;
const EVI: i32 = 80_000;
const EVI_OID: i32 = NPC_OID + 4_200;
const MUTE: i32 = 80_900;

fn sm(id: i16, params: &[SmParam]) -> Vec<u8> {
    server_packets::system_message_with(id, params)
}

fn text(s: &str) -> SmParam {
    SmParam::Text(s.to_string())
}

/// The system on, the chat on, Evi (`custom/fpc_passive.xml`) kept and
/// standing 100 from the player.
fn fake_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    // The admin world: `//fakechat` needs the GM access data.
    let (mut world, ..) = admin_world();
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    world.cfg.custom_misc.fake_players_enabled = true;
    world.cfg.custom_misc.fake_player_chat = true;
    world
        .data
        .npc_data
        .insert_fake_player_for_test(NpcData::shipped_fake_template_for_test(EVI));
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, EVI_OID, EVI, "Folk", 94, 100, 0, 0);
    drain(&mut rx);
    (world, rx)
}

fn whisper(world: &mut World, to: &str, line: &str) {
    on_packet(
        world,
        1,
        [vec![cop::SAY2], say2_body(line, 2, Some(to))].concat(),
    );
}

/// `ChatWhisper`'s fake branch: the sender gets the `->Evi` echo (mask 0 and
/// level), and 5 to 15 s later Evi whispers back one of the answers of the
/// matching `FakePlayerChatData.xml` row, as the NPC, with its level.
#[test]
fn a_whisper_to_a_fake_player_is_answered() {
    let (mut world, mut rx) = fake_world();
    whisper(&mut world, "evi", "hi");
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1, "the echo only");
    assert_eq!(
        parse_creature_say(&out[0]),
        (ME, 2, "->Evi".to_string(), "hi".to_string(), Some((0, 1)))
    );
    let due: Vec<u64> = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter(|(_, t)| matches!(t, ScheduledTask::FakePlayerChat { .. }))
        .map(|(at, _)| at)
        .collect();
    assert_eq!(due.len(), 1);
    assert!((world.tick + 50..=world.tick + 150).contains(&due[0]));

    advance_ticks(&mut world, 151);
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1, "one matching row (ALL, EQUALS hi)");
    let (oid, ty, name, answer, tail) = parse_creature_say(&out[0]);
    assert_eq!(
        (oid, ty, name.as_str(), tail),
        (EVI_OID, 2, "Evi", Some((0, 94)))
    );
    assert!(["hello", "hi", "hi there", "hello there"].contains(&answer.as_str()));
}

/// "can you see me": within 3000 and in sight, one of the yes lines; past
/// 3000, one of the no lines.
#[test]
fn can_you_see_me() {
    let (mut world, mut rx) = fake_world();
    whisper(&mut world, "Evi", "Can you see me?");
    drain(&mut rx);
    advance_ticks(&mut world, 151);
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    let answer = parse_creature_say(&out[0]).3;
    assert!(["i am not blind", "of course i can", "yes"].contains(&answer.as_str()));

    world
        .objects
        .get_component_mut::<Position>(&EVI_OID)
        .unwrap()
        .x = 5_000;
    whisper(&mut world, "Evi", "can you see me");
    drain(&mut rx);
    advance_ticks(&mut world, 151);
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    let answer = parse_creature_say(&out[0]).3;
    assert!(["nope, can't see you", "nope", "no"].contains(&answer.as_str()));
}

/// `FakePlayerChat` off: message refusal; a `fakePlayerTalkable="false"`
/// one: not online; with the system off the name is no one's.
#[test]
fn a_whisper_the_fake_player_does_not_take() {
    let (mut world, mut rx) = fake_world();
    let mut mute = NpcData::shipped_fake_template_for_test(EVI);
    mute.id = MUTE;
    mute.name = "Mute".into();
    mute.fake_player.as_mut().unwrap().talkable = false;
    world.data.npc_data.insert_fake_player_for_test(mute);

    whisper(&mut world, "mute", "hi");
    assert_eq!(
        drain(&mut rx),
        vec![sm(sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[])]
    );
    world.cfg.custom_misc.fake_player_chat = false;
    whisper(&mut world, "evi", "hi");
    assert_eq!(
        drain(&mut rx),
        vec![sm(sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE, &[])]
    );
    world.cfg.custom_misc.fake_players_enabled = false;
    whisper(&mut world, "evi", "hi");
    assert_eq!(
        drain(&mut rx),
        vec![sm(sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[])],
        "no player of that name"
    );
    assert!(
        !world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::FakePlayerChat { .. }))
    );
}

/// `FakePlayerInfo`: the fake player is drawn with `CHAR_INFO` — its name,
/// its race, the root of its class and the holder's equipment — on every
/// `NpcInfo` path; a store type with a message adds the store title.
#[test]
fn a_fake_player_is_drawn_as_a_player() {
    let (mut world, _rx) = fake_world();
    let pkt = visibility::npc_info_bytes(&world, EVI_OID).expect("a packet");
    assert_eq!(pkt[0], server_packets::opcodes::CHAR_INFO);
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    r.read_u8();
    assert_eq!(
        (r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32()),
        (Some(100), Some(0), Some(0), Some(0))
    );
    assert_eq!(r.read_i32(), Some(EVI_OID));
    assert_eq!(r.read_string().as_deref(), Some("Evi"));
    let t = world.data.npc_data.get(EVI).unwrap().clone();
    assert_eq!(r.read_i16(), Some(t.race.unwrap() as i16));
    assert_eq!(r.read_u8(), Some(1), "FEMALE");
    assert_eq!(
        r.read_i32(),
        Some(data::model::class_names::root_class(188))
    );
    let paperdoll: Vec<i32> = (0..12).map(|_| r.read_i32().unwrap()).collect();
    assert_eq!(
        paperdoll,
        vec![
            0, 37215, 17294, 0, 37216, 37213, 37214, 37217, 40200, 17294, 0, 0
        ]
    );
    assert!(fake_player::store_message(&world, EVI_OID).is_none());

    let mut seller = t;
    let fpc = seller.fake_player.as_mut().unwrap();
    fpc.private_store_type = 1;
    fpc.private_store_message = "cheap".into();
    world.data.npc_data.insert_for_test(seller);
    assert_eq!(
        fake_player::store_message(&world, EVI_OID),
        Some(server_packets::msg_sell(EVI_OID, "cheap"))
    );
}

/// Party, block, friend, duel, trade and couple action against a talkable
/// fake player: each shows the request sent (or done) and, for the
/// requests, refuses it ten seconds later and frees the request clock.
#[test]
fn the_requests_play_out_against_a_fake_player() {
    let (mut world, mut rx) = fake_world();
    let deny_after = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        advance_ticks(world, 99);
        assert!(drain(rx).is_empty(), "not before ten seconds");
        advance_ticks(world, 1);
        drain(rx)
    };

    crate::game_loop::party::handle_request_join_party(&mut world, 1, &join_party_body("EVI", 0));
    assert_eq!(
        drain(&mut rx),
        vec![sm(sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY, &[text("Evi")])]
    );
    crate::game_loop::party::handle_request_join_party(&mut world, 1, &join_party_body("evi", 0));
    assert_eq!(
        drain(&mut rx),
        vec![
            sm(sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY, &[text("Evi")]),
            sm(sm_ids::WAITING_FOR_ANOTHER_REPLY, &[]),
        ]
    );
    assert_eq!(
        deny_after(&mut world, &mut rx),
        vec![sm(sm_ids::THE_PARTY_HAS_DISPERSED, &[])]
    );

    let mut w = PacketWriter::new();
    w.write_i32(0);
    w.write_string("evi");
    crate::game_loop::social::chat::block_list::handle_request_block(
        &mut world,
        1,
        &w.into_bytes(),
    );
    assert_eq!(
        drain(&mut rx),
        vec![sm(
            sm_ids::S1_HAS_BEEN_ADDED_TO_YOUR_IGNORE_LIST,
            &[text("Evi")]
        )]
    );

    crate::game_loop::social::friends::handle_request_friend_invite(
        &mut world,
        1,
        &name_body("evi"),
    );
    assert_eq!(
        drain(&mut rx),
        vec![sm(
            sm_ids::YOU_VE_REQUESTED_C1_TO_BE_ON_YOUR_FRIENDS_LIST,
            &[text("evi")]
        )],
        "the name as typed"
    );
    assert_eq!(
        deny_after(&mut world, &mut rx),
        vec![sm(
            sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND_TO_YOUR_FRIENDS_LIST,
            &[]
        )]
    );

    let mut w = PacketWriter::new();
    w.write_string("evi");
    w.write_i32(0);
    duel::handle_request_duel_start(&mut world, 1, &w.into_bytes());
    assert_eq!(
        drain(&mut rx),
        vec![sm(sm_ids::C1_HAS_BEEN_CHALLENGED_TO_A_DUEL, &[text("Evi")])]
    );
    assert_eq!(
        deny_after(&mut world, &mut rx),
        vec![sm(
            sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &[text("Evi")]
        )]
    );

    crate::game_loop::commerce::trade::handle_request(&mut world, 1, &int_body(EVI_OID));
    assert_eq!(
        drain(&mut rx),
        vec![sm(
            sm_ids::YOU_HAVE_REQUESTED_A_TRADE_WITH_C1,
            &[text("Evi")]
        )]
    );
    assert_eq!(
        deny_after(&mut world, &mut rx),
        vec![sm(
            sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE,
            &[text("Evi")]
        )]
    );

    crate::game_loop::combat::target::set_ref(&mut world, ME, Some(EVI_OID));
    crate::game_loop::social::couple_action::use_couple_social(&mut world, 1, ME, 16);
    assert_eq!(
        drain(&mut rx),
        vec![sm(
            sm_ids::YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1,
            &[text("Evi")]
        )]
    );
    assert_eq!(
        deny_after(&mut world, &mut rx),
        vec![sm(sm_ids::THE_COUPLE_ACTION_WAS_DENIED, &[])]
    );
}

/// `RequestDuelStart` past 250, and `TradeRequest` past 150: out of range.
#[test]
fn a_fake_player_out_of_reach() {
    let (mut world, mut rx) = fake_world();
    world
        .objects
        .get_component_mut::<Position>(&EVI_OID)
        .unwrap()
        .x = 300;
    let mut w = PacketWriter::new();
    w.write_string("Evi");
    w.write_i32(0);
    duel::handle_request_duel_start(&mut world, 1, &w.into_bytes());
    assert_eq!(
        drain(&mut rx),
        vec![sm(
            sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE,
            &[text("Evi")]
        )]
    );
    crate::game_loop::commerce::trade::handle_request(&mut world, 1, &int_body(EVI_OID));
    assert_eq!(
        drain(&mut rx),
        vec![sm(sm_ids::YOUR_TARGET_IS_OUT_OF_RANGE, &[])]
    );
}

/// `RequestVoteNew` on a talkable fake player spends a recommendation and
/// reports what is left after it (J, fixed: Java reports one more).
#[test]
fn recommending_a_fake_player() {
    let (mut world, mut rx) = fake_world();
    world
        .objects
        .get_component_mut::<data::model::Player>(&ME)
        .unwrap()
        .rec_left = 3;
    crate::game_loop::combat::target::set_ref(&mut world, ME, Some(EVI_OID));
    crate::game_loop::character::reco::handle_request_vote_new(&mut world, 1, &int_body(EVI_OID));
    let out = drain(&mut rx);
    assert!(out.contains(&sm(
        sm_ids::YOU_HAVE_RECOMMENDED_C1_YOU_HAVE_S2_RECOMMENDATIONS_LEFT,
        &[text("Evi"), SmParam::Int(2)]
    )));
    assert!(out.contains(&server_packets::ex_vote_system_info(2, 0)));
    assert_eq!(
        world
            .objects
            .get_component::<data::model::Player>(&ME)
            .unwrap()
            .rec_left,
        2
    );
}

/// `RequestSendPost` to a talkable fake player: "has blocked you".
#[test]
fn mail_to_a_fake_player() {
    let (mut world, mut rx) = fake_world();
    world.cfg.general.allow_mail = true;
    let mut w = PacketWriter::new();
    w.write_string("EVI");
    w.write_i32(0);
    w.write_string("subject");
    w.write_string("text");
    w.write_i32(0);
    w.write_i64(0);
    crate::game_loop::mail::handle_send_post(&mut world, 1, &w.into_bytes());
    assert_eq!(
        drain(&mut rx),
        vec![sm(
            sm_ids::C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1,
            &[text("Evi")]
        )]
    );
}

/// `//fakechat`: the fake player whispers the words after its name, each
/// followed by a space, and the GM is told it went.
#[test]
fn fakechat_whispers_as_the_fake_player() {
    let (mut world, mut rx) = fake_world();
    let mut gm = ingame_player_access(&mut world, 2, 3002, 100);
    drain(&mut gm);
    drain(&mut rx);
    on_packet(&mut world, 2, build_admin("fakechat p3001 evi hello there"));
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert_eq!(
        parse_creature_say(&out[0]),
        (
            EVI_OID,
            2,
            "Evi".to_string(),
            "hello there ".to_string(),
            Some((0, 94))
        )
    );
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Your message has been sent.".to_string()]
    );
}

/// A `CharacterSelect` (or a `RequestEx2ndPasswordCheck`) before the PIN rows
/// are in opens the window once they arrive, as Java's synchronous read
/// opens it at once.
#[test]
fn the_pin_window_waits_for_the_rows() {
    use crate::game_loop::client::secondary_auth;
    let (mut world, ..) = admin_world();
    world.cfg.secondary_auth.enabled = true;
    let (out, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out, "acct", vec![dummy_char(ME, "Lobbyist")]);
    world.clients.insert(9, ClientSession::InLobby(s));

    let mut w = PacketWriter::new();
    w.write_i32(0);
    crate::game_loop::client::lobby::select::handle_character_select(
        &mut world,
        9,
        &w.into_bytes(),
    );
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
