//! Istina's Cavern (instances 169 and 170) — port of
//! `dist/game/data/scripts/ai/bosses/Istina/`: Istina, who cannot be killed;
//! worn down to her last percent she is bound, and the raid has half a minute
//! to charge the ballista. The more it holds, the likelier it kills her. And
//! Rumiese, who lets a command channel in.
//!
//! F229: the charge overflowed above 21.4 million points, 71% of the common
//! ballista and 7% of the extreme one, and turned into nonsense; an Istina
//! whom the ballista missed died all the same and paid like one it had hit,
//! though Rumiese says she got away; the reflection was announced but not cast
//! when it fell due during another cast, as the first one did, or on the walk;
//! and if whoever had done the most damage had left, she could not be killed
//! for anyone. A ballista nobody had charged still had one chance in a hundred.
//!
//! Java never finished it, and neither is it finished here: the three zones of
//! her Authority are not in the data, so it only warns; and her frenzy (14220),
//! the seal (14216) and her order are named in comments alone.

use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::distance::within_3d;
use crate::game_loop::space::instances;
use crate::model::components::combat::Casting;
use crate::model::npc::AggroList;
use crate::network::server_packets;

const COMMON: i32 = 169;
const EXTREME: i32 = 170;

const RUMIESE: i32 = 33151;
const RUMIESE_INSIDE: i32 = 33293;
const ERUPTION: i32 = 18919;
const BALLISTA: i32 = 19021;
const CREATION: i32 = 23125;
const ISTINA: i32 = 29195;
const ISTINA_EXTREME: i32 = 29196;

// Her skills are the same in both `<parameters>`.
const AUTHORITY: [(i32, i32); 3] = [(14212, 1), (14213, 1), (14214, 1)];
const REFRACTION: (i32, i32) = (14215, 1);
const MARK: (i32, i32) = (14218, 1);
const DEATH_BLOW: (i32, i32) = (14219, 1);
const ISTINA_ERUPTION: (i32, i32) = (14221, 1);
const ERUPTION_1: (i32, i32) = (14222, 1);
const ERUPTION_2: (i32, i32) = (14223, 1);

const CONTROL_DEVICE: i32 = 17608;
const BOX_CONTAINING_MAGIC_POWER: i32 = 30371;
const MAGIC_FILLED_BOX: i32 = 30374;

const ENTRANCE: (i32, i32, i32) = (-177119, 142292, -11266);
const BOUND: (i32, i32, i32) = (-177120, 148782, -11384);
const RUMIESE_AFTER: (i32, i32, i32) = (-177001, 147844, -11380);
const BATTLE: (i32, i32, i32) = (-177111, 146802, -11384);
const DOORS: [i32; 2] = [14220100, 14220101];

const MOVIE_KILLED: i32 = 32;
const MOVIE_ESCAPED: i32 = 33;
const MOVIE_BRIDGE: i32 = 34;

/// Points that charge the ballista to the full.
const FULL_COMMON: i64 = 30_000_000;
const FULL_EXTREME: i64 = 300_000_000;
const CHARGE_SECONDS: i32 = 30;
const UI_ISTINA: i32 = 2;

/// 1811138, red; blue and green follow.
const SOUL_STONE_IN_RED: i32 = 1811138;
const REFLECTING_SHEET: i32 = 1811148;
const BALLISTA_STARTS_IN: i32 = 1811155;
const ACID_ERUPTS: i32 = 1811156;
const START_CHARGING: i32 = 1811172;
const MARK_SHINES: i32 = 1811187;
const REPLENISH_BALLISTA: i32 = 1811347;
const TOP_CENTER: i32 = 2;
const MIDDLE_CENTER: i32 = 5;

const DEATH_TIMER: &str = "DEATH_TIMER";
const DEATH_CHECK: &str = "DEATH_CHECK_TIMER";
const REFLECT_TIMER: &str = "REFLECT_TIMER";
const REFLECT_CHECK: &str = "REFLECT_CHECK_TIMER";
const LOW_ERUPTION_TIMER: &str = "LOW_ERUPTION_TIMER";
const ERUPTION_TIMER: &str = "ERUPTION_TIMER";
const AUTHORITY_TIMER: &str = "AUTHORITY_TIMER";
/// A cast that waits for the one under way.
const CAST_TIMER: &str = "CAST_TIMER";
const FIGHT_TIMERS: [&str; 8] = [
    CAST_TIMER,
    DEATH_TIMER,
    DEATH_CHECK,
    REFLECT_TIMER,
    REFLECT_CHECK,
    LOW_ERUPTION_TIMER,
    ERUPTION_TIMER,
    AUTHORITY_TIMER,
];
const BALLISTA_START: &str = "BALLISTA_START_TIMER";
const BALLISTA_CHECK: &str = "BALLISTA_CHECK_TIMER";
const BALLISTA_END: &str = "BALLISTA_END_TIMER";
const INSTANCE_FINISH: &str = "INSTANCE_FINISH_TIMER";

/// How far the fight has come, on Istina.
const STAGE: &str = "ISTINA_STAGE";
const ERUPTION_TARGET: &str = "ERUPTION_TARGET";
// On the ballista.
const COUNTDOWN: &str = "HELP_COUNT_DOWN";
const COUNTING: &str = "COUNTING_ENABLED";
const HALF_SECOND: &str = "HALF_SECOND";
// On the instance.
const SCORE: &str = "SCORE_VAL";
const KILLER: &str = "REWARD_PLAYER";
const REWARD_DAMAGE: &str = "REWARD_DAMAGE";

// The instance's status.
const FIGHT: i32 = 1;
const CHARGING: i32 = 2;
const KILLED: i32 = 3;
const ESCAPED: i32 = 4;

pub struct IstinaCavern;

/// `Some(true)` in the extreme cavern, `None` in no cavern.
fn extreme(ctx: &QuestCtx, world: i32) -> Option<bool> {
    match ctx.instance_template(world) {
        COMMON => Some(false),
        EXTREME => Some(true),
        _ => None,
    }
}

fn charged_percent(score: i64, extreme: bool) -> i32 {
    let full = if extreme { FULL_EXTREME } else { FULL_COMMON };
    (score * 100 / full).min(100) as i32
}

fn banner(ctx: &QuestCtx, world: i32, text: i32, position: i32, time: i32, params: &[&str]) {
    ctx.instance_screen_message_npc_string(world, text, position, time, false, params);
}

/// Acid comes up within `spread` of `target`.
fn erupt(ctx: &mut QuestCtx, world: i32, target: i32, spread: i32) {
    let Some((x, y, z, heading)) = ctx.npc_location(target) else {
        return;
    };
    let aside = || ctx.roll(2 * spread + 1) - spread;
    let spot = (x + aside(), y + aside(), z, heading);
    if let Some(acid) = ctx.add_spawn(ERUPTION, spot, false, 0, world) {
        ctx.set_npc_var_int_of(acid, ERUPTION_TARGET, target);
        ctx.npc_do_cast(acid, acid, ERUPTION_1);
    }
}

/// Whom Istina hates: object id, hate, damage.
fn haters(ctx: &QuestCtx) -> Vec<(i32, f64, f64)> {
    ctx.world
        .objects
        .get_component::<AggroList>(&ctx.npc)
        .map(|list| list.0.iter().map(|(&o, a)| (o, a.hate, a.damage)).collect())
        .unwrap_or_default()
}

fn is_player(ctx: &QuestCtx, oid: i32) -> bool {
    ctx.world
        .objects
        .has_component::<crate::model::Player>(&oid)
}

impl QuestScript for IstinaCavern {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "IstinaCavern"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Istina"
    }
    fn instance_templates(&self) -> &[i32] {
        &[COMMON, EXTREME]
    }
    fn start_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RUMIESE, RUMIESE_INSIDE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RUMIESE_INSIDE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ISTINA, ISTINA_EXTREME, BALLISTA]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[ISTINA, ISTINA_EXTREME, ERUPTION]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        extreme(ctx, world)?;
        Some(format!("33293-0{}.html", ctx.instance_status(world) + 1))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id == RUMIESE {
            match event {
                "enterInstanceCommon" => ctx.enter_instance(COMMON),
                "enterInstanceExtreme" => ctx.enter_instance(EXTREME),
                _ => None,
            };
            return None;
        }
        let world = ctx.npc_instance();
        let extreme = extreme(ctx, world)?;
        if ctx.npc_id != RUMIESE_INSIDE || ctx.player_instance() != world {
            return None;
        }
        match event {
            "leaveInstance" => instances::exit(ctx.world, ctx.player),
            // Java teleports in any status.
            "battleTeleport" => {
                let (x, y, z) = BATTLE;
                teleport_player(ctx.world, ctx.player, x, y, z);
            }
            "giveDevice" => {
                let page = if give_device(ctx) {
                    "33293-06.html"
                } else {
                    "33293-07.html"
                };
                return Some(page.to_string());
            }
            "giveReward" if ctx.instance_status(world) == KILLED => {
                let paid = format!("PLAYER_{}", ctx.player);
                if ctx.npc_var_int(&paid) != 0 {
                    return Some("33293-08.html".to_string());
                }
                ctx.set_npc_var_int(&paid, 1);
                let reward = if extreme {
                    MAGIC_FILLED_BOX
                } else {
                    BOX_CONTAINING_MAGIC_POWER
                };
                ctx.give_items(reward, 1);
            }
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world = ctx.npc_instance();
        let Some(extreme) = extreme(ctx, world) else {
            return;
        };
        if ctx.npc_id == BALLISTA {
            ballista_timer(ctx, world, extreme, event);
        } else if ctx.npc_id == ERUPTION {
            cast_waiting(ctx, world);
        } else if ctx.instance_status(world) == FIGHT {
            istina_timer(ctx, world, extreme, event);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        let Some(extreme) = extreme(ctx, world) else {
            return;
        };
        if ctx.npc_id == ERUPTION {
            if skill_id == ERUPTION_1.0 {
                cast_in_turn(ctx, npc, ERUPTION_2);
            } else if skill_id == ERUPTION_2.0 {
                ctx.schedule_despawn(npc, 2000);
                if extreme && ctx.roll(100) < 30 {
                    let target = ctx.npc_var_int(ERUPTION_TARGET);
                    if let Some(spot) = ctx.npc_location(npc)
                        && let Some(creation) = ctx.add_spawn(CREATION, spot, false, 0, world)
                        && is_player(ctx, target)
                    {
                        ctx.npc_attack_player_desire(creation, target);
                    }
                }
            }
            return;
        }
        if ctx.instance_status(world) != FIGHT {
            return;
        }
        if skill_id == MARK.0 {
            if ctx.player != 0 {
                ctx.send_screen_message_npc_string(MARK_SHINES, TOP_CENTER, 4000);
            }
            ctx.add_timer(DEATH_CHECK, 10_000, npc, 0);
        } else if skill_id == REFRACTION.0 {
            ctx.npc_set_display_effect(npc, 1);
            ctx.add_timer(REFLECT_CHECK, 1000, npc, 0);
        } else if skill_id == ISTINA_ERUPTION.0 {
            let mut hated = haters(ctx);
            hated.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (target, ..) in hated.into_iter().take(5) {
                erupt(ctx, world, target, 150);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        let Some(extreme) = extreme(ctx, world) else {
            return;
        };
        if ctx.npc_id == BALLISTA {
            charge_ballista(ctx, world, extreme);
            return;
        }
        let ratio = ctx.npc_hp_ratio();
        let stage = ctx.npc_var_int(STAGE);
        match stage {
            0 => {
                ctx.set_instance_status(world, FIGHT);
                for door in DOORS {
                    ctx.open_close_instance_door(world, door, false);
                }
                ctx.npc_set_undying(npc, true);
                ctx.npc_stay_put(npc);
                ctx.add_timer(DEATH_TIMER, 3500, npc, 0);
                ctx.add_timer(REFLECT_TIMER, 3500, npc, 0);
                ctx.add_timer(LOW_ERUPTION_TIMER, 15_000, npc, 0);
            }
            1 if ratio < 0.85 => ctx.add_timer(AUTHORITY_TIMER, 3000, npc, 0),
            2 if ratio < 0.7 => {}
            3 if ratio < 0.55 => ctx.add_timer(ERUPTION_TIMER, 50_000, npc, 0),
            4 if ratio < 0.4 => {}
            5 if ratio < 0.01 => bind_istina(ctx, world),
            _ => return,
        }
        ctx.set_npc_var_int(STAGE, stage + 1);
    }
}

/// The Energy Control Device, to one who has none.
fn give_device(ctx: &mut QuestCtx) -> bool {
    if ctx.quest_items_count(CONTROL_DEVICE) > 0 {
        return false;
    }
    ctx.give_items(CONTROL_DEVICE, 1);
    true
}

/// The blow's damage, half as much again for a skill and once more for a
/// hostile one, and twice that from a fighter.
fn charge_ballista(ctx: &mut QuestCtx, world: i32, extreme: bool) {
    let score = ctx.instance_param(world, SCORE);
    if ctx.npc_var_int(COUNTING) == 0 || charged_percent(score, extreme) >= 100 {
        return;
    }
    let mut points = ctx.attack_damage();
    if let Some(skill) = ctx.attack_skill_id() {
        points *= 1.5;
        if ctx
            .world
            .data
            .skill_data
            .get(skill, 1)
            .is_some_and(|s| s.effect_point < 0)
        {
            points *= 1.5;
        }
    }
    if ctx.is_in_category("FIGHTER_GROUP") {
        points *= 2.0;
    }
    ctx.set_instance_param(world, SCORE, score + points as i64);
}

/// At her last percent: Istina is bound and the ballista comes.
fn bind_istina(ctx: &mut QuestCtx, world: i32) {
    let istina = ctx.npc;
    let range = ctx.world.cfg.character.alt_party_range;
    // Java `setPlayerRewardInfo`: the aggro list holds one entry per player,
    // so its per-player sum is the entry's own damage; a strict `>` keeps the
    // first of equal dealers. The map has no order of its own, so the walk
    // goes by object id to be the same every time. Java's `REWARD_DAMAGE`
    // (their summed damage) is the size of the final blow.
    let mut dealers: Vec<(i32, f64)> = haters(ctx)
        .into_iter()
        .filter(|&(o, _, damage)| {
            damage > 1.0 && is_player(ctx, o) && ctx.check_if_in_range(o, range, true)
        })
        .map(|(o, _, damage)| (o, damage))
        .collect();
    dealers.sort_unstable_by_key(|&(o, _)| o);
    let mut killer = 0;
    let mut most = 0.0;
    let mut total = 0.0;
    for (o, damage) in dealers {
        if damage > most {
            killer = o;
            most = damage;
        }
        total += damage;
    }
    ctx.set_instance_param(world, KILLER, i64::from(killer));
    ctx.set_instance_param(world, REWARD_DAMAGE, total as i64);
    for timer in FIGHT_TIMERS {
        ctx.cancel_timer(timer, istina, 0);
    }
    for id in [CREATION, ERUPTION] {
        for npc in ctx.instance_alive_npcs(world, id) {
            ctx.delete_npc_of(npc);
        }
    }
    ctx.set_instance_status(world, CHARGING);
    for ballista in ctx.spawn_instance_group(world, "BALLISTA") {
        ctx.npc_disable_core_ai(ballista);
        ctx.npc_set_undying(ballista, true);
        ctx.npc_set_invul(ballista, true);
        ctx.npc_set_targetable(ballista, false);
        ctx.set_npc_var_int_of(ballista, COUNTDOWN, 5);
        ctx.add_timer(BALLISTA_START, 10_000, ballista, 0);
    }
    for rumiese in ctx.instance_alive_npcs(world, RUMIESE_INSIDE) {
        ctx.npc_teleport(rumiese, RUMIESE_AFTER);
    }
    for door in DOORS {
        ctx.open_close_instance_door(world, door, true);
    }
    ctx.npc_abort_attack(istina);
    ctx.npc_disable_core_ai(istina);
    ctx.npc_teleport(istina, BOUND);
    ctx.npc_set_display_effect(istina, 3);
    ctx.npc_set_targetable(istina, false);
    ctx.play_movie_in_instance(world, MOVIE_BRIDGE);
    ctx.finish_instance(world, 15);
}

/// Whether the cast began: none does out of reach, on the walk or during
/// another.
fn begins_cast(ctx: &mut QuestCtx, target: i32, skill: (i32, i32)) -> bool {
    let npc = ctx.npc;
    let casting = |ctx: &QuestCtx| {
        ctx.world
            .objects
            .get_component::<Casting>(&npc)
            .is_some_and(|c| c.0.skill_id == skill.0)
    };
    let data = ctx.world.data.skill_data.get(skill.0, skill.1);
    let reach = data.map_or(0, |s| s.cast_range);
    if casting(ctx) || (reach > 0 && !within_3d(ctx.world, npc, target, f64::from(reach) + 100.0)) {
        return false;
    }
    ctx.npc_do_cast(npc, target, skill);
    casting(ctx)
}

/// `addSkillCastDesire`: now, or as soon as it can be.
fn cast_in_turn(ctx: &mut QuestCtx, target: i32, skill: (i32, i32)) {
    let npc = ctx.npc;
    if !begins_cast(ctx, target, skill) {
        ctx.set_npc_var_int(&format!("CAST_{}", skill.0), target);
        ctx.cancel_timer(CAST_TIMER, npc, 0);
        ctx.add_timer(CAST_TIMER, 200, npc, 0);
    }
}

/// Tries what waits, until none does.
fn cast_waiting(ctx: &mut QuestCtx, world: i32) {
    let npc = ctx.npc;
    let own = [REFRACTION, MARK, DEATH_BLOW, ISTINA_ERUPTION, ERUPTION_2];
    let mut waiting = false;
    for skill in own.into_iter().chain(AUTHORITY) {
        let key = format!("CAST_{}", skill.0);
        let target = ctx.npc_var_int(&key);
        if target == 0 {
            continue;
        }
        let gone = ctx.is_oid_dead(target)
            || crate::game_loop::helpers::instance_of(ctx.world, target) != world;
        if gone || begins_cast(ctx, target, skill) {
            ctx.set_npc_var_int(&key, 0);
        } else {
            waiting = true;
        }
    }
    if waiting {
        ctx.add_timer(CAST_TIMER, 200, npc, 0);
    }
}

fn istina_timer(ctx: &mut QuestCtx, world: i32, extreme: bool, event: &str) {
    let npc = ctx.npc;
    let hated = ctx
        .npc_most_hated(npc)
        .filter(|&h| within_3d(ctx.world, npc, h, 15_000.0));
    let tank = |ctx: &mut QuestCtx, hated: i32| {
        is_player(ctx, hated) && {
            ctx.retarget(hated);
            ctx.is_in_category("TANKER_GROUP")
        }
    };
    match event {
        CAST_TIMER => cast_waiting(ctx, world),
        DEATH_TIMER => {
            if let Some(hated) = hated {
                // A tank is marked first; anyone else is struck at once.
                let marks = tank(ctx, hated) && !ctx.is_affected_by_skill(hated, MARK.0);
                cast_in_turn(ctx, hated, if marks { MARK } else { DEATH_BLOW });
            }
            ctx.add_timer(DEATH_TIMER, 35_000, npc, 0);
        }
        DEATH_CHECK => {
            if let Some(hated) = hated
                && tank(ctx, hated)
                && ctx.is_affected_by_skill(hated, MARK.0)
            {
                cast_in_turn(ctx, hated, DEATH_BLOW);
            }
        }
        REFLECT_TIMER => {
            if !extreme {
                banner(ctx, world, REFLECTING_SHEET, TOP_CENTER, 4000, &[]);
            }
            cast_in_turn(ctx, npc, REFRACTION);
            ctx.instance_play_music(world, "Npcdialog1.istina_voice_02");
            let wait = 90_000 + ctx.roll(15_000) as u64;
            ctx.add_timer(REFLECT_TIMER, wait, npc, 0);
        }
        REFLECT_CHECK => {
            if ctx.is_affected_by_skill(npc, REFRACTION.0) {
                ctx.add_timer(REFLECT_CHECK, 1000, npc, 0);
            } else {
                ctx.npc_set_display_effect(npc, 2);
            }
        }
        LOW_ERUPTION_TIMER => {
            let distance = |ctx: &QuestCtx, oid: i32| {
                let (a, b) = (ctx.npc_location(npc), ctx.npc_location(oid));
                a.zip(b)
                    .map(|(a, b)| f64::from(a.0 - b.0).powi(2) + f64::from(a.1 - b.1).powi(2))
            };
            let nearest = haters(ctx)
                .into_iter()
                .filter_map(|(o, ..)| Some((o, distance(ctx, o)?)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((target, _)) = nearest {
                erupt(ctx, world, target, 50);
            }
            ctx.add_timer(LOW_ERUPTION_TIMER, 15_000, npc, 0);
        }
        ERUPTION_TIMER => {
            cast_in_turn(ctx, npc, ISTINA_ERUPTION);
            banner(ctx, world, ACID_ERUPTS, TOP_CENTER, 6000, &[]);
            let wait = 50_000 + ctx.roll(15_000) as u64;
            ctx.add_timer(ERUPTION_TIMER, wait, npc, 0);
        }
        AUTHORITY_TIMER => {
            let colour = ctx.roll(3);
            cast_in_turn(ctx, npc, AUTHORITY[colour as usize]);
            ctx.instance_play_music(world, "Npcdialog1.istina_voice_01");
            let text = SOUL_STONE_IN_RED + colour;
            banner(ctx, world, text, TOP_CENTER, 6000, &[]);
            let wait = 70_000 + ctx.roll(25_000) as u64;
            ctx.add_timer(AUTHORITY_TIMER, wait, npc, 0);
        }
        _ => {}
    }
}

fn ballista_timer(ctx: &mut QuestCtx, world: i32, extreme: bool, event: &str) {
    let ballista = ctx.npc;
    let charged = charged_percent(ctx.instance_param(world, SCORE), extreme);
    let istinas = if extreme { ISTINA_EXTREME } else { ISTINA };
    match event {
        BALLISTA_START => {
            let seconds = ctx.npc_var_int(COUNTDOWN);
            if seconds > 0 {
                let params = [seconds.to_string()];
                let params = [params[0].as_str()];
                banner(ctx, world, BALLISTA_STARTS_IN, MIDDLE_CENTER, 4000, &params);
                ctx.set_npc_var_int(COUNTDOWN, seconds - 1);
                ctx.add_timer(BALLISTA_START, 1000, ballista, 0);
                return;
            }
            ctx.set_npc_var_int(COUNTDOWN, CHARGE_SECONDS);
            ctx.set_npc_var_int(COUNTING, 1);
            ctx.npc_set_targetable(ballista, true);
            ctx.npc_set_invul(ballista, false);
            banner(ctx, world, START_CHARGING, MIDDLE_CENTER, 4000, &[]);
            ctx.add_timer(BALLISTA_CHECK, 1000, ballista, 0);
        }
        // Every half second; the count and the gauge every other time.
        BALLISTA_CHECK => {
            let half = ctx.npc_var_int(HALF_SECOND);
            ctx.set_npc_var_int(HALF_SECOND, 1 - half);
            let seconds = ctx.npc_var_int(COUNTDOWN);
            if half == 1 || seconds == 0 {
                for player in ctx.instance_players(world) {
                    let pkt = server_packets::ex_send_ui_event_of_type(
                        player,
                        UI_ISTINA,
                        [seconds, charged, 0, 2042, 0],
                        REPLENISH_BALLISTA,
                        &[],
                    );
                    crate::game_loop::helpers::send_to_player(ctx.world, player, pkt);
                }
                ctx.set_npc_var_int(COUNTDOWN, seconds - 1);
            }
            if seconds == 0 {
                ctx.set_npc_var_int(COUNTING, 0);
                ctx.npc_set_targetable(ballista, false);
                ctx.npc_set_invul(ballista, true);
                ctx.add_timer(BALLISTA_END, 1000, ballista, 0);
            } else {
                ctx.add_timer(BALLISTA_CHECK, 500, ballista, 0);
            }
        }
        BALLISTA_END => {
            let (movie, status, wait) = if charged > ctx.roll(100) {
                (MOVIE_KILLED, KILLED, 23_000)
            } else {
                (MOVIE_ESCAPED, ESCAPED, 22_000)
            };
            ctx.play_movie_in_instance(world, movie);
            ctx.set_instance_status(world, status);
            ctx.add_timer(INSTANCE_FINISH, wait, ballista, 0);
            // Out of sight while the movie plays.
            for istina in ctx.instance_alive_npcs(world, istinas) {
                ctx.npc_teleport(istina, ENTRANCE);
                let pkt = server_packets::delete_object(istina);
                instances::broadcast_to_instance(ctx.world, world, &pkt);
            }
        }
        INSTANCE_FINISH => {
            ctx.schedule_despawn(ballista, 3000);
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
            let inside = ctx.instance_players(world);
            let most = ctx.instance_param(world, KILLER) as i32;
            let killer = if inside.contains(&most) {
                most
            } else {
                inside.first().copied().unwrap_or(0)
            };
            for istina in ctx.instance_alive_npcs(world, istinas) {
                if ctx.instance_status(world) == KILLED {
                    ctx.npc_teleport(istina, BOUND);
                    ctx.npc_set_undying(istina, false);
                    // `istina.reduceCurrentHp(REWARD_DAMAGE, REWARD_PLAYER,
                    // null)`: the summed damage lands on her as the top
                    // dealer's blow (his damage message, his share of the
                    // reward). F229: should it leave her standing (the
                    // dealers were out of range, so the sum is small), she
                    // dies all the same.
                    let damage = ctx.instance_param(world, REWARD_DAMAGE) as f64;
                    if killer != 0 {
                        ctx.npc_reduce_current_hp(istina, damage, killer);
                    }
                    if !ctx.is_oid_dead(istina) {
                        ctx.npc_do_die(istina, killer);
                    }
                } else {
                    ctx.delete_npc_of(istina);
                }
            }
        }
        _ => {}
    }
}

/// Rumiese at the cavern's door.
pub struct Rumiese;

impl QuestScript for Rumiese {
    fn id(&self) -> i32 {
        // An NPC's pages, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Rumiese"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Istina/Rumiese"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33151.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let page = match event {
            "33151-01.html" => event,
            "giveDevice" if give_device(ctx) => "33151-02.html",
            "giveDevice" => "33151-03.html",
            _ => return None,
        };
        Some(page.to_string())
    }
}
