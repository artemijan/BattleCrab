//! GM petitions (G31 slice 3): submit → GM accept (the gate) → consultation
//! chat → end + feedback.

use super::*;

use crate::db::DbCommand;
use crate::game_loop::moderation::petition;
use crate::model::Player;
use crate::model::petition::PetitionState;

const SAY2_OPCODE: u8 = 0x4A; // server CreatureSay
const PETITION_VOTE_OPCODE: u8 = 0xFC;

/// Promote an online player to GM so `any_gm_online` / `is_gm` see them.
fn make_gm(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .access_level = 70;
}

fn petition_body(content: &str, type_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(content);
    w.write_i32(type_id);
    w.into_bytes()
}

fn feedback_body(rate: i32, message: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(0); // unknown
    w.write_i32(rate);
    w.write_string(message);
    w.into_bytes()
}

#[test]
fn submit_creates_a_pending_petition_and_pings_gms() {
    let (mut world, _tx, _rx, _link) = admin_world();
    let mut p_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut gm_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    drain(&mut p_rx);
    drain(&mut gm_rx);

    petition::on_request_petition(&mut world, 1, &petition_body("help me", 3));

    assert_eq!(world.petitions.pending_count(), 1);
    let (_id, pet) = world.petitions.pending.iter().next().unwrap();
    assert_eq!(pet.petitioner, 3001);
    assert_eq!(pet.state, PetitionState::Pending);
    // Petitioner got acceptance SMs; GMs got the "new petition" broadcast.
    assert!(!drain(&mut p_rx).is_empty(), "petitioner notified");
    assert!(
        has_opcode(&drain(&mut gm_rx), SAY2_OPCODE),
        "GM gets the broadcast"
    );
}

#[test]
fn submitting_needs_a_gm_online() {
    let (mut world, _tx, _rx, _link) = admin_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    assert_eq!(world.petitions.pending_count(), 0, "no GM → no petition");
}

#[test]
fn only_one_pending_petition_per_player() {
    let (mut world, _tx, _rx, _link) = admin_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _gm = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body("first", 3));
    petition::on_request_petition(&mut world, 1, &petition_body("second", 3));
    assert_eq!(world.petitions.pending_count(), 1, "the second is refused");
}

#[test]
fn gm_accept_starts_the_consultation_and_records_the_gm() {
    // The slice gate: a player files a petition and a GM answers it.
    let (mut world, _tx, _rx, _link) = admin_world();
    let mut p_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut gm_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    let id = *world.petitions.pending.keys().next().unwrap();
    drain(&mut p_rx);
    drain(&mut gm_rx);

    petition::accept_petition(&mut world, 3002, id);

    let pet = &world.petitions.pending[&id];
    assert_eq!(pet.state, PetitionState::InProcess);
    assert_eq!(pet.responder, Some(3002));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .last_petition_gm_name
            .as_deref(),
        Some("P3002"),
        "petitioner remembers the responding GM"
    );
    assert!(
        !drain(&mut p_rx).is_empty(),
        "petitioner told it was accepted"
    );
    assert!(!drain(&mut gm_rx).is_empty(), "GM gets receipt + start");
}

#[test]
fn consultation_chat_reaches_both_participants_and_is_logged() {
    let (mut world, _tx, _rx, _link) = admin_world();
    let mut p_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut gm_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    let id = *world.petitions.pending.keys().next().unwrap();
    petition::accept_petition(&mut world, 3002, id);
    drain(&mut p_rx);
    drain(&mut gm_rx);

    // Petitioner speaks on the petition channel (type 6 = PETITION_PLAYER).
    on_packet(
        &mut world,
        1,
        [vec![cop::SAY2], say2_body("are you there?", 6, None)].concat(),
    );
    assert!(
        has_opcode(&drain(&mut p_rx), SAY2_OPCODE),
        "petitioner echo"
    );
    assert!(has_opcode(&drain(&mut gm_rx), SAY2_OPCODE), "GM hears it");
    assert_eq!(world.petitions.pending[&id].log.len(), 1, "line logged");
}

#[test]
fn gm_ending_the_consultation_completes_it_and_prompts_feedback() {
    let (mut world, _tx, _rx, _link) = admin_world();
    let mut p_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _gm = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    let id = *world.petitions.pending.keys().next().unwrap();
    petition::accept_petition(&mut world, 3002, id);
    drain(&mut p_rx);

    // The GM ends the consultation (RequestPetitionCancel from a GM).
    petition::on_request_petition_cancel(&mut world, 2);

    assert!(!world.petitions.pending.contains_key(&id), "left pending");
    assert!(world.petitions.completed.contains_key(&id), "now completed");
    assert!(
        has_opcode(&drain(&mut p_rx), PETITION_VOTE_OPCODE),
        "petitioner is prompted for feedback"
    );
}

#[test]
fn feedback_after_a_consultation_is_persisted() {
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _gm = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    let id = *world.petitions.pending.keys().next().unwrap();
    petition::accept_petition(&mut world, 3002, id); // sets last_petition_gm_name
    drain_db(&mut db_rx);

    petition::on_request_petition_feedback(&mut world, 1, &feedback_body(4, "great help"));

    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            DbCommand::StorePetitionFeedback { char_name, gm_name, rate, .. }
                if char_name == "P3001" && gm_name == "P3002" && *rate == 4
        )),
        "feedback row persisted"
    );
}

#[test]
fn feedback_without_a_prior_consultation_is_dropped() {
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);
    // No last_petition_gm_name → Java drops it.
    petition::on_request_petition_feedback(&mut world, 1, &feedback_body(3, "hi"));
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::StorePetitionFeedback { .. }))
    );
}

#[test]
fn petitioner_can_cancel_a_pending_petition() {
    let (mut world, _tx, _rx, _link) = admin_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _gm = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    assert_eq!(world.petitions.pending_count(), 1);

    petition::on_request_petition_cancel(&mut world, 1);
    assert_eq!(world.petitions.pending_count(), 0, "cancelled");
}

/// The html of the last `NpcHtmlMessage` among `pkts`.
fn last_html(pkts: &[Vec<u8>]) -> Option<String> {
    let pkt = pkts
        .iter()
        .rev()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)?;
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    r.read_i32()?;
    r.read_string()
}

/// The `SystemMessage` ids among `pkts`, in order.
fn sms(pkts: &[Vec<u8>]) -> Vec<i16> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .map(|p| sm_id(p))
        .collect()
}

/// A petitioner (client 1, 3001) with a pending petition and two GMs
/// (clients 2 and 3) on the admin command path.
fn admin_petition_world() -> (
    World,
    [UnboundedReceiver<bytes::Bytes>; 3],
    i32,
    db::CmdTx,
    db::CmdRx,
) {
    let (mut world, tx, rx, _link) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let gm = ingame_player_access(&mut world, 2, 3002, 100);
    let gm2 = ingame_player_access(&mut world, 3, 3003, 100);
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    let id = *world.petitions.pending.keys().next().unwrap();
    let mut rxs = [p, gm, gm2];
    for r in &mut rxs {
        drain(r);
    }
    (world, rxs, id, tx, rx)
}

/// **`//accept_petition` answers like Java**: no id → no consultations; a
/// good id → the petitioner and the GM are told; the same GM again → already
/// in consultation; another GM → being processed.
#[test]
fn admin_accept_petition_follows_java() {
    let (mut world, [mut p_rx, mut gm_rx, mut gm2_rx], id, ..) = admin_petition_world();
    on_packet(&mut world, 2, build_admin("accept_petition"));
    assert_eq!(sms(&drain(&mut gm_rx)), vec![388]);

    on_packet(&mut world, 2, build_admin(&format!("accept_petition {id}")));
    assert_eq!(sms(&drain(&mut p_rx)), vec![406]);
    assert_eq!(sms(&drain(&mut gm_rx)), vec![389, 394]);

    on_packet(&mut world, 2, build_admin(&format!("accept_petition {id}")));
    assert_eq!(
        sms(&drain(&mut gm_rx)),
        vec![390],
        "already in consultation"
    );
    on_packet(&mut world, 3, build_admin(&format!("accept_petition {id}")));
    assert_eq!(sms(&drain(&mut gm2_rx)), vec![407], "being processed");
}

/// **`//reject_petition` always shows the list**, and a rejected petition
/// tells the petitioner in plain text.
#[test]
fn admin_reject_petition_follows_java() {
    let (mut world, [mut p_rx, mut gm_rx, _], id, ..) = admin_petition_world();
    on_packet(&mut world, 2, build_admin("reject_petition 5"));
    let pkts = drain(&mut gm_rx);
    assert_eq!(sms(&pkts), vec![393]);
    let list = last_html(&pkts).expect("the list");
    assert!(list.contains(&format!("bypass -h admin_reject_petition {id}")));
    assert!(list.contains("</td>BUG REPORT<td width=\"140\" align=right>BUG REPORT</td>"));
    assert!(list.contains("bgcolor=131210"));

    on_packet(&mut world, 2, build_admin(&format!("reject_petition {id}")));
    let pkts = drain(&mut gm_rx);
    assert!(sms(&pkts).is_empty());
    assert!(
        last_html(&pkts).is_some_and(|h| h.contains("There are no currently pending petitions."))
    );
    let pkts = drain(&mut p_rx);
    assert!(
        pkts.iter()
            .filter_map(|p| system_message_text(p))
            .any(|t| t == "Your petition was rejected. Please try again later.")
    );
    assert_eq!(
        sms(&pkts),
        vec![1987, 387],
        "the text, then the feedback prompt"
    );
}

/// **`//view_petition` fills `petition.htm`**; `//view_petitions x` is a
/// view of petition -1 and sends nothing; `//reset_petitions` refuses while
/// one is in process.
#[test]
fn admin_view_and_reset_petitions_follow_java() {
    let (mut world, [_, mut gm_rx, _], id, ..) = admin_petition_world();
    on_packet(&mut world, 2, build_admin(&format!("view_petition {id}")));
    let html = last_html(&drain(&mut gm_rx)).expect("petition.htm");
    assert!(html.contains(&format!("admin_accept_petition {id}")));
    assert!(html.contains("<font color=\"00FF00\">P3001</font>"));
    assert!(html.contains("<td>help</td>"));

    on_packet(&mut world, 2, build_admin("view_petitions x"));
    assert!(drain(&mut gm_rx).is_empty());

    on_packet(&mut world, 2, build_admin(&format!("accept_petition {id}")));
    drain(&mut gm_rx);
    on_packet(&mut world, 2, build_admin("reset_petitions"));
    assert_eq!(sms(&drain(&mut gm_rx)), vec![407]);
    assert_eq!(world.petitions.pending_count(), 1);
}

/// **`//force_peti` keeps the command's last `i`** in the text and needs a
/// player target.
#[test]
fn admin_force_peti_follows_java() {
    let (mut world, [_, mut gm_rx, _], ..) = admin_petition_world();
    world.petitions.pending.clear();
    on_packet(&mut world, 2, build_admin("force_peti hello"));
    assert_eq!(
        sms(&drain(&mut gm_rx)),
        vec![crate::network::server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET]
    );
    set_target(&mut world, 2, 3002, Some(3001));
    on_packet(&mut world, 2, build_admin("force_peti hello"));
    let pet = world.petitions.pending.values().next().expect("submitted");
    assert_eq!(pet.content, "i hello");
    assert_eq!(pet.ptype, crate::model::petition::PetitionType::Other);
    assert_eq!(pet.state, PetitionState::InProcess);
    assert_eq!(pet.responder, Some(3002));
}
