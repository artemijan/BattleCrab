//! The anti-bot captcha (`CaptchaManager`, `CaptchaRequest`).

use super::*;
use crate::game_loop::character::captcha;
use crate::model::components::player::{AutoPlaySettings, CaptchaRequest};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const ME: i32 = 5901;
const MOB: i32 = 0x5400_1000;
const MOB_ID: i32 = 990_001;
/// 2026-11-04 10:15:20.123 UTC.
const NOW: i64 = 1_793_787_320_123;

fn captcha_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.cfg.captcha = crate::config::CaptchaConfig {
        enabled: true,
        kill_counter: 2,
        kill_counter_randomization: 1,
        validation_minutes: 2,
        ..Default::default()
    };
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    register_npc(&mut world, MOB_ID, "Monster", 10);
    let (npc, extra) = model::npc::Npc::for_test(MOB, MOB_ID, 100, 0, 0, 5000, 10);
    world.objects.spawn(MOB, (npc, extra));
    (world, rx)
}

fn request(world: &World) -> Option<CaptchaRequest> {
    world.objects.get_component::<CaptchaRequest>(&ME).copied()
}

fn answer_body(answer: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i64(0);
    w.write_i32(answer);
    w.into_bytes()
}

fn result_of(out: &[Vec<u8>]) -> Option<i32> {
    out.iter()
        .find(|p| is_ex(p, opcodes::EX_CAPTCHA_ANSWER_RESULT))
        .map(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()))
}

/// `ReceiveBotCaptchaImage`'s id and seconds left.
fn image_of(out: &[Vec<u8>]) -> Option<(i64, i32)> {
    out.iter()
        .find(|p| is_ex(p, opcodes::EX_CAPTCHA_IMAGE))
        .map(|p| {
            assert_eq!(p.len(), 3 + 8 + 1 + 4 + 128 + 2048);
            (
                i64::from_le_bytes(p[3..11].try_into().unwrap()),
                i32::from_le_bytes(p[12..16].try_into().unwrap()),
            )
        })
}

#[test]
fn past_the_count_a_kill_brings_a_captcha() {
    let (mut world, mut rx) = captcha_world();
    drain(&mut rx);
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    assert!(request(&world).is_none(), "2 + 0 is not under 2");
    assert!(drain(&mut rx).is_empty());
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    let req = request(&world).expect("a captcha");
    assert_eq!(req.timeout_at, NOW + 120_000);
    let out = drain(&mut rx);
    assert_eq!(image_of(&out).map(|i| i.1), Some(120));
    assert!(has_sm(
        &out,
        sm_ids::PLEASE_ENTER_THE_AUTHENTICATION_CODE_IN_TIME_TO_CONTINUE_PLAYING
    ));
    assert!(!world.captcha.monster_counter.contains_key(&ME));

    // Off, or auto-playing, nothing counts.
    world.cfg.captcha.enabled = false;
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    assert!(!world.captcha.monster_counter.contains_key(&ME));
    world.cfg.captcha.enabled = true;
    world.cfg.auto_play.enabled = true;
    world.objects.add_components(
        &ME,
        AutoPlaySettings {
            active: true,
            ..Default::default()
        },
    );
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    assert!(!world.captcha.monster_counter.contains_key(&ME));
}

#[test]
fn a_pause_restarts_the_count() {
    let (mut world, _rx) = captcha_world();
    world.cfg.captcha.kill_counter_reset = true;
    world.cfg.captcha.kill_counter_reset_time_ms = 60_000;
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    captcha::on_kill_at(&mut world, ME, MOB, NOW);
    assert_eq!(world.captcha.monster_counter.get(&ME), Some(&2));
    captcha::on_kill_at(&mut world, ME, MOB, NOW + 60_001);
    assert_eq!(world.captcha.monster_counter.get(&ME), Some(&1));
}

#[test]
fn the_right_code_clears_it() {
    let (mut world, mut rx) = captcha_world();
    // Captcha off: the answer request still starts one.
    world.cfg.captcha.enabled = false;
    captcha::handle_answer_at(&mut world, 1, &answer_body(0), NOW);
    let req = request(&world).expect("started");
    assert!(image_of(&drain(&mut rx)).is_some());
    captcha::handle_answer_at(&mut world, 1, &answer_body(req.code), NOW);
    let out = drain(&mut rx);
    assert_eq!(result_of(&out), Some(1));
    assert!(has_sm(
        &out,
        sm_ids::IDENTIFICATION_COMPLETED_HAVE_A_GOOD_TIME_WITH_LINEAGE_II_THANK_YOU
    ));
    assert!(request(&world).is_none());
    // Its timeout is spent.
    captcha::on_timeout(&mut world, ME, req.token);
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn three_wrong_codes_bring_the_penalty() {
    let (mut world, mut rx) = captcha_world();
    captcha::handle_answer_at(&mut world, 1, &answer_body(0), NOW);
    let first = request(&world).unwrap();
    drain(&mut rx);
    for left in [2i32, 1] {
        captcha::handle_answer_at(&mut world, 1, &answer_body(1), NOW + 30_000);
        let out = drain(&mut rx);
        assert_eq!(image_of(&out).map(|i| i.1), Some(90), "the time runs on");
        let sm = out
            .iter()
            .find(|p| p[0] == opcodes::SYSTEM_MESSAGE && sm_id(p) == sm_ids::WRONG_AUTHENTICATION_CODE_IF_YOU_ENTER_THE_WRONG_CODE_S1_TIME_S_THE_SYSTEM_WILL_QUALIFY_YOU_AS_A_PROHIBITED_SOFTWARE_USER_AND_CHARGE_A_PENALTY_ATTEMPTS_LEFT_S2)
            .expect("wrong code line");
        assert_eq!(sm[sm.len() - 4..], left.to_le_bytes(), "attempts left");
    }
    assert_eq!(request(&world).unwrap().token, first.token);
    captcha::handle_answer_at(&mut world, 1, &answer_body(1), NOW);
    let out = drain(&mut rx);
    assert_eq!(result_of(&out), Some(0));
    assert!(has_sm(
        &out,
        sm_ids::IF_A_USER_ENTERS_A_WRONG_AUTHENTICATION_CODE_3_TIMES_IN_A_ROW_OR_DOES_NOT_ENTER_THE_CODE_IN_TIME_THE_SYSTEM_WILL_QUALIFY_HIM_AS_A_RULE_BREAKER_AND_CHARGE_HIS_ACCOUNT_WITH_A_PENALTY_S1
    ));
    assert!(request(&world).is_none());
    assert!(crate::game_loop::skills::abnormal::has_abnormal_type(
        &world,
        ME,
        "BOT_PENALTY"
    ));
}

#[test]
fn the_timeout_punishes_only_its_own_captcha() {
    let (mut world, mut rx) = captcha_world();
    captcha::handle_answer_at(&mut world, 1, &answer_body(0), NOW);
    let req = request(&world).unwrap();
    drain(&mut rx);
    captcha::on_timeout(&mut world, ME, req.token + 1);
    assert!(drain(&mut rx).is_empty());
    captcha::on_timeout(&mut world, ME, req.token);
    assert_eq!(result_of(&drain(&mut rx)), Some(0));
    assert!(request(&world).is_none());
}

#[test]
fn a_refresh_swaps_the_image_and_avoids_the_old_id() {
    let (mut world, mut rx) = captcha_world();
    // The id draw lands on the client's id 3; the next one is taken.
    world.forced_rolls.borrow_mut().push_back(3);
    let mut w = PacketWriter::new();
    w.write_i64(3);
    captcha::handle_refresh_at(&mut world, 1, &w.into_bytes(), NOW);
    let req = request(&world).expect("started");
    assert_eq!(req.captcha_id, 4);
    assert_eq!(image_of(&drain(&mut rx)).map(|i| i.0), Some(4));
    // The same id again is the same captcha.
    let cached = world.captcha.captchas[&4].clone();
    world.forced_rolls.borrow_mut().push_back(4);
    let mut w = PacketWriter::new();
    w.write_i64(0);
    captcha::handle_refresh_at(&mut world, 1, &w.into_bytes(), NOW + 1_000);
    let again = request(&world).unwrap();
    assert_eq!((again.code, again.token), (cached.code, req.token));
}

#[test]
fn the_requests_are_dispatched() {
    let (mut world, mut rx) = captcha_world();
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_CAPTCHA_ANSWER, &answer_body(0)),
    );
    assert!(request(&world).is_some());
    let mut w = PacketWriter::new();
    w.write_i64(0);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REFRESH_CAPTCHA_IMAGE, &w.into_bytes()),
    );
    assert!(
        drain(&mut rx)
            .iter()
            .filter(|p| is_ex(p, opcodes::EX_CAPTCHA_IMAGE))
            .count()
            == 2
    );
}
