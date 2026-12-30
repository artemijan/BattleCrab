//! R7: mentoring. The offer and its answer, the checks on it, the skills,
//! buffs and mail of a new bond, the mentee's level rewards and graduation,
//! cancelling from either side, the mentor's logout timer, the lists, the
//! whisper mask, and the skill condition and target.
//!
//! Against the dist's skills and categories. Class 148
//! (Sigel Phoenix Knight) is awakened; the mentee is a level-20 Human Fighter.

use super::*;

use crate::game_loop::social::mentoring;
use data::model::components::skills::{Buffs, SkillBook};
use data::model::mail::MailType;
use network::client_packets::ex_opcodes as exop;
use network::server_packets::{opcodes, sm_ids};

const MENTOR: i32 = 8201;
const MENTEE: i32 = 8202;
const OTHER: i32 = 8203;
const MENTOR_CID: u32 = 1;
const MENTEE_CID: u32 = 2;
const OTHER_CID: u32 = 3;
const AWAKENED_CLASS: i32 = 148;

struct Fixture {
    world: World,
    db_rx: db::CmdRx,
    mentor_rx: UnboundedReceiver<bytes::Bytes>,
    mentee_rx: UnboundedReceiver<bytes::Bytes>,
}

fn set_class_and_level(world: &mut World, oid: i32, class_id: i32, level: i32) {
    let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
    p.class_id = class_id;
    p.level = level;
}

fn fixture() -> Fixture {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data.skill_data = data::dist::skills_owned();
    world.data.categories = data::CategoryData::load_from(data::DIST_GAME).into();
    world.id_pool = 0x4400_0000..0x4400_0100;
    let mentor_rx = ingame_player(&mut world, MENTOR_CID, MENTOR, 0, 0, 0);
    let mentee_rx = ingame_player(&mut world, MENTEE_CID, MENTEE, 100, 0, 0);
    set_class_and_level(&mut world, MENTOR, AWAKENED_CLASS, 90);
    set_class_and_level(&mut world, MENTEE, 0, 20);
    // `CharInfoTable`: the cancel looks the other side up by name.
    for oid in [MENTOR, MENTEE] {
        world.char_ids_by_name.insert(format!("p{oid}"), oid);
    }
    Fixture {
        world,
        db_rx,
        mentor_rx,
        mentee_rx,
    }
}

fn name_and_int(confirmed: i32, name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(confirmed);
    w.write_string(name);
    w.into_bytes()
}

fn offer(f: &mut Fixture, target: &str) {
    on_packet(
        &mut f.world,
        MENTOR_CID,
        ex_packet(exop::REQUEST_MENTEE_ADD, &name_body(target)),
    );
}

fn accept(f: &mut Fixture, mentor_name: &str) {
    on_packet(
        &mut f.world,
        MENTEE_CID,
        ex_packet(exop::CONFIRM_MENTEE_ADD, &name_and_int(1, mentor_name)),
    );
}

/// Offer, accept, and throw away the packets and DB commands that made it.
fn bond(f: &mut Fixture) {
    offer(f, "P8202");
    accept(f, "P8201");
    drain(&mut f.mentor_rx);
    drain(&mut f.mentee_rx);
    drain_db(&mut f.db_rx);
}

fn knows(world: &World, oid: i32, skill: i32) -> bool {
    world
        .objects
        .get_component::<SkillBook>(&oid)
        .is_some_and(|b| b.0.contains_key(&skill))
}

fn has_buff(world: &World, oid: i32, skill: i32) -> bool {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|b| b.skill_id == skill))
}

fn mails_to(world: &World, oid: i32) -> Vec<&data::model::mail::Message> {
    world
        .mail
        .messages
        .values()
        .filter(|m| m.receiver_id == oid && m.mail_type == MailType::MentorNpc)
        .collect()
}

fn mail_item(world: &World, message_id: i32) -> Option<(i32, i64)> {
    world
        .mail
        .attachments
        .get(&message_id)
        .and_then(|inv| inv.items().first().map(|it| (it.item_id, it.count)))
}

/// The `S1` text of a system message carrying one string parameter.
fn sm_text(pkt: &[u8]) -> String {
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    let _id = r.read_i16();
    let _count = r.read_u8();
    let _kind = r.read_u8();
    r.read_string().unwrap_or_default()
}

fn find_sm(out: &[Vec<u8>], id: i16) -> Option<&Vec<u8>> {
    out.iter()
        .find(|p| p[0] == opcodes::SYSTEM_MESSAGE && sm_id(p) == id)
}

/// `ExMentorList`: the kind and the rows' `(object id, level, online)`.
fn mentor_list(pkt: &[u8]) -> (i32, Vec<(i32, i32, i32)>) {
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    let kind = r.read_i32().unwrap();
    let _ = r.read_i32();
    let n = r.read_i32().unwrap();
    let rows = (0..n)
        .map(|_| {
            let oid = r.read_i32().unwrap();
            let _name = r.read_string();
            let _class = r.read_i32();
            let level = r.read_i32().unwrap();
            let online = r.read_i32().unwrap();
            (oid, level, online)
        })
        .collect();
    (kind, rows)
}

fn last_mentor_list(out: &[Vec<u8>]) -> Option<(i32, Vec<(i32, i32, i32)>)> {
    out.iter()
        .rev()
        .find(|p| is_ex(p, opcodes::EX_MENTOR_LIST))
        .map(|p| mentor_list(p))
}

#[test]
fn an_accepted_offer_makes_the_bond_with_its_skills_buffs_and_mail() {
    let mut f = fixture();
    offer(&mut f, "P8202");
    let mentor_out = drain(&mut f.mentor_rx);
    assert!(has_sm(
        &mentor_out,
        sm_ids::YOU_HAVE_OFFERED_TO_BECOME_S1_S_MENTOR
    ));
    let mentee_out = drain(&mut f.mentee_rx);
    let add = mentee_out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_MENTOR_ADD))
        .expect("ExMentorAdd to the mentee");
    let mut r = commons::network::PacketReader::new(&add[3..]);
    assert_eq!(r.read_string().as_deref(), Some("P8201"));
    assert_eq!(r.read_i32(), Some(AWAKENED_CLASS));
    assert_eq!(r.read_i32(), Some(90));

    accept(&mut f, "P8201");
    assert!(f.world.mentoring.is_pair(MENTOR, MENTEE));
    assert!(drain_db(&mut f.db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::InsertMentee {
            char_id: MENTEE,
            mentor_id: MENTOR
        }
    )));
    let mentor_out = drain(&mut f.mentor_rx);
    let mentee_out = drain(&mut f.mentee_rx);
    assert_eq!(
        sm_text(find_sm(&mentor_out, sm_ids::FROM_NOW_ON_S1_WILL_BE_YOUR_MENTEE).unwrap()),
        "P8202"
    );
    assert_eq!(
        sm_text(find_sm(&mentee_out, sm_ids::FROM_NOW_ON_S1_WILL_BE_YOUR_MENTOR).unwrap()),
        "P8201"
    );
    assert_eq!(
        last_mentor_list(&mentor_out),
        Some((1, vec![(MENTEE, 20, 1)]))
    );
    assert_eq!(
        last_mentor_list(&mentee_out),
        Some((2, vec![(MENTOR, 90, 1)]))
    );

    for s in [9376, 9377, 9378] {
        assert!(knows(&f.world, MENTOR, s), "mentor skill {s}");
    }
    assert!(knows(&f.world, MENTEE, 9379));
    assert!(has_buff(&f.world, MENTOR, 9256));
    for s in [9233, 9227, 9228, 9230, 9231, 17082, 17083, 17084] {
        assert!(has_buff(&f.world, MENTEE, s), "mentee buff {s}");
    }
    let mails = mails_to(&f.world, MENTEE);
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].subject, "Congratulations on becoming a mentee.");
    assert_eq!(mail_item(&f.world, mails[0].id), Some((34759, 1)));
}

#[test]
fn a_declined_offer_tells_both_sides() {
    let mut f = fixture();
    offer(&mut f, "P8202");
    drain(&mut f.mentor_rx);
    drain(&mut f.mentee_rx);
    on_packet(
        &mut f.world,
        MENTEE_CID,
        ex_packet(exop::CONFIRM_MENTEE_ADD, &name_and_int(0, "P8201")),
    );
    assert!(!f.world.mentoring.is_mentee(MENTEE));
    let mentee_out = drain(&mut f.mentee_rx);
    assert_eq!(
        sm_text(find_sm(&mentee_out, sm_ids::YOU_HAVE_DECLINED_S1_S_MENTORING_OFFER).unwrap()),
        "P8201"
    );
    let mentor_out = drain(&mut f.mentor_rx);
    assert_eq!(
        sm_text(find_sm(&mentor_out, sm_ids::S1_HAS_DECLINED_BECOMING_YOUR_MENTEE).unwrap()),
        "P8202"
    );
}

#[test]
fn the_offer_is_refused_in_javas_order() {
    let mut f = fixture();
    // Not awakened.
    set_class_and_level(&mut f.world, MENTOR, 0, 90);
    offer(&mut f, "P8202");
    assert!(has_sm(
        &drain(&mut f.mentor_rx),
        sm_ids::YOU_MUST_AWAKEN_IN_ORDER_TO_BECOME_A_MENTOR
    ));
    set_class_and_level(&mut f.world, MENTOR, AWAKENED_CLASS, 90);

    // Oneself.
    offer(&mut f, "P8201");
    assert!(has_sm(
        &drain(&mut f.mentor_rx),
        sm_ids::YOU_CANNOT_BECOME_YOUR_OWN_MENTEE
    ));

    // Too high.
    set_class_and_level(&mut f.world, MENTEE, 0, 86);
    offer(&mut f, "P8202");
    assert!(has_sm(
        &drain(&mut f.mentor_rx),
        sm_ids::S1_IS_ABOVE_LEVEL_85_AND_CANNOT_BECOME_A_MENTEE
    ));
    set_class_and_level(&mut f.world, MENTEE, 0, 20);

    // Three mentees already.
    for m in [9001, 9002, 9003] {
        f.world.mentoring.add(MENTOR, m);
    }
    offer(&mut f, "P8202");
    assert!(has_sm(
        &drain(&mut f.mentor_rx),
        sm_ids::A_MENTOR_CAN_HAVE_UP_TO_3_MENTEES_AT_THE_SAME_TIME
    ));
    for m in [9001, 9002, 9003] {
        f.world.mentoring.remove(MENTOR, m);
    }

    // Someone else's mentee.
    f.world.mentoring.add(9004, MENTEE);
    offer(&mut f, "P8202");
    assert!(has_sm(
        &drain(&mut f.mentor_rx),
        sm_ids::S1_ALREADY_HAS_A_MENTOR
    ));
    f.world.mentoring.remove(9004, MENTEE);

    // A penalty: days, hours and minutes left.
    let until = commons::util::now_millis() + 86_400_000 + 2 * 3_600_000 + 5 * 60_000 + 30_000;
    crate::game_loop::helpers::set_player_var(
        &mut f.world,
        MENTOR,
        "Mentor-Penalty-8201",
        until.to_string(),
    );
    offer(&mut f, "P8202");
    let out = drain(&mut f.mentor_rx);
    let sm = find_sm(
        &out,
        sm_ids::YOU_CAN_BOND_WITH_A_NEW_MENTEE_IN_S1_D_S2_HR_S3_MIN,
    )
    .expect("penalty message");
    let mut r = commons::network::PacketReader::new(&sm[1..]);
    let _ = (r.read_i16(), r.read_u8());
    let mut ints = Vec::new();
    for _ in 0..3 {
        let _kind = r.read_u8();
        ints.push(r.read_i32().unwrap());
    }
    assert_eq!(ints, vec![1, 2, 5]);
    assert!(
        drain(&mut f.mentee_rx)
            .iter()
            .all(|p| !is_ex(p, opcodes::EX_MENTOR_ADD))
    );
}

/// `checkLevelForReward`: a level of the table mails its own amount of
/// Mentee's Marks to the mentor, once.
#[test]
fn a_mentee_level_mails_the_mentor_coins_once() {
    let mut f = fixture();
    f.world.data.mentor_coins =
        data::mentor_coins::MentorCoins([(10, 7), (12, 3)].into_iter().collect()).into();
    bond(&mut f);
    set_class_and_level(&mut f.world, MENTEE, 0, 9);
    crate::game_loop::death::add_level(&mut f.world, MENTEE, 9, 10);
    let mails = mails_to(&f.world, MENTOR);
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].subject, "Mentee coin from Mentee leveling");
    assert!(mails[0].content.contains("P8202 has reached level 10"));
    assert_eq!(mail_item(&f.world, mails[0].id), Some((33804, 7)));

    // Down and back up: the level was already paid.
    set_class_and_level(&mut f.world, MENTEE, 0, 9);
    crate::game_loop::death::add_level(&mut f.world, MENTEE, 9, 10);
    assert_eq!(mails_to(&f.world, MENTOR).len(), 1);
    // A level not in the table pays nothing.
    crate::game_loop::death::add_level(&mut f.world, MENTEE, 10, 11);
    assert_eq!(mails_to(&f.world, MENTOR).len(), 1);
    // The next one that is pays what its own row says.
    crate::game_loop::death::add_level(&mut f.world, MENTEE, 11, 12);
    let mails = mails_to(&f.world, MENTOR);
    assert_eq!(mails.len(), 2);
    let second = mails
        .iter()
        .find(|m| m.content.contains("P8202 has reached level 12"))
        .expect("the level 12 mail");
    assert_eq!(mail_item(&f.world, second.id), Some((33804, 3)));
}

#[test]
fn passing_level_85_graduates_the_mentee() {
    let mut f = fixture();
    bond(&mut f);
    set_class_and_level(&mut f.world, MENTEE, 0, 85);
    crate::game_loop::death::add_level(&mut f.world, MENTEE, 85, 86);

    assert!(!f.world.mentoring.is_mentee(MENTEE));
    assert!(drain_db(&mut f.db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteMentee {
            mentor_id: MENTOR,
            char_id: MENTEE
        }
    )));
    assert!(!knows(&f.world, MENTEE, 9379));
    assert!(!has_buff(&f.world, MENTEE, 9233));
    assert!(!has_buff(&f.world, MENTOR, 9256), "no mentee left online");
    let penalty: i64 =
        crate::game_loop::helpers::player_var(&f.world, MENTOR, "Mentor-Penalty-8201")
            .unwrap()
            .parse()
            .unwrap();
    let left = penalty - commons::util::now_millis();
    assert!((86_000_000..=86_400_000).contains(&left), "one day: {left}");

    let mentee_out = drain(&mut f.mentee_rx);
    // F104: the mentor's name.
    assert_eq!(
        sm_text(
            find_sm(
                &mentee_out,
                sm_ids::YOUR_MENTOR_MENTEE_RELATIONSHIP_WITH_YOUR_MENTOR_S1_HAS_ENDED_AS_YOU_ARE_AN_AWAKENED_CHARACTER_OF_LV_85_OR_ABOVE_YOU_CAN_NO_LONGER_BE_PAIRED_WITH_A_MENTOR
            )
            .unwrap()
        ),
        "P8201"
    );
    assert_eq!(last_mentor_list(&mentee_out), Some((0, vec![])));
    let mentor_out = drain(&mut f.mentor_rx);
    assert!(has_sm(
        &mentor_out,
        sm_ids::S1_HAS_AWAKENED_AND_THE_MENTOR_MENTEE_RELATIONSHIP_HAS_ENDED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_ONE_DAY_AFTER_THE_MENTEE_S_GRADUATION
    ));
    assert_eq!(last_mentor_list(&mentor_out), Some((1, vec![])));
    let cert = mails_to(&f.world, MENTEE)
        .into_iter()
        .find(|m| m.subject == "Congratulations on your graduation")
        .expect("certificate mail");
    assert_eq!(mail_item(&f.world, cert.id), Some((33800, 1)));
}

#[test]
fn awakening_graduates_the_mentee() {
    let mut f = fixture();
    bond(&mut f);
    set_class_and_level(&mut f.world, MENTEE, AWAKENED_CLASS, 85);
    mentoring::on_profession_change(&mut f.world, MENTEE);
    assert!(!f.world.mentoring.is_mentee(MENTEE));
}

#[test]
fn a_mentee_who_cancels_ends_the_bond_and_takes_the_mentor_skills() {
    let mut f = fixture();
    bond(&mut f);
    on_packet(
        &mut f.world,
        MENTEE_CID,
        ex_packet(exop::REQUEST_MENTOR_CANCEL, &name_and_int(1, "P8201")),
    );
    assert!(!f.world.mentoring.is_mentor(MENTOR));
    // F103: the last mentee gone, the mentor's skills go too.
    for s in [9376, 9377, 9378] {
        assert!(!knows(&f.world, MENTOR, s));
    }
    assert!(!knows(&f.world, MENTEE, 9379));
    assert!(!has_buff(&f.world, MENTEE, 9227));
    assert!(!has_buff(&f.world, MENTOR, 9256));
    // Two days.
    let penalty: i64 =
        crate::game_loop::helpers::player_var(&f.world, MENTOR, "Mentor-Penalty-8201")
            .unwrap()
            .parse()
            .unwrap();
    assert!(penalty - commons::util::now_millis() > 172_000_000);
    // F106: the mentor hears the mentee's name.
    let mentor_out = drain(&mut f.mentor_rx);
    assert_eq!(
        sm_text(
            find_sm(
                &mentor_out,
                sm_ids::THE_MENTORING_RELATIONSHIP_WITH_S1_HAS_BEEN_CANCELED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_TWO_DAYS
            )
            .unwrap()
        ),
        "P8202"
    );
}

#[test]
fn a_mentee_cancelling_with_the_mentor_offline_saves_the_penalty() {
    let mut f = fixture();
    bond(&mut f);
    store_and_remove_player(&mut f.world, MENTOR);
    drain_db(&mut f.db_rx);
    on_packet(
        &mut f.world,
        MENTEE_CID,
        ex_packet(exop::REQUEST_MENTOR_CANCEL, &name_and_int(1, "P8201")),
    );
    assert!(!f.world.mentoring.is_mentee(MENTEE));
    // F108: written for the offline mentor.
    assert!(drain_db(&mut f.db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreCharVar { char_id: MENTOR, var, .. } if var == "Mentor-Penalty-8201"
    )));
}

#[test]
fn a_mentor_who_cancels_messages_with_the_mentee_name() {
    let mut f = fixture();
    bond(&mut f);
    on_packet(
        &mut f.world,
        MENTOR_CID,
        ex_packet(exop::REQUEST_MENTOR_CANCEL, &name_and_int(1, "P8202")),
    );
    assert!(!f.world.mentoring.is_mentee(MENTEE));
    assert!(!knows(&f.world, MENTOR, 9376));
    let mentee_out = drain(&mut f.mentee_rx);
    assert_eq!(last_mentor_list(&mentee_out), Some((0, vec![])));
    let mentor_out = drain(&mut f.mentor_rx);
    assert!(has_sm(
        &mentor_out,
        sm_ids::THE_MENTORING_RELATIONSHIP_WITH_S1_HAS_BEEN_CANCELED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_TWO_DAYS
    ));
    // Unconfirmed does nothing (the cancel's penalty lifted first).
    crate::game_loop::helpers::unset_player_var(&mut f.world, MENTOR, "Mentor-Penalty-8201");
    bond(&mut f);
    assert!(f.world.mentoring.is_pair(MENTOR, MENTEE));
    on_packet(
        &mut f.world,
        MENTOR_CID,
        ex_packet(exop::REQUEST_MENTOR_CANCEL, &name_and_int(0, "P8202")),
    );
    assert!(f.world.mentoring.is_pair(MENTOR, MENTEE));
}

#[test]
fn the_mentor_logging_out_takes_the_guidance_after_five_minutes() {
    let mut f = fixture();
    bond(&mut f);
    store_and_remove_player(&mut f.world, MENTOR);
    let mentee_out = drain(&mut f.mentee_rx);
    assert!(has_sm(&mentee_out, sm_ids::YOUR_MENTOR_S1_HAS_DISCONNECTED));
    assert_eq!(
        last_mentor_list(&mentee_out),
        Some((2, vec![(MENTOR, 90, 1)]))
    );
    assert!(has_buff(&f.world, MENTEE, 9233), "kept for five minutes");

    let seq = *f.world.mentoring.removal_timers.get(&MENTOR).unwrap();
    mentoring::handle_remove_buffs(&mut f.world, MENTOR, seq);
    assert!(!has_buff(&f.world, MENTEE, 9233));
    assert!(has_buff(&f.world, MENTEE, 9227), "the songs stay");
    assert_eq!(
        last_mentor_list(&drain(&mut f.mentee_rx)),
        Some((2, vec![(MENTOR, 90, 0)]))
    );
}

#[test]
fn the_mentor_back_in_time_cancels_the_timer() {
    let mut f = fixture();
    bond(&mut f);
    store_and_remove_player(&mut f.world, MENTOR);
    let seq = *f.world.mentoring.removal_timers.get(&MENTOR).unwrap();
    let mut rx = ingame_player(&mut f.world, MENTOR_CID, MENTOR, 0, 0, 0);
    set_class_and_level(&mut f.world, MENTOR, AWAKENED_CLASS, 90);
    mentoring::on_enter_world(&mut f.world, MENTOR);
    assert!(f.world.mentoring.removal_timers.is_empty());
    mentoring::handle_remove_buffs(&mut f.world, MENTOR, seq);
    assert!(has_buff(&f.world, MENTEE, 9233));
    // Login gives the skills and, with a mentee online, the mentor's buff.
    assert!(knows(&f.world, MENTOR, 9376));
    assert!(has_buff(&f.world, MENTOR, 9256));
    assert!(has_sm(
        &drain(&mut f.mentee_rx),
        sm_ids::YOUR_MENTOR_S1_HAS_CONNECTED
    ));
    assert_eq!(
        last_mentor_list(&drain(&mut rx)),
        Some((1, vec![(MENTEE, 20, 1)]))
    );
}

#[test]
fn a_mentee_logging_in_with_the_mentor_online_gets_buffs_and_skill() {
    let mut f = fixture();
    bond(&mut f);
    store_and_remove_player(&mut f.world, MENTEE);
    let mentor_out = drain(&mut f.mentor_rx);
    assert!(has_sm(&mentor_out, sm_ids::YOUR_MENTEE_S1_HAS_DISCONNECTED));
    assert!(!has_buff(&f.world, MENTOR, 9256), "the only mentee left");

    let _rx = ingame_player(&mut f.world, MENTEE_CID, MENTEE, 100, 0, 0);
    set_class_and_level(&mut f.world, MENTEE, 0, 20);
    mentoring::on_enter_world(&mut f.world, MENTEE);
    assert!(knows(&f.world, MENTEE, 9379));
    assert!(has_buff(&f.world, MENTEE, 9233));
    assert!(has_buff(&f.world, MENTEE, 17084));
    assert!(has_buff(&f.world, MENTOR, 9256));
    assert!(has_sm(
        &drain(&mut f.mentor_rx),
        sm_ids::YOUR_MENTEE_S1_HAS_CONNECTED
    ));
}

#[test]
fn an_awakened_player_with_no_mentee_lists_as_a_mentor() {
    let mut f = fixture();
    on_packet(
        &mut f.world,
        MENTOR_CID,
        ex_packet(exop::REQUEST_MENTOR_LIST, &[]),
    );
    assert_eq!(
        last_mentor_list(&drain(&mut f.mentor_rx)),
        Some((1, vec![]))
    );
    on_packet(
        &mut f.world,
        MENTEE_CID,
        ex_packet(exop::REQUEST_MENTOR_LIST, &[]),
    );
    assert_eq!(
        last_mentor_list(&drain(&mut f.mentee_rx)),
        Some((0, vec![]))
    );
}

#[test]
fn the_waiting_list_holds_free_unawakened_players_in_range() {
    let mut f = fixture();
    let _rx = ingame_player(&mut f.world, OTHER_CID, OTHER, 200, 0, 0);
    set_class_and_level(&mut f.world, OTHER, 0, 50);
    let mut body = PacketWriter::new();
    body.write_i32(1);
    body.write_i32(10);
    body.write_i32(60);
    on_packet(
        &mut f.world,
        MENTOR_CID,
        ex_packet(exop::REQUEST_MENTEE_WAITING_LIST, &body.into_bytes()),
    );
    let out = drain(&mut f.mentor_rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, opcodes::LIST_MENTEE_WAITING))
        .unwrap();
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i32(), Some(2), "the mentee and the other");
    assert_eq!(r.read_i32(), Some(2));

    // Page 2 is empty (F107), and a bonded mentee drops off.
    bond(&mut f);
    let mut body = PacketWriter::new();
    body.write_i32(2);
    body.write_i32(10);
    body.write_i32(60);
    on_packet(
        &mut f.world,
        MENTOR_CID,
        ex_packet(exop::REQUEST_MENTEE_WAITING_LIST, &body.into_bytes()),
    );
    let out = drain(&mut f.mentor_rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, opcodes::LIST_MENTEE_WAITING))
        .unwrap();
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i32(), Some(1));
    assert_eq!(r.read_i32(), Some(0));
}

#[test]
fn a_whisper_between_mentor_and_mentee_carries_the_mentor_bit() {
    let mut f = fixture();
    bond(&mut f);
    on_packet(
        &mut f.world,
        MENTEE_CID,
        [vec![cop::SAY2], say2_body("hi", 2, Some("P8201"))].concat(),
    );
    let out = drain(&mut f.mentor_rx);
    let (.., tail) = parse_creature_say(&out[0]);
    assert_eq!(tail, Some((0x04, 20)));
}

#[test]
fn the_condition_and_target_follow_the_bond() {
    let mut f = fixture();
    let harmony = f.world.data.skill_data.get(9376, 1).unwrap().clone();
    assert!(
        crate::game_loop::skills::conditions::check_cast(&f.world, MENTOR, &harmony, MENTEE)
            .is_err()
    );
    assert_eq!(
        crate::game_loop::skills::cast::target::my_mentor(&f.world, MENTEE),
        None
    );
    bond(&mut f);
    assert!(
        crate::game_loop::skills::conditions::check_cast(&f.world, MENTOR, &harmony, MENTEE)
            .is_ok()
    );
    assert!(
        crate::game_loop::skills::conditions::check_cast(&f.world, MENTEE, &harmony, MENTOR)
            .is_err()
    );
    assert_eq!(
        crate::game_loop::skills::cast::target::my_mentor(&f.world, MENTEE),
        Some(MENTOR)
    );
}

#[test]
fn the_mentoring_skills_and_buffs_are_never_saved() {
    let mut f = fixture();
    f.world.cfg.character.store_skill_cooltime = true;
    bond(&mut f);
    let save = build_save_data(&f.world, MENTEE).unwrap();
    assert!(!save.skills.iter().any(|(id, ..)| *id == 9379));
    assert!(
        !save
            .skill_buffs
            .iter()
            .any(|b| b.skill_id == 9233 || b.skill_id == 9227)
    );
    let save = build_save_data(&f.world, MENTOR).unwrap();
    assert!(
        !save
            .skills
            .iter()
            .any(|(id, ..)| (9376..=9378).contains(id))
    );
}

/// The Mentor Guide's exchange: an awakened player of level 85 gives one
/// Mentee Certificate for 40 Diplomas. Whoever misses any of the three gets
/// the refusal page and keeps what they have.
#[test]
fn the_mentor_guide_trades_a_certificate_for_diplomas() {
    const GUIDE: i32 = 900_001;
    const CERTIFICATE: i32 = 33800;
    const DIPLOMA: i32 = 33805;
    for (certificates, level, class_id, traded) in [
        (2, 85, AWAKENED_CLASS, true),
        (0, 85, AWAKENED_CLASS, false),
        (2, 84, AWAKENED_CLASS, false),
        (2, 85, 88, false),
    ] {
        let case = format!("{certificates} certificates, level {level}, class {class_id}");
        let (mut world, _db_rx, _link_rx) = quest_test_world();
        world
            .data
            .categories
            .insert_for_test("SIXTH_CLASS_GROUP", &[AWAKENED_CLASS]);
        add_quest_items(
            &mut world,
            &[
                (CERTIFICATE, "Mentee Certificate", false),
                (DIPLOMA, "Diploma", false),
            ],
        );
        add_test_npc(&mut world, GUIDE, 33587, "Folk", 5, 20, 0, 0);
        let mut rx = ingame_player(&mut world, MENTOR_CID, MENTOR, 0, 0, 0);
        set_class_and_level(&mut world, MENTOR, class_id, level);
        if certificates > 0 {
            inventory::add_inventory_item(&mut world, MENTOR, CERTIFICATE, certificates);
        }
        // The guide's first page, then the button on its third.
        first_talk(&mut world, MENTOR, GUIDE);
        drain(&mut rx);
        handle_request_bypass_to_server(
            &mut world,
            MENTOR_CID,
            &bypass_body("Script MentorGuide exchange"),
        );

        let (left, diplomas) = if traded {
            (certificates - 1, 40)
        } else {
            (certificates, 0)
        };
        assert_eq!(item_count(&world, MENTOR, CERTIFICATE), left, "{case}");
        assert_eq!(item_count(&world, MENTOR, DIPLOMA), diplomas, "{case}");
        let page = served_any_html(&mut rx);
        let refusal = dist_page("data/scripts/ai/others/MentorGuide/33587-04.htm", GUIDE);
        assert_eq!(page, (!traded).then_some(refusal), "{case}");
    }
}
