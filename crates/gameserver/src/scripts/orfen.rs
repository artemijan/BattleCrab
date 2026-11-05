//! `ai/bosses/Orfen`: Orfen in the Sea of Spores.
//!
//! - **The drag.** An attacker 300–1000 away has a 1-in-10 chance per hit of
//!   being taunted, teleported onto Orfen and paralysed (4064). A player
//!   casting a beneficial skill near her (within 1000) gets the same at 1 in
//!   5 (`onSkillSee`).
//! - **The leash.** Every 5 s, an Orfen dragged more than 10000 from her
//!   spawn drops her hate and walks to her fixed spawn point.
//! - The respawn window comes from `GrandBoss.ini`; a respawned Orfen
//!   appears at her fixed point, a restored one where she was saved.
//!
//! The Interlude script's half-HP relocation and its Riba Iren / Raikel Leos
//! listeners are not in Essence.
//!
//! # Java quirks kept
//!
//! - The attack taunt picks from the first three lines only
//!   (`getRandom(3)`); the fourth is reachable only from `onSkillSee`.
//! - The skill-see drag tests 2D range to the servitor when a servitor cast
//!   (Java's `isSummon`); casts reach scripts from players only here.

use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ORFEN: i32 = 29014;
const SPAWN_LOCATION: (i32, i32, i32) = (64418, 29467, -3792);
const PARALYSIS: i32 = 4064;
/// `S1_STOP_KIDDING_YOURSELF_ABOUT_YOUR_OWN_POWERLESSNESS`,
/// `S1_YOU_WILL_LEARN_WHAT_THE_TRUE_FEAR_IS`,
/// `YOU_RE_REALLY_STUPID_TO_HAVE_CHALLENGED_ME_GET_READY_S1`,
/// `S1_DO_YOU_THINK_THAT_S_GOING_TO_WORK`.
const ORFEN_MESSAGES: [i32; 4] = [1000028, 1000029, 1000030, 1000031];
const DISTANCE_CHECK_MS: u64 = 5000;
const LEASH: f64 = 10000.0;

/// Spawn at the fixed point after a respawn (`orfen_unlock` and an expired
/// timer at boot).
fn unlock(ctx: &mut QuestCtx) {
    let (x, y, z) = SPAWN_LOCATION;
    let Some(orfen) = ctx.add_spawn(ORFEN, (x, y, z, 0), false, 0, 0) else {
        return;
    };
    grand_boss::set_status(ctx.world, ORFEN, grand_boss::ALIVE);
    spawn_boss(ctx, orfen);
}

/// `spawnBoss` plus the leash timer every caller starts after it.
fn spawn_boss(ctx: &mut QuestCtx, orfen: i32) {
    grand_boss::add_boss(ctx.world, ORFEN, orfen);
    grand_boss::roar(ctx.world, orfen, "BS01_A");
    ctx.cancel_timer("DISTANCE_CHECK", orfen, 0);
    ctx.start_quest_timer_for("DISTANCE_CHECK", DISTANCE_CHECK_MS, orfen, 0, true);
}

fn is_dead(ctx: &QuestCtx, oid: i32) -> bool {
    ctx.world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid)
        .is_none_or(|v| v.dead)
}

fn dist2d(ctx: &QuestCtx, a: i32, b: i32) -> Option<f64> {
    let (ax, ay, _) = crate::game_loop::space::position::pos_of(ctx.world, a)?;
    let (bx, by, _) = crate::game_loop::space::position::pos_of(ctx.world, b)?;
    Some(f64::from(ax - bx).hypot(f64::from(ay - by)))
}

/// The taunt, the teleport onto Orfen and the paralysis.
fn drag(ctx: &mut QuestCtx, orfen: i32, victim: i32, line: i32) {
    let name = crate::game_loop::helpers::player_name(ctx.world, ctx.player).unwrap_or_default();
    crate::game_loop::npc::say::npc_say_param(ctx.world, orfen, line, Some(&name));
    crate::game_loop::combat::death::teleport_to_object(ctx.world, victim, orfen);
    ctx.npc_cast(orfen, victim, PARALYSIS, 1);
}

/// `ai/bosses/Orfen/Orfen`.
pub struct Orfen;

impl QuestScript for Orfen {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Orfen"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Orfen"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ORFEN]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ORFEN]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[ORFEN]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        let Some(row) = ctx.world.grand_bosses.get(&ORFEN).cloned() else {
            return;
        };
        if row.status == grand_boss::DEAD {
            let temp = row.respawn_time - ctx.world.now_millis();
            if temp > 0 {
                ctx.start_quest_timer_for("orfen_unlock", temp as u64, 0, 0, false);
            } else {
                unlock(ctx);
            }
        } else if let Some(orfen) = ctx.add_spawn(
            ORFEN,
            (row.loc_x, row.loc_y, row.loc_z, row.heading),
            false,
            0,
            0,
        ) {
            grand_boss::restore_hp_mp(ctx.world, ORFEN, orfen);
            spawn_boss(ctx, orfen);
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "orfen_unlock" => unlock(ctx),
            "DISTANCE_CHECK" => {
                let npc = ctx.npc;
                if npc == 0 || is_dead(ctx, npc) {
                    ctx.cancel_quest_timers("DISTANCE_CHECK");
                } else {
                    let home = ctx
                        .world
                        .objects
                        .get_component::<crate::model::npc::Npc>(&npc)
                        .map(|n| n.spawn_loc);
                    let far = home.is_some_and(|(hx, hy, _)| {
                        crate::game_loop::space::position::pos_of(ctx.world, npc).is_some_and(
                            |(x, y, _)| f64::from(x - hx).hypot(f64::from(y - hy)) > LEASH,
                        )
                    });
                    if far {
                        crate::game_loop::npc::ai::clear_aggro(ctx.world, npc);
                        ctx.npc_move_to(npc, SPAWN_LOCATION);
                    }
                }
            }
            _ => {}
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let npc = ctx.npc;
        if is_dead(ctx, npc) {
            return;
        }
        let caster = ctx.player;
        let positive = crate::game_loop::skills::skill_by_id(ctx.world, skill_id, 1)
            .is_some_and(|s| s.effect_point > 0);
        if positive
            && ctx.world.roll(5) == 0
            && dist2d(ctx, npc, caster).is_some_and(|d| d <= 1000.0)
        {
            let line = ORFEN_MESSAGES[ctx.world.roll(4) as usize];
            drag(ctx, npc, caster, line);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let attacker = ctx.player;
        if is_dead(ctx, npc) {
            return;
        }
        let d = dist2d(ctx, npc, attacker);
        if d.is_some_and(|d| d <= 1000.0 && d > 300.0) && ctx.world.roll(10) == 0 {
            let line = ORFEN_MESSAGES[ctx.world.roll(3) as usize];
            drag(ctx, npc, attacker, line);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        grand_boss::roar(ctx.world, ctx.npc, "BS02_D");
        grand_boss::set_status(ctx.world, ORFEN, grand_boss::DEAD);
        let window = ctx.world.cfg.grand_boss.orfen;
        let delay = grand_boss::respawn_delay_ms(ctx.world, window);
        ctx.start_quest_timer_for("orfen_unlock", delay.max(0) as u64, 0, 0, false);
        let at = ctx.world.now_millis() + delay;
        grand_boss::set_respawn_time(ctx.world, ORFEN, at);
        ctx.cancel_quest_timers("DISTANCE_CHECK");
    }
}
