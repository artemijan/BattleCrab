//! Port of the anti-bot captcha (`managers/CaptchaManager`,
//! `CaptchaGenerator.next`, `request/CaptchaRequest` and the `captcha` client
//! packets). The image is `model::captcha`.
//!
//! With `EnableCaptcha`, each monster a player kills, not auto-playing,
//! counts. Past `KillCounter` plus a fresh `Rnd.get(KillCounterRandomization)`
//! the count restarts and the player gets a six-digit captcha and
//! `ValidationTime` minutes to type it. Three wrong answers, or the time
//! running out, cast Bot Report Status (55031) on them
//! (`BotReportTable.punishBotDueUnsolvedCaptcha`).
//!
//! Java quirks kept:
//! - The two client requests answer whether the captcha is on or not: either
//!   one without a captcha under way starts one, its timeout and penalty
//!   included.
//! - A refresh swaps the image and code but keeps the time left; a wrong
//!   answer does the same and counts.
//! - A captcha id is a random draw in `[0, made + 5)`, and an id already made
//!   is reused, image and code; a refresh only avoids the id the client
//!   sends, by taking the next one.
//! - A captcha is drawn even when the player already has one, and then
//!   thrown away.
//! - The counts are by object id and outlive a logout; the captcha itself
//!   does not.
//!
//! Not kept: a `KillCounterRandomization` of 0 or less throws in Java; here
//! it adds nothing.

use commons::network::PacketReader;

use crate::game_loop::World;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::captcha::{self, Captcha};
use crate::model::components::player::{AutoPlaySettings, CaptchaRequest};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};

/// `CaptchaRequest.MAX_ATTEMPTS`.
const MAX_ATTEMPTS: i32 = 3;

/// `CaptchaGenerator.next(previousId)`: a random id, made once and reused.
fn next_captcha(world: &mut World, previous: Option<i32>) -> Captcha {
    let made = world.captcha.captchas.len() as i32;
    let mut id = world.roll(made + 5);
    if previous == Some(id) {
        id += 1;
    }
    if let Some(c) = world.captcha.captchas.get(&id) {
        return c.clone();
    }
    let made = captcha::generate(id, &mut |bound| world.roll(bound));
    world.captcha.captchas.insert(id, made.clone());
    made
}

/// `getRemainingTime()`: whole seconds, rounded down.
fn remaining_secs(req: &CaptchaRequest, now: i64) -> i32 {
    (req.timeout_at - now).div_euclid(1000) as i32
}

fn request_of(world: &World, oid: i32) -> Option<CaptchaRequest> {
    world.objects.get_component::<CaptchaRequest>(&oid).copied()
}

/// `new CaptchaRequest(player, captcha)` and `addRequest`: the timeout armed
/// for `ValidationTime` minutes.
fn start_request(world: &mut World, oid: i32, captcha: &Captcha, now: i64) -> CaptchaRequest {
    let delay = i64::from(world.cfg.captcha.validation_minutes) * 60_000;
    let token = world.next_request_seq();
    let req = CaptchaRequest {
        captcha_id: captcha.id,
        code: captcha.code,
        count: 0,
        timeout_at: now + delay,
        token,
    };
    world.objects.add_components(&oid, req);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay),
        ScheduledTask::CaptchaTimeout {
            object_id: oid,
            token,
        },
    );
    req
}

fn send_image(world: &World, oid: i32, captcha: &Captcha, req: &CaptchaRequest, now: i64) {
    helpers::send_to_player(
        world,
        oid,
        sp::receive_bot_captcha_image(captcha.id, remaining_secs(req, now), &captcha.data),
    );
}

/// `CaptchaManager.updateCounter`, the killer's `ON_CREATURE_KILLED`.
pub(crate) fn on_kill(world: &mut World, killer: i32, target: i32) {
    on_kill_at(world, killer, target, commons::util::now_millis());
}

pub(crate) fn on_kill_at(world: &mut World, killer: i32, target: i32, now: i64) {
    let cfg = world.cfg.captcha.clone();
    if !cfg.enabled || !world.objects.has_component::<Player>(&killer) {
        return;
    }
    if !crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_monster()) {
        return;
    }
    let auto_playing = world
        .objects
        .get_component::<AutoPlaySettings>(&killer)
        .is_some_and(|s| s.active);
    if world.cfg.auto_play.enabled && auto_playing {
        return;
    }
    if cfg.kill_counter_reset {
        let previous = world
            .captcha
            .last_kill_time
            .get(&killer)
            .copied()
            .unwrap_or(now);
        if now - previous > i64::from(cfg.kill_counter_reset_time_ms) {
            world.captcha.monster_counter.insert(killer, 0);
        }
        world.captcha.last_kill_time.insert(killer, now);
    }
    let count = world
        .captcha
        .monster_counter
        .get(&killer)
        .map_or(1, |c| c + 1);
    let next = world.roll(cfg.kill_counter_randomization);
    if cfg.kill_counter + next >= count {
        world.captcha.monster_counter.insert(killer, count);
        return;
    }
    world.captcha.monster_counter.remove(&killer);
    let captcha = next_captcha(world, None);
    if request_of(world, killer).is_some() {
        return;
    }
    let req = start_request(world, killer, &captcha, now);
    send_image(world, killer, &captcha, &req, now);
    helpers::send_sm_bare_to_player(
        world,
        killer,
        sm_ids::PLEASE_ENTER_THE_AUTHENTICATION_CODE_IN_TIME_TO_CONTINUE_PLAYING,
    );
}

/// `RequestCaptchaAnswer`.
pub(crate) fn handle_answer(world: &mut World, client_id: u32, body: &[u8]) {
    handle_answer_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_answer_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let mut r = PacketReader::new(body);
    // The captcha id, unused: the request keeps it.
    let (Some(_), Some(answer)) = (r.read_i64(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(mut req) = request_of(world, oid) else {
        let captcha = next_captcha(world, None);
        let req = start_request(world, oid, &captcha, now);
        send_image(world, oid, &captcha, &req, now);
        return;
    };
    if answer == req.code {
        helpers::send_to_player(world, oid, sp::receive_bot_captcha_result(true));
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::IDENTIFICATION_COMPLETED_HAVE_A_GOOD_TIME_WITH_LINEAGE_II_THANK_YOU,
        );
        world.objects.remove_component::<CaptchaRequest>(&oid);
        return;
    }
    // `onWrongCode`.
    if req.count >= MAX_ATTEMPTS - 1 {
        crate::game_loop::moderation::bot_report::punish_bot_due_unsolved_captcha(world, oid);
        return;
    }
    let captcha = next_captcha(world, None);
    req.count += 1;
    req.captcha_id = captcha.id;
    req.code = captcha.code;
    world.objects.add_components(&oid, req);
    send_image(world, oid, &captcha, &req, now);
    helpers::send_sm_to_player(
        world,
        oid,
        sm_ids::WRONG_AUTHENTICATION_CODE_IF_YOU_ENTER_THE_WRONG_CODE_S1_TIME_S_THE_SYSTEM_WILL_QUALIFY_YOU_AS_A_PROHIBITED_SOFTWARE_USER_AND_CHARGE_A_PENALTY_ATTEMPTS_LEFT_S2,
        &[
            SmParam::Int(MAX_ATTEMPTS),
            SmParam::Int((MAX_ATTEMPTS - req.count).max(0)),
        ],
    );
}

/// `RequestRefreshCaptcha`.
pub(crate) fn handle_refresh(world: &mut World, client_id: u32, body: &[u8]) {
    handle_refresh_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_refresh_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let Some(previous) = PacketReader::new(body).read_i64() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    // `(int) _captchaId`.
    let captcha = next_captcha(world, Some(previous as i32));
    let req = match request_of(world, oid) {
        Some(mut req) => {
            req.captcha_id = captcha.id;
            req.code = captcha.code;
            world.objects.add_components(&oid, req);
            req
        }
        None => start_request(world, oid, &captcha, now),
    };
    send_image(world, oid, &captcha, &req, now);
}

/// The request's timeout: the penalty, if the captcha is still the one that
/// armed it.
pub(crate) fn on_timeout(world: &mut World, oid: i32, token: u64) {
    if request_of(world, oid).is_some_and(|r| r.token == token) {
        crate::game_loop::moderation::bot_report::punish_bot_due_unsolved_captcha(world, oid);
    }
}
