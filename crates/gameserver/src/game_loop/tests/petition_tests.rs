//! GM petitions (G31 slice 3): submit → GM accept (the gate) → consultation
//! chat → end + feedback.

use super::*;

use crate::game_loop::moderation::petition;
use data::model::Player;
use data::model::petition::PetitionState;
use db::DbCommand;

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

pub(crate) fn petition_body(content: &str, type_id: i32) -> Vec<u8> {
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
    // The petitioner is told it was accepted; the GMs hear who filed it.
    assert!(
        has_sm(
            &drain(&mut p_rx),
            server_packets::sm_ids::YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_NRECEIPT_NO_IS_S1
        ),
        "petitioner notified"
    );
    assert!(
        drain(&mut gm_rx).iter().any(
            |p| p[0] == SAY2_OPCODE && contains_utf16(p, "P3001 has submitted a new petition.")
        ),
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

/// The page a GM reads petition `content` on, and whether the client would be
/// allowed to send `bypass` back from it.
fn viewed_petition(content: &str, bypass: &str) -> (String, bool) {
    let (mut world, _tx, _rx, _link) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut gm_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    make_gm(&mut world, 3002);
    petition::on_request_petition(&mut world, 1, &petition_body(content, 3));
    let id = *world.petitions.pending.keys().next().expect("submitted");
    drain(&mut gm_rx);

    petition::view_petition(&world, 3002, id);
    let html = drain(&mut gm_rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the petition page");
    let offered = world
        .clients
        .get(&2)
        .and_then(|cs| cs.html_actions())
        .expect("an in-game client")
        .borrow_mut()
        .validate(bypass)
        >= 0;
    (html, offered)
}

/// A button written into a petition stays text: it is no tag on the page, and
/// the GM's client may not send its command.
#[test]
fn a_button_in_a_petition_is_text() {
    const COMMAND: &str = "admin_changelvl P3001 100";
    let button = format!(r#"<button value="Accept" action="bypass {COMMAND}">"#);
    let (html, offered) = viewed_petition(&button, COMMAND);
    assert!(!offered, "the command is not one the page offers");
    assert!(!html.contains(&button), "no tag: {html}");
    assert!(html.contains(&format!(
        "&lt;button value=&quot;Accept&quot; action=&quot;bypass {COMMAND}&quot;&gt;"
    )));

    // An edit-box variable would allow every command that starts like this.
    let (_, offered) = viewed_petition(r#"<a action="bypass admin_$x">hi</a>"#, "admin_shutdown 1");
    assert!(!offered);
}

/// Ordinary text is untouched, and neither a page token nor one of the
/// client's own lookups in it is filled in.
#[test]
fn petition_text_reads_as_typed() {
    let (html, _) = viewed_petition("I'm stuck, 100% sure. Cost: $5", "");
    assert!(html.contains("I'm stuck, 100% sure. Cost: $5"));
    let (html, _) = viewed_petition("%petitioner% %text% &#57; &$1;", "");
    assert!(html.contains("%petitioner% %text% &amp;#57; &amp;$1;"));
}
