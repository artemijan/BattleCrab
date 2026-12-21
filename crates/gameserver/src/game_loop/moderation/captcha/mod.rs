//! The bot check — Java `managers.CaptchaManager` (`Custom/Captcha.ini`).
//!
//! A player who kills monsters by hand is counted; past `KillCounter` plus a
//! roll, they are sent a picture of five letters as a crest and have
//! `ValidationTime` seconds to type them. A notice comes first (every third
//! second until its button is pressed), then the picture. Too many wrong
//! answers, or none in time, is the configured punishment: to town, a kick,
//! jail or a ban.
//!
//! Two things are not Java's. Java draws a thousand pictures at boot and hands
//! them out in turn; here one is drawn when it is needed. And Java sends a
//! first, unused crest before the one it shows; that one is not sent.
//!
//! A check does not outlive the session: Java leaves it in its map and
//! punishes the logged-out object when the time is up, which moves nobody.

mod image;

use std::collections::HashMap;

use crate::enums::ChatType;
use crate::game_loop::helpers;
use crate::game_loop::moderation::punishment;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::model::Player;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::World;
use tracing::warn;

/// `CAPTCHA_WORD_LENGTH`.
const WORD_LENGTH: usize = 5;
/// `CAPTCHA_MIN_ID` / `CAPTCHA_MAX_ID`, both ends included: crest ids no clan
/// crest on a young server has reached.
const MIN_ID: i32 = 19_000;
const MAX_ID: i32 = 25_000;
/// `WINDOW_DELAY`: the notice comes back this often until it is answered.
const WINDOW_DELAY: i32 = 3;
/// `MAX_JAIL_TIME`, minutes.
const MAX_JAIL_TIME: i32 = 24 * 60;
/// What the crest packets write for `Config.SERVER_ID`; the picture's name in
/// the window has to say the same.
const CREST_SERVER_ID: i32 = 1;

/// A check awaiting its answer (`PlayerData`, with `RETRIES`' count).
#[derive(Debug, Clone)]
pub struct Pending {
    /// Only the notice has been shown.
    pub first_window: bool,
    pub text: String,
    pub crest_id: i32,
    pub retries: i32,
    /// Which check this is; its timers carry the number.
    pub seq: u64,
}

/// `CaptchaManager`'s static maps, by player object id.
#[derive(Debug, Default)]
pub struct CaptchaState {
    pub kills: HashMap<i32, i32>,
    last_kill_ms: HashMap<i32, i64>,
    pub pending: HashMap<i32, Pending>,
    jail_count: HashMap<i32, i32>,
    last_jail_ms: HashMap<i32, i64>,
    next_seq: u64,
}

/// `updateCounter`: a monster died to `killer_oid`.
pub(crate) fn on_monster_killed(world: &mut World, killer_oid: i32, monster_oid: i32) {
    let cfg = &world.cfg.captcha;
    if !cfg.enabled {
        return;
    }
    // `player instanceof Player`: a summon's kill is not its owner's.
    if !world.objects.has_component::<Player>(&killer_oid)
        || !crate::game_loop::npc::npc_template(world, monster_oid).is_some_and(|t| t.is_monster())
    {
        return;
    }
    if world.cfg.auto_play.enabled
        && crate::game_loop::automation::play::is_auto_playing(world, killer_oid)
    {
        return;
    }
    if world.captcha.pending.contains_key(&killer_oid) {
        return;
    }
    let (threshold, randomization) = (cfg.kill_counter, cfg.kill_counter_randomization);
    if cfg.kill_counter_reset {
        let reset_ms = cfg.kill_counter_reset_ms;
        let now = world.now_millis();
        let previous = world.captcha.last_kill_ms.insert(killer_oid, now);
        if now - previous.unwrap_or(now) > reset_ms {
            world.captcha.kills.insert(killer_oid, 0);
        }
    }
    let count = world.captcha.kills.get(&killer_oid).map_or(1, |c| c + 1);
    if threshold + world.roll(randomization) < count {
        world.captcha.kills.remove(&killer_oid);
        start(world, killer_oid);
    } else {
        world.captcha.kills.insert(killer_oid, count);
    }
}

/// `validationTasks`: draw the picture, send it, start the clock.
fn start(world: &mut World, player_oid: i32) {
    let text: String = (0..WORD_LENGTH)
        .map(|_| image::LETTERS[world.roll(image::LETTERS.len() as i32) as usize])
        .collect();
    let crest_id = MIN_ID + world.roll(MAX_ID - MIN_ID + 1);
    let dds = image::dds_of(&text, || world.roll_f64());
    helpers::send_to_player(
        world,
        player_oid,
        server_packets::pledge_crest(crest_id, Some(&dds)),
    );
    let seq = world.captcha.next_seq;
    world.captcha.next_seq += 1;
    world.captcha.pending.insert(
        player_oid,
        Pending {
            first_window: true,
            text,
            crest_id,
            retries: 0,
            seq,
        },
    );
    let time = world.cfg.captcha.validation_time;
    world.scheduler.schedule(
        world.tick + time.max(0) as u64 * TICKS_PER_SECOND,
        ScheduledTask::CaptchaTimeout {
            player_object_id: player_oid,
            seq,
        },
    );
    on_countdown(world, player_oid, time, seq);
}

/// `countdown.run`, `time` seconds before the end.
pub(crate) fn on_countdown(world: &mut World, player_oid: i32, time: i32, seq: u64) {
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    let pending = world
        .captcha
        .pending
        .get(&player_oid)
        .filter(|p| p.seq == seq)
        .map(|p| p.first_window);
    if pending == Some(true) && time % WINDOW_DELAY == 0 {
        pre_validation_window(world, client_id, player_oid);
    }
    match time {
        300 | 240 | 180 | 120 | 60 => helpers::send_message(
            world,
            client_id,
            &format!("{} minute(s) to enter the code.", time / 60),
        ),
        30 | 10 | 5 | 4 | 3 | 2 | 1 => helpers::send_message(
            world,
            client_id,
            &format!("{time} second(s) to enter the code!"),
        ),
        _ => {}
    }
    if time > 1 && pending.is_some() {
        world.scheduler.schedule(
            world.tick + TICKS_PER_SECOND,
            ScheduledTask::CaptchaCountdown {
                player_object_id: player_oid,
                time: time - 1,
                seq,
            },
        );
    }
}

/// `ReportCheckTask`: no answer in time.
pub(crate) fn on_timeout(world: &mut World, player_oid: i32, seq: u64) {
    if world
        .captcha
        .pending
        .get(&player_oid)
        .is_some_and(|p| p.seq == seq)
    {
        punish(world, player_oid);
    }
}

/// The session is over, and the check with it.
pub(crate) fn on_player_leave_world(world: &mut World, player_oid: i32) {
    world.captcha.pending.remove(&player_oid);
}

const HEAD: &str = "<html><title>Bot Protection</title><body><center><br><br>\
    <img src=\"L2UI_CH3.herotower_deco\" width=\"256\" height=\"32\">";

fn show(world: &World, client_id: u32, body: &str) {
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(1, &format!("{HEAD}{body}</center></body></html>")),
    );
}

fn play(world: &World, client_id: u32, sound: &str) {
    helpers::send_to_client(world, client_id, server_packets::play_sound(sound));
}

/// `preValidationWindow`: the notice. It also clears the count of wrong
/// answers, each time it is shown.
fn pre_validation_window(world: &mut World, client_id: u32, player_oid: i32) {
    if let Some(p) = world.captcha.pending.get_mut(&player_oid) {
        p.retries = 0;
    }
    show(
        world,
        client_id,
        "<br><br><font color=\"a2a0a2\">If such window appears it means server suspect,<br1>\
         that you may using cheating software.</font>\
         <br><br><font color=\"b09979\">If given answer results are incorrect or no action is \
         made server is going to punish character instantly.</font>\
         <br><br><button value=\"CONTINUE\" action=\"bypass report_continue\" width=\"100\" \
         height=\"27\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">",
    );
}

/// `validationWindow`: the picture and the answer box.
fn validation_window(world: &World, client_id: u32, crest_id: i32) {
    show(
        world,
        client_id,
        &format!(
            "<br><br><font color=\"a2a0a2\">in order to prove you are a human being<br1>you've \
             to</font> <font color=\"b09979\">enter the code from picture:</font>\
             <br><br><img src=\"Crest.pledge_crest_{CREST_SERVER_ID}_{crest_id}\" width=256 \
             height=64></td></tr><br><br><br><edit var=\"answer\" width=110>\
             <br><button value=\"Confirm\" action=\"bypass -h report_ $answer\" width=\"100\" \
             height=\"27\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"><br/>"
        ),
    );
    play(world, client_id, "SkillSound5.horror_01");
}

/// `analyseBypass`: `report_continue` from the notice, `report_ <answer>` from
/// the picture. Anything else beginning `report` is a wrong answer, as in Java.
pub(crate) fn on_bypass(world: &mut World, client_id: u32, player_oid: i32, command: &str) {
    let Some(pending) = world.captcha.pending.get_mut(&player_oid) else {
        return;
    };
    let params = command.split_once('_').map_or(command, |(_, rest)| rest);
    if params.starts_with("continue") {
        pending.first_window = false;
        let crest_id = pending.crest_id;
        validation_window(world, client_id, crest_id);
        return;
    }
    if params.trim().eq_ignore_ascii_case(&pending.text) {
        world.captcha.pending.remove(&player_oid);
        helpers::send_message(world, client_id, "Congratulations, code matches!");
        play(world, client_id, "ItemSound3.sys_sow_success");
        return;
    }
    pending.retries += 1;
    let (retries, crest_id) = (pending.retries, pending.crest_id);
    let attempts = world.cfg.captcha.attempts;
    if retries >= attempts {
        punish(world, player_oid);
    } else {
        helpers::send_message(
            world,
            client_id,
            &format!(
                "Incorrect code. You have {} more attempt(s) left.",
                attempts - retries
            ),
        );
        validation_window(world, client_id, crest_id);
        play(world, client_id, "ItemSound2.broken_key");
    }
}

/// `AdminData.broadcastToGMs(new CreatureSay(null, ChatType.ALLIANCE,
/// "Punishment", …))`.
fn tell_gms(world: &World, text: &str) {
    let say = server_packets::creature_say(0, ChatType::Alliance, "Punishment", text, None);
    let gms: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| helpers::is_gm(world, oid))
        .collect();
    for gm in gms {
        helpers::send_to_player(world, gm, say.clone());
    }
}

/// `banPunishment`.
fn punish(world: &mut World, player_oid: i32) {
    world.captcha.pending.remove(&player_oid);
    let name = helpers::player_name_or_empty(world, player_oid);
    let client_id = helpers::client_for_player(world, player_oid);
    match world.cfg.captcha.punishment {
        0 => {
            crate::game_loop::space::position::stop_movement(world, player_oid);
            crate::game_loop::death::teleport_to_town(world, player_oid, 0);
            if let Some(client_id) = client_id {
                show(
                    world,
                    client_id,
                    "<br><br><font color=\"a2a0a2\">If such window appears, it means character \
                     haven't passed through prevention system.\
                     <br><br><font color=\"b09979\">In such case character get moved to nearest \
                     town.</font>",
                );
                play(world, client_id, "ItemSound.quest_giveup");
            }
            tell_gms(world, &format!("{name} has been teleported."));
            warn!("{name}[TELEPORT] Wrong Captcha maybe boting?");
        }
        1 => {
            if client_id.is_some() {
                helpers::disconnect_player(world, player_oid);
                tell_gms(world, &format!("{name} has been kicked."));
                warn!("{name}[KICK] Wrong Captcha maybe boting?");
                return;
            }
        }
        2 => {
            if client_id.is_some() {
                jail(world, player_oid);
            }
            if let Some(client_id) = client_id {
                play(world, client_id, "EtcSound.elcroki_song_full");
            }
            tell_gms(world, &format!("{name} has been jailed."));
            warn!("{name}[JAIL] Wrong Captcha maybe boting?");
        }
        3 => {
            if client_id.is_some() {
                punishment::start_punishment(
                    world,
                    player_oid.to_string(),
                    PunishmentAffect::Character,
                    PunishmentType::Ban,
                    0,
                    "Bot Protection".to_string(),
                    "System".to_string(),
                );
            }
            tell_gms(world, &format!("{name} has been banned."));
            warn!("{name}[BAN] Wrong Captcha maybe boting?");
        }
        _ => {}
    }
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_message(world, client_id, "Unfortunately, code doesn't match.");
    }
}

/// `applyJailPunishment`: `JailTime` minutes, doubled for each jailing in the
/// last 24 hours when `DoubleJailTime` is on, a day at most; 0 is for ever.
fn jail(world: &mut World, player_oid: i32) {
    let now = world.now_millis();
    let (base, doubling) = (
        world.cfg.captcha.jail_time,
        world.cfg.captcha.double_jail_time,
    );
    let minutes = if doubling {
        let last = world
            .captcha
            .last_jail_ms
            .get(&player_oid)
            .copied()
            .unwrap_or(0);
        let count = world.captcha.jail_count.entry(player_oid).or_insert(0);
        let minutes = if now - last >= 24 * 3_600_000 {
            base
        } else {
            2i32.saturating_pow(*count as u32)
                .saturating_mul(base)
                .min(MAX_JAIL_TIME)
        };
        *count += 1;
        world.scheduler.schedule(
            world.tick + 2 * TICKS_PER_SECOND,
            ScheduledTask::CaptchaJailWarning {
                player_object_id: player_oid,
            },
        );
        minutes
    } else {
        base
    };
    let expiration = if minutes == 0 {
        0
    } else {
        now + i64::from(minutes) * 60_000
    };
    punishment::start_punishment(
        world,
        player_oid.to_string(),
        PunishmentAffect::Character,
        PunishmentType::Jail,
        expiration,
        "Bot Protection".to_string(),
        "System".to_string(),
    );
    if minutes != 0 {
        world.captcha.last_jail_ms.insert(player_oid, now);
    }
}

/// Two seconds after a doubling sentence.
pub(crate) fn on_jail_warning(world: &mut World, player_oid: i32) {
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_message(
            world,
            client_id,
            "Warning: Your next jail time will be increased.",
        );
    }
}
