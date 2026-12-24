//! `ai/others` monsters with a scripted trick:
//!
//! - `AltarOfEvil` — the Dimensional Rifter pulls a far-off attacker or
//!   hater to itself, once.
//! - `SummonPc` — Porta and Perum pull a distant attacker to them.
//! - `CrimsonHatuOtis` — the boss's Spinning Slasher every minute once
//!   fought, and Haste below 30 % HP.
//! - `PrisonGuards` — the Prison Guards of the race event: anyone without the
//!   Event Timer is petrified or silenced; the head guard hands racers a
//!   stamp now and then.
//! - `Gordon` — the walking raid boss goes for anyone wielding a cursed
//!   weapon, and never walks back to his spawn point.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::npc::AggroList;

const NPC_GENERAL: i32 = 0;
const TOP_CENTER: i32 = 2;

fn distance(ctx: &QuestCtx, a: i32, b: i32, include_z: bool) -> f64 {
    let pos = |oid| crate::game_loop::space::position::pos_of(ctx.world, oid);
    let (Some(p), Some(q)) = (pos(a), pos(b)) else {
        return f64::MAX;
    };
    let (dx, dy) = (f64::from(p.0 - q.0), f64::from(p.1 - q.1));
    let dz = if include_z { f64::from(p.2 - q.2) } else { 0.0 };
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn teleport_to_npc(ctx: &mut QuestCtx, npc: i32) {
    if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, npc) {
        ctx.teleport_to(x, y, z);
    }
}

// ---------------------------------------------------------------------------
// AltarOfEvil
// ---------------------------------------------------------------------------

const DIMENSIONAL_RIFTER: i32 = 23179;
const RIFTER_SUMMON: (i32, i32) = (14643, 1);
const DIMENSIONAL_RIFTER_SUMMONED_YOU: i32 = 1811218;

pub struct AltarOfEvil;

impl AltarOfEvil {
    /// `teleportPlayer`: a player more than 200 away is pulled, once per
    /// Rifter.
    fn pull(ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_script_value() == 0 && distance(ctx, npc, ctx.player, true) > 200.0 {
            let player = ctx.player;
            ctx.npc_cast(npc, player, RIFTER_SUMMON.0, RIFTER_SUMMON.1);
            ctx.set_npc_script_value(1);
        }
    }
}

impl QuestScript for AltarOfEvil {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AltarOfEvil"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[DIMENSIONAL_RIFTER]
    }
    fn npc_hate_npcs(&self) -> &[i32] {
        &[DIMENSIONAL_RIFTER]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[DIMENSIONAL_RIFTER]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_npc_hate(&self, ctx: &mut QuestCtx) -> bool {
        Self::pull(ctx);
        true
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        Self::pull(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == RIFTER_SUMMON.0 && ctx.player != 0 {
            ctx.send_screen_message_npc_string(DIMENSIONAL_RIFTER_SUMMONED_YOU, TOP_CENTER, 5000);
            let npc = ctx.npc;
            teleport_to_npc(ctx, npc);
        }
    }
}

// ---------------------------------------------------------------------------
// SummonPc
// ---------------------------------------------------------------------------

const PORTA: i32 = 20213;
const PERUM: i32 = 20221;
const SUMMON_PC: (i32, i32) = (4161, 1);
const ATTACKED: &str = "attacked";

pub struct SummonPc;

impl QuestScript for SummonPc {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SummonPc"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[PORTA, PERUM]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[PORTA, PERUM]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// Java's far branch calls `doCast` twice, the second time setting
    /// `attacked`; the second call finds the NPC already casting, so the
    /// outcome is one cast that marks the NPC. The MP / HP / reuse checks
    /// it repeats are `doCast`'s own, which is what `npc_cast` answers.
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let chance = ctx.roll(100);
        if ctx.npc_var_int(ATTACKED) != 0 {
            return;
        }
        let (npc, attacker) = (ctx.npc, ctx.player);
        let range = distance(ctx, npc, attacker, true);
        let cast = if range > 300.0 {
            chance < 50
        } else if range > 100.0 {
            let most_hated = ctx
                .world
                .objects
                .get_component::<AggroList>(&npc)
                .and_then(AggroList::most_hated);
            most_hated.is_some() && ((most_hated == Some(attacker) && chance < 50) || chance < 10)
        } else {
            false
        };
        if cast && ctx.npc_cast(npc, attacker, SUMMON_PC.0, SUMMON_PC.1) {
            ctx.set_npc_var_int(ATTACKED, 1);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let npc = ctx.npc;
        if skill_id == SUMMON_PC.0
            && ctx.player != 0
            && !crate::game_loop::helpers::is_dead(ctx.world, npc)
            && ctx.npc_var_int(ATTACKED) != 0
        {
            teleport_to_npc(ctx, npc);
            ctx.set_npc_var_int(ATTACKED, 0);
        }
    }
}

// ---------------------------------------------------------------------------
// CrimsonHatuOtis
// ---------------------------------------------------------------------------

const CRIMSON_HATU_OTIS: i32 = 18558;
const BOSS_SPINNING_SLASH: (i32, i32) = (4737, 1);
const BOSS_HASTE: (i32, i32) = (4175, 1);
const I_VE_HAD_IT_UP_TO_HERE_WITH_YOU: i32 = 1800178;

pub struct CrimsonHatuOtis;

impl QuestScript for CrimsonHatuOtis {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CrimsonHatuOtis"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[CRIMSON_HATU_OTIS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CRIMSON_HATU_OTIS]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        match ctx.npc_script_value() {
            0 => {
                ctx.set_npc_script_value(1);
                ctx.add_timer("SKILL", 5000, npc, 0);
            }
            1 if ctx
                .world
                .objects
                .get_component::<crate::model::components::stats::Vitals>(&npc)
                .is_some_and(|v| v.cur_hp < ctx.npc_max_hp(npc) * 0.3) =>
            {
                ctx.npc_say_typed(npc, NPC_GENERAL, I_VE_HAD_IT_UP_TO_HERE_WITH_YOU);
                ctx.set_npc_script_value(2);
                ctx.add_timer("BUFF", 1000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "SKILL" => {
                if crate::game_loop::helpers::is_dead(ctx.world, npc) {
                    return;
                }
                // Spinning Slasher is a SELF / POINT_BLANK sweep: Java's
                // `setTarget(player)` with no player does not aim it.
                ctx.npc_cast(npc, npc, BOSS_SPINNING_SLASH.0, BOSS_SPINNING_SLASH.1);
                ctx.add_timer("SKILL", 60_000, npc, 0);
            }
            "BUFF" if ctx.npc_script_value() == 2 => {
                ctx.npc_cast(npc, npc, BOSS_HASTE.0, BOSS_HASTE.1);
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.cancel_timer("SKILL", npc, 0);
        ctx.cancel_timer("BUFF", npc, 0);
    }
}

// ---------------------------------------------------------------------------
// PrisonGuards
// ---------------------------------------------------------------------------

const GUARD_HEAD: i32 = 18367;
const GUARD: i32 = 18368;
const RACE_STAMP: i32 = 10013;
const EVENT_TIMER: i32 = 5239;
const PETRIFICATION: (i32, i32) = (4578, 1);
const SILENCE: (i32, i32) = (4098, 9);
const IT_S_NOT_EASY_TO_OBTAIN: i32 = 1800107;
const YOU_RE_OUT_OF_YOUR_MIND_COMING_HERE: i32 = 1800108;

fn racing(ctx: &QuestCtx, player: i32) -> bool {
    crate::game_loop::skills::abnormal::has_buff(ctx.world, player, EVENT_TIMER)
}

fn spawn_point(ctx: &QuestCtx, npc: i32) -> Option<(i32, i32, i32)> {
    ctx.world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc)
        .map(|n| n.spawn_loc)
}

fn from_spawn_2d(ctx: &QuestCtx, npc: i32) -> f64 {
    let (Some(home), Some(at)) = (
        spawn_point(ctx, npc),
        crate::game_loop::space::position::pos_of(ctx.world, npc),
    ) else {
        return 0.0;
    };
    (f64::from(home.0 - at.0)).hypot(f64::from(home.1 - at.1))
}

pub struct PrisonGuards;

impl QuestScript for PrisonGuards {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PrisonGuards"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[GUARD_HEAD, GUARD]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[GUARD_HEAD, GUARD]
    }
    fn npc_hate_npcs(&self) -> &[i32] {
        &[GUARD]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[GUARD]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[GUARD_HEAD, GUARD]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "CLEAR_STATUS" => ctx.set_npc_script_value_of(npc, 0),
            "CHECK_HOME" => {
                // `!npc.isInCombat()`: the attack stance, which a cast raises
                // as a swing does.
                if from_spawn_2d(ctx, npc) > 10.0
                    && !crate::game_loop::combat::has_attack_stance(ctx.world, npc)
                    && !crate::game_loop::helpers::is_dead(ctx.world, npc)
                    && let Some(home) = spawn_point(ctx, npc)
                {
                    ctx.npc_teleport(npc, home);
                }
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.npc_id == GUARD_HEAD {
            if racing(ctx, player) {
                if ctx.roll(100) < 10
                    && distance(ctx, npc, player, true) < 100.0
                    && ctx.quest_items_count(RACE_STAMP) <= 3
                    && ctx.npc_script_value() == 0
                {
                    ctx.give_items(RACE_STAMP, 1);
                    ctx.set_npc_script_value(1);
                    ctx.add_timer("CLEAR_STATUS", 600_000, npc, 0);
                }
            } else {
                ctx.npc_cast(npc, player, PETRIFICATION.0, PETRIFICATION.1);
                ctx.npc_say_typed(npc, NPC_GENERAL, IT_S_NOT_EASY_TO_OBTAIN);
            }
        } else if !racing(ctx, player) && from_spawn_2d(ctx, npc) < 2000.0 {
            ctx.npc_cast(npc, player, PETRIFICATION.0, PETRIFICATION.1);
            ctx.npc_say_typed(npc, NPC_GENERAL, YOU_RE_OUT_OF_YOUR_MIND_COMING_HERE);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, _skill_id: i32, _level: i32, _targets: &[i32]) {
        let (npc, caster) = (ctx.npc, ctx.player);
        if !racing(ctx, caster) {
            ctx.npc_cast(npc, caster, SILENCE.0, SILENCE.1);
        }
    }

    /// The guard forgets everyone once its petrify or silence lands.
    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == SILENCE.0 || skill_id == PETRIFICATION.0 {
            let npc = ctx.npc;
            if let Some(aggro) = ctx.world.objects.get_component_mut::<AggroList>(&npc) {
                aggro.0.clear();
            }
        }
    }

    fn on_npc_hate(&self, ctx: &mut QuestCtx) -> bool {
        racing(ctx, ctx.player)
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == GUARD_HEAD {
            ctx.world
                .objects
                .add_components(&npc, crate::model::components::combat::Immobilized);
            ctx.npc_set_invul(npc, true);
        } else {
            let random_animation = crate::game_loop::npc::spawn_scripts::random_animation_enabled(
                ctx.world, npc, true,
            );
            ctx.world.objects.add_components(
                &npc,
                crate::game_loop::npc::spawn_scripts::SpawnActivity {
                    random_walk: true,
                    random_animation,
                    return_home: true,
                },
            );
            ctx.cancel_timer("CHECK_HOME", npc, 0);
            ctx.add_repeating_timer("CHECK_HOME", 30_000, npc, 0);
        }
    }
}

// ---------------------------------------------------------------------------
// Gordon
// ---------------------------------------------------------------------------

const GORDON: i32 = 29095;

pub struct Gordon;

impl QuestScript for Gordon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Gordon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[GORDON]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[GORDON]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// `onCreatureSee`: a player with a cursed weapon equipped draws
    /// `addAttackPlayerDesire` (999 hate, run, attack).
    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let (npc, player) = (ctx.npc, ctx.player);
        if player != 0 && crate::game_loop::items::cursed_weapon::is_cursed(ctx.world, player) {
            crate::game_loop::npc::minions::add_hate(ctx.world, npc, player, 999.0);
        }
    }

    /// `onSpawn`: `setCanReturnToSpawnPoint(false)` — his route is his way
    /// home.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_stay_put(npc);
    }
}
