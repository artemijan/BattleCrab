//! `ai/bosses/Frintezza/ScarletVanHalisha`: Scarlet's skill AI in both
//! forms (29046, 29047).
//!
//! Once hit, every 500 ms she picks a skill from her form's table and a
//! random member in that skill's reach, then casts it when the target is in
//! cast range or chases it otherwise. The ranged Daemon Field and Daemon
//! Morph share a one-minute cooldown.
//!
//! # Java quirks kept
//!
//! - The chosen target, skill and the ranged cooldown are script fields, so
//!   every Scarlet on the server shares them ([`ScarletState`] on `World`).
//! - `RANDOM_TARGET` (every 5 s) asks for a target with no skill, which never
//!   yields one: it just clears the target.
//! - The height filter (`z < npcZ - 100 && z > npcZ + 100`) can never hold,
//!   so only line of sight filters the candidates.
//! - Picking Field or Morph starts the cooldown at the *candidate* scan, once
//!   per visible member, whether or not she then casts it.
//! - `cancelQuestTimers` on either form's death stops every Scarlet's timers.
//! - `setIntentionAttack(target)` on a monster: the port's monster AI picks
//!   its victim from the hate list, so the chase follows the target and the
//!   swing goes to whoever she hates most.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const HALISHA2: i32 = 29046;
const HALISHA3: i32 = 29047;

const FRINTEZZA_DAEMON_ATTACK: i32 = 5014;
const FRINTEZZA_DAEMON_CHARGE: i32 = 5015;
const YOKE_OF_SCARLET: i32 = 5016;
const FRINTEZZA_DAEMON_MORPH: i32 = 5018;
const FRINTEZZA_DAEMON_FIELD: i32 = 5019;

const RANGED_SKILL_MIN_COOLTIME_MS: i64 = 60_000;

/// The script's `_target`, `_skill` and `_lastRangedSkillTime`.
#[derive(Debug, Default)]
pub struct ScarletState {
    pub target: Option<i32>,
    /// `(id, level)`.
    pub skill: Option<(i32, i32)>,
    pub last_ranged_skill_time: i64,
}

fn roll(ctx: &QuestCtx) -> i32 {
    ctx.world.roll(100)
}

fn ranged_ready(ctx: &QuestCtx) -> bool {
    ctx.world.scarlet_van_halisha.last_ranged_skill_time + RANGED_SKILL_MIN_COOLTIME_MS
        < ctx.world.now_millis()
}

/// `getRndSkills`.
fn rnd_skill(ctx: &QuestCtx, npc_id: i32) -> (i32, i32) {
    match npc_id {
        HALISHA2 => {
            if roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_CHARGE, 2)
            } else if roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_CHARGE, 5)
            } else if roll(ctx) < 2 {
                (YOKE_OF_SCARLET, 1)
            } else {
                (FRINTEZZA_DAEMON_ATTACK, 2)
            }
        }
        HALISHA3 => {
            if roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_CHARGE, 3)
            } else if roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_CHARGE, 6)
            } else if roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_CHARGE, 2)
            } else if ranged_ready(ctx) && roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_FIELD, 1)
            } else if ranged_ready(ctx) && roll(ctx) < 10 {
                (FRINTEZZA_DAEMON_MORPH, 1)
            } else if roll(ctx) < 2 {
                (YOKE_OF_SCARLET, 1)
            } else {
                (FRINTEZZA_DAEMON_ATTACK, 3)
            }
        }
        _ => (FRINTEZZA_DAEMON_ATTACK, 1),
    }
}

fn collision_radius(ctx: &QuestCtx, oid: i32) -> f64 {
    crate::game_loop::combat::combatant(ctx.world, oid).map_or(0.0, |c| c.collision_radius)
}

/// `LocationUtil.checkIfInRange(range, npc, target, true)`: 3D, padded with
/// both collision radii.
fn in_range(ctx: &QuestCtx, npc: i32, target: i32, range: i32) -> bool {
    if crate::game_loop::helpers::instance_of(ctx.world, npc)
        != crate::game_loop::helpers::instance_of(ctx.world, target)
    {
        return false;
    }
    let reach = f64::from(range) + collision_radius(ctx, npc) + collision_radius(ctx, target);
    crate::geo::distance::distance_3d(ctx.world, npc, target).is_some_and(|d| d <= reach)
}

/// `getRandomTarget`.
fn random_target(ctx: &mut QuestCtx, npc: i32, skill: Option<(i32, i32)>) -> Option<i32> {
    let inst = ctx.npc_instance();
    let mut result = Vec::new();
    for player in ctx.instance_players(inst) {
        if ctx.is_invisible(player) || !ctx.can_see(player, npc) {
            continue;
        }
        let Some((skill_id, _)) = skill else {
            continue;
        };
        let range = match skill_id {
            FRINTEZZA_DAEMON_CHARGE => 400,
            YOKE_OF_SCARLET => 200,
            FRINTEZZA_DAEMON_MORPH | FRINTEZZA_DAEMON_FIELD => {
                ctx.world.scarlet_van_halisha.last_ranged_skill_time = ctx.world.now_millis();
                550
            }
            _ => 150,
        };
        if in_range(ctx, npc, player, range) && !ctx.is_oid_dead(player) {
            result.push(player);
        }
    }
    if result.is_empty() {
        None
    } else {
        Some(result[ctx.world.roll(result.len() as i32) as usize])
    }
}

/// `getSkillAI`.
fn skill_ai(ctx: &mut QuestCtx, npc: i32) {
    if crate::game_loop::combat::damage_message::is_invul(ctx.world, npc) || ctx.is_casting_now(npc)
    {
        return;
    }
    let npc_id = ctx.npc_id;
    let target_gone = ctx
        .world
        .scarlet_van_halisha
        .target
        .is_none_or(|t| ctx.is_oid_dead(t));
    if roll(ctx) < 30 || target_gone {
        let skill = rnd_skill(ctx, npc_id);
        ctx.world.scarlet_van_halisha.skill = Some(skill);
        ctx.world.scarlet_van_halisha.target = random_target(ctx, npc, Some(skill));
    }
    let (skill_id, level) = match ctx.world.scarlet_van_halisha.skill {
        Some(s) => s,
        None => rnd_skill(ctx, npc_id),
    };
    if crate::game_loop::skills::abnormal::is_physical_muted(ctx.world, npc) {
        return;
    }
    let Some(target) = ctx.world.scarlet_van_halisha.target else {
        return;
    };
    if ctx.is_oid_dead(target) {
        return;
    }
    let cast_range = crate::game_loop::skills::skill_by_id(ctx.world, skill_id, level)
        .map_or(0, |s| s.cast_range);
    if in_range(ctx, npc, target, cast_range) {
        ctx.npc_set_active(npc);
        ctx.world.objects.add_components(
            &npc,
            crate::model::components::combat::TargetRef(Some(target)),
        );
        ctx.world.scarlet_van_halisha.target = None;
        ctx.npc_do_cast(npc, skill_id, level);
    } else {
        ctx.npc_start_follow(npc, target);
        crate::game_loop::npc::ai::set_attack_intention(ctx.world, npc);
    }
}

/// `ai/bosses/Frintezza/ScarletVanHalisha`.
pub struct ScarletVanHalisha;

impl QuestScript for ScarletVanHalisha {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ScarletVanHalisha"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Frintezza"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[HALISHA2, HALISHA3]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[HALISHA2, HALISHA3]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[HALISHA2, HALISHA3]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        match event {
            "ATTACK" if npc != 0 => skill_ai(ctx, npc),
            "RANDOM_TARGET" => {
                ctx.world.scarlet_van_halisha.target = random_target(ctx, npc, None);
            }
            _ => {}
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        let npc = ctx.npc;
        skill_ai(ctx, npc);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.start_quest_timer_for("RANDOM_TARGET", 5000, npc, 0, true);
        ctx.start_quest_timer_for("ATTACK", 500, npc, 0, true);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.cancel_quest_timers("ATTACK");
        ctx.cancel_quest_timers("RANDOM_TARGET");
    }
}
