//! `moderation::captcha` — Java `CaptchaManager`.

use super::*;
use crate::game_loop::helpers;
use crate::game_loop::moderation::captcha;

const CID: u32 = 1;
const PLAYER: i32 = 2001;

fn world_with_captcha() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    world.cfg.captcha.enabled = true;
    world.cfg.captcha.kill_counter = 2;
    world.cfg.captcha.kill_counter_randomization = 1;
    world.cfg.captcha.validation_time = 12;
    world.cfg.captcha.attempts = 2;
    let rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 0, 0, 0);
    (world, rx)
}

fn kill(world: &mut World, times: usize) {
    for _ in 0..times {
        captcha::on_monster_killed(world, PLAYER, NPC_OID);
    }
}

fn has(packets: &[Vec<u8>], opcode: u8) -> bool {
    packets.iter().any(|p| p[0] == opcode)
}

/// `KillCounter + Rnd.get(randomization) < count`: with 2 and a roll of 0 the
/// third kill starts the check, which sends the picture and the notice.
#[test]
fn the_check_starts_past_the_kill_counter() {
    let (mut world, mut rx) = world_with_captcha();
    kill(&mut world, 2);
    assert!(world.captcha.pending.is_empty());
    assert_eq!(world.captcha.kills.get(&PLAYER), Some(&2));

    kill(&mut world, 1);
    let pending = world.captcha.pending.get(&PLAYER).expect("a check");
    assert_eq!(pending.text.len(), 5);
    assert!((19_000..=25_000).contains(&pending.crest_id));
    assert!(pending.first_window);
    assert!(
        !world.captcha.kills.contains_key(&PLAYER),
        "the count starts over"
    );
    let packets = drain(&mut rx);
    assert!(has(&packets, server_packets::opcodes::PLEDGE_CREST));
    assert!(has(&packets, server_packets::opcodes::NPC_HTML_MESSAGE));

    // Kills during a check are not counted.
    kill(&mut world, 5);
    assert!(!world.captcha.kills.contains_key(&PLAYER));
}

/// Off, nothing is counted; nor is a summon's kill its owner's.
#[test]
fn nothing_is_counted_when_it_is_off() {
    let (mut world, _rx) = world_with_captcha();
    world.cfg.captcha.enabled = false;
    kill(&mut world, 10);
    assert!(world.captcha.kills.is_empty() && world.captcha.pending.is_empty());

    world.cfg.captcha.enabled = true;
    for _ in 0..10 {
        captcha::on_monster_killed(&mut world, NPC_OID, NPC_OID);
    }
    assert!(world.captcha.kills.is_empty());
}

/// The notice's button shows the picture; the right letters, in any case and
/// with the space the button puts before them, end the check, and its timers
/// then do nothing.
#[test]
fn the_right_answer_ends_the_check() {
    let (mut world, mut rx) = world_with_captcha();
    kill(&mut world, 3);
    drain(&mut rx);
    captcha::on_bypass(&mut world, CID, PLAYER, "report_continue");
    assert!(!world.captcha.pending[&PLAYER].first_window);
    assert!(has(
        &drain(&mut rx),
        server_packets::opcodes::NPC_HTML_MESSAGE
    ));

    let answer = world.captcha.pending[&PLAYER].text.to_lowercase();
    captcha::on_bypass(&mut world, CID, PLAYER, &format!("report_ {answer}"));
    assert!(world.captcha.pending.is_empty());

    let before = maybe_position(&world, PLAYER).map(|p| (p.x, p.y));
    advance_ticks(&mut world, 120);
    assert_eq!(
        maybe_position(&world, PLAYER).map(|p| (p.x, p.y)),
        before,
        "nobody is punished for an answered check"
    );
}

/// `CaptchaAttempts = 2`: the first wrong answer shows the picture again, the
/// second is the punishment.
#[test]
fn wrong_answers_run_out() {
    let (mut world, mut rx) = world_with_captcha();
    world.cfg.captcha.punishment = 1;
    kill(&mut world, 3);
    captcha::on_bypass(&mut world, CID, PLAYER, "report_continue");
    drain(&mut rx);

    captcha::on_bypass(&mut world, CID, PLAYER, "report_ 12345");
    assert_eq!(world.captcha.pending[&PLAYER].retries, 1);
    assert!(has(
        &drain(&mut rx),
        server_packets::opcodes::NPC_HTML_MESSAGE
    ));

    captcha::on_bypass(&mut world, CID, PLAYER, "report_ 12345");
    assert!(world.captcha.pending.is_empty());
    assert!(
        helpers::client_for_player(&world, PLAYER).is_none(),
        "`Punishment = 1` is a kick"
    );
}

/// No answer in `ValidationTime` seconds is the punishment too: `2`, jail.
#[test]
fn silence_is_punished_when_the_time_is_up() {
    let (mut world, _rx) = world_with_captcha();
    world.cfg.captcha.punishment = 2;
    kill(&mut world, 3);
    advance_ticks(&mut world, 115);
    assert!(world.captcha.pending.contains_key(&PLAYER), "not yet");
    advance_ticks(&mut world, 10);
    assert!(world.captcha.pending.is_empty());
    assert!(
        world.punishments.has_punishment(
            &PLAYER.to_string(),
            crate::model::punishment::PunishmentAffect::Character,
            crate::model::punishment::PunishmentType::Jail,
        ),
        "jailed"
    );
}
