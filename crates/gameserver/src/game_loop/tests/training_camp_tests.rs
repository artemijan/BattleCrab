//! The Royal Training Camp (R11): the recruiter's dialog, entering, the leave
//! button, the payout, logging in mid-training and the daily reset.

use super::*;
use crate::game_loop::character::training_camp::{
    self as camp, TRAINING_CAMP, TRAINING_CAMP_DURATION, TRAINING_LOCATION, TrainingHolder,
};
use crate::game_loop::quests;
use crate::model::components::combat::{Immobilized, SkillsDisabled};
use crate::model::components::player::{AccountVariables, AdminFlags, InTrainingCamp, LastFolkNpc};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 7601;
const OTHER: i32 = 7602;
const RECRUITER: i32 = 4378;
const SPOT: (i32, i32, i32) = (83290, 148397, -3400);
const MINUTE: i64 = 60_000;

fn camp_world(level: i32) -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut db_rx, _l) = quest_test_world();
    world.data.experience = dist::game_data().experience.clone();
    world.cfg.training_camp = crate::config::TrainingCampConfig {
        enabled: true,
        ..Default::default()
    };
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .level = level;
    let npc = NPC_OID;
    add_test_npc(
        &mut world,
        npc,
        RECRUITER,
        "Folk",
        70,
        SPOT.0 + 50,
        SPOT.1,
        SPOT.2,
    );
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    drain_db(&mut db_rx);
    (world, db_rx, rx, npc)
}

fn event(world: &mut World, npc: i32, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script TrainingCamp {event}")),
    );
}

/// Where the character stands, `(x, y)`: a teleport settles z on the ground.
fn pos(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y)
}

const AT_SPOT: (i32, i32) = (SPOT.0, SPOT.1);
const AT_CAMP: (i32, i32) = (TRAINING_LOCATION.0, TRAINING_LOCATION.1);

fn holder(world: &World) -> Option<TrainingHolder> {
    camp::holder_of(world, PLAYER)
}

fn set_holder(world: &mut World, start_ago_ms: i64, end_ago_ms: Option<i64>) {
    let now = commons::util::now_millis();
    let h = TrainingHolder {
        object_id: PLAYER,
        class_index: 0,
        level: 40,
        start_time: now - start_ago_ms,
        end_time: end_ago_ms.map_or(-1, |e| now - e),
    };
    camp::set_holder(world, PLAYER, &h);
}

fn is_held(world: &World) -> bool {
    world.objects.has_component::<InTrainingCamp>(&PLAYER)
        && world.objects.has_component::<Immobilized>(&PLAYER)
        && world.objects.has_component::<SkillsDisabled>(&PLAYER)
        && world
            .objects
            .get_component::<AdminFlags>(&PLAYER)
            .is_some_and(|f| f.invul && f.hidden)
}

/// The recruiter greets everyone with the camp's page.
#[test]
fn the_recruiter_shows_the_camp_page() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    quests::notify_first_talk(&mut world, 1, PLAYER, npc, RECRUITER);
    assert!(any_html(&mut rx).contains("Welcome to the Royal Training Camp!"));
}

/// Level 18 is not above the minimum: every event answers "Lv. 18 or
/// above" and nothing else.
#[test]
fn a_level_18_character_is_turned_away() {
    let (mut world, _db, mut rx, npc) = camp_world(18);
    event(&mut world, npc, "enter");
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, sm_ids::LV_S1_OR_ABOVE));
    assert!(holder(&world).is_none());
    assert_eq!(pos(&world), AT_SPOT);
}

/// With the camp premium only, a character without premium gets the
/// subscription page.
#[test]
fn without_premium_the_camp_stays_shut() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    world.cfg.training_camp.premium_only = true;
    event(&mut world, npc, "enter");
    assert!(any_html(&mut rx).contains("premium subscription"));
    event(&mut world, npc, "info");
    assert!(any_html(&mut rx).contains("hasten to inform you"));
    assert!(holder(&world).is_none());
}

/// A party member can't enter.
#[test]
fn a_party_member_cannot_enter() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    let _o = ingame_player(&mut world, 2, OTHER, SPOT.0, SPOT.1, SPOT.2);
    make_party(&mut world, &[PLAYER, OTHER], LootRule::FindersKeepers);
    drain(&mut rx);
    event(&mut world, npc, "enter");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_ENTER_THE_TRAINING_CAMP_WHILE_IN_A_PARTY_OR_USING_THE_AUTOMATIC_REPLACEMENT_SYSTEM
    ));
    assert!(holder(&world).is_none());
}

/// Entering: auto shots go dark, the character is held at the camp, the
/// training is stored on the account and the admission packet sent.
#[test]
fn entering_holds_the_character_at_the_camp() {
    let (mut world, mut db_rx, mut rx, npc) = camp_world(40);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .auto_shots
        .push(1835);
    event(&mut world, npc, "enter");
    assert_eq!(pos(&world), AT_CAMP);
    assert!(is_held(&world));
    let h = holder(&world).unwrap();
    assert!(h.is_training());
    assert_eq!((h.object_id, h.class_index, h.level), (PLAYER, 0, 40));
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_TRAINING_ZONE_ADMISSION))
    );
    assert!(has_sm(
        &pkts,
        sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED
    ));
    assert!(crate::game_loop::items::auto_shots(&world, PLAYER).is_empty());
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(c,
        db::DbCommand::StoreAccountVar { var, .. } if var == TRAINING_CAMP)));
    // The save keeps the spot the character entered from.
    let save = crate::game_loop::net::build_save_data(&world, PLAYER).unwrap();
    assert_eq!((save.base.x, save.base.y, save.base.z), SPOT);
}

/// The leave button ends the training, lifts the hold and sends the
/// character back (F121: the return spot is dropped, so the next save
/// writes where the character really is).
#[test]
fn the_leave_button_sends_the_character_back() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    event(&mut world, npc, "enter");
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::NOTIFY_TRAINING_ROOM_END, &[]),
    );
    assert_eq!(pos(&world), AT_SPOT);
    assert!(!world.objects.has_component::<InTrainingCamp>(&PLAYER));
    assert!(!world.objects.has_component::<Immobilized>(&PLAYER));
    assert!(!world.objects.has_component::<SkillsDisabled>(&PLAYER));
    let flags = world.objects.get_component::<AdminFlags>(&PLAYER).unwrap();
    assert!(!flags.invul && !flags.hidden);
    assert!(!holder(&world).unwrap().is_training());
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_TRAINING_ZONE_LEAVING))
    );
    assert!(camp::saved_position(&world, PLAYER).is_none());
}

/// F120: when the time runs out the training ends even if the character
/// no longer passes the entry checks.
#[test]
fn the_time_running_out_ends_it_whatever_the_checks_say() {
    let (mut world, _db, _rx, npc) = camp_world(40);
    world.cfg.training_camp.max_duration = 60;
    event(&mut world, npc, "enter");
    let _o = ingame_player(&mut world, 2, OTHER, SPOT.0, SPOT.1, SPOT.2);
    make_party(&mut world, &[PLAYER, OTHER], LootRule::FindersKeepers);
    advance_ticks(&mut world, crate::model::ticks::ms_to_ticks(61_000u64));
    assert_eq!(pos(&world), AT_SPOT);
    assert!(!holder(&world).unwrap().is_training());
}

/// An hour and a half of training: the report shows it, and the payout
/// adds the exp and sp, counts the time against the day and closes the
/// training.
#[test]
fn ninety_minutes_pay_out_once() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    set_holder(&mut world, 90 * MINUTE + 30_000, Some(0));
    let exp = camp::exp_gained(&world, 40, 90);
    assert!(exp > 0);
    // Java: (1.0 * ((90 * (expForLevel(40) * trainingRate(40))) / 300)) / 60.
    let per_level =
        world.data.experience.exp_for_level(40) as f64 * world.data.experience.training_rate(40);
    assert_eq!(exp, ((90.0 * per_level) / 300.0 / 60.0) as i64);
    let sp = camp::sp_gained(&world, exp);
    assert_eq!(sp, exp / 250);

    event(&mut world, npc, "4378-04.htm");
    let html = any_html(&mut rx);
    assert!(
        html.contains(&format!("{exp}")) && html.contains("90&nbsp;min."),
        "{html}"
    );

    let exp_before = world.objects.get_component::<Player>(&PLAYER).unwrap().exp;
    event(&mut world, npc, "calculate");
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!(p.exp - exp_before, exp);
    let pkts = drain(&mut rx);
    assert!(has_sm(
        &pkts,
        sm_ids::YOU_HAVE_COMPLETED_TRAINING_IN_THE_ROYAL_TRAINING_CAMP_AND_OBTAINED_S1_XP_AND_S2_SP
    ));
    assert!(holder(&world).is_none());
    assert_eq!(camp::duration(&world, PLAYER), 90 * 60 + 30);

    event(&mut world, npc, "calculate");
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!(p.exp - exp_before, exp, "nothing more to pay");
}

/// A training that ran under a minute pays nothing.
#[test]
fn under_a_minute_pays_nothing() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    set_holder(&mut world, 50_000, Some(0));
    event(&mut world, npc, "4378-04.htm");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_RECEIVE_REWARDS_FOR_TRAINING_IF_YOU_HAVE_TRAINED_FOR_LESS_THAN_1_MIN
    ));
}

/// The day's allowance spent, entering is refused.
#[test]
fn the_days_training_done_entering_is_refused() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    camp::set_duration(&mut world, PLAYER, 18_000);
    event(&mut world, npc, "enter");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_COMPLETED_THE_DAY_S_TRAINING
    ));
    assert!(holder(&world).is_none());
}

/// Another character on the account is training: only one may.
#[test]
fn one_character_per_account() {
    let (mut world, _db, mut rx, npc) = camp_world(40);
    let h = TrainingHolder {
        object_id: OTHER,
        class_index: 0,
        level: 40,
        start_time: 0,
        end_time: -1,
    };
    camp::set_holder(&mut world, PLAYER, &h);
    event(&mut world, npc, "enter");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ONLY_ONE_CHARACTER_PER_ACCOUNT_MAY_ENTER_AT_ANY_TIME
    ));
}

/// Logging in mid-training takes the character back to the camp with the
/// time already spent; logging in after the day's time ran out closes the
/// training at the allowance.
#[test]
fn a_login_resumes_or_closes_the_training() {
    let (mut world, _db, mut rx, _npc) = camp_world(40);
    set_holder(&mut world, 10 * MINUTE, None);
    drain(&mut rx);
    quests::notify_login(&mut world, 1, PLAYER);
    assert_eq!(pos(&world), AT_CAMP);
    assert!(is_held(&world));
    let adm = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_TRAINING_ZONE_ADMISSION))
        .unwrap();
    assert_eq!(i32::from_le_bytes(adm[3..7].try_into().unwrap()), 10);

    let (mut world, _db, mut rx, _npc) = camp_world(40);
    camp::set_duration(&mut world, PLAYER, 17_000);
    set_holder(&mut world, 20 * MINUTE, None);
    drain(&mut rx);
    quests::notify_login(&mut world, 1, PLAYER);
    assert_eq!(pos(&world), AT_SPOT);
    let h = holder(&world).unwrap();
    assert_eq!(h.end_time, h.start_time + 1_000_000);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_COMPLETED_THE_DAY_S_TRAINING
    ));
}

/// The daily reset gives everyone their day back.
#[test]
fn the_daily_reset_clears_the_days_training() {
    let (mut world, mut db_rx, _rx, _npc) = camp_world(40);
    camp::set_duration(&mut world, PLAYER, 3_000);
    drain_db(&mut db_rx);
    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, false);
    assert_eq!(camp::duration(&world, PLAYER), 0);
    let vars = world
        .objects
        .get_component::<AccountVariables>(&PLAYER)
        .unwrap();
    assert!(!vars.0.contains_key(TRAINING_CAMP_DURATION));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(c,
        db::DbCommand::DeleteAccountVarForAll { var } if var == TRAINING_CAMP_DURATION)));
}
