//! Port of `instances/KelbimFortress/KelbimRaid` — Kelbim's two forms and
//! his guards in Kelbim's Fortress (1020).
//!
//! The first form (29206) spawns undying on `KELBIM_FIRST`. While fought it
//! thinks every 2 s (the shared `KELBIM_CHECK_STATUS` task): a guard group
//! per 5 % of HP lost down to 50 %, Reflection Armor kept up, Dancing Blade
//! or Cloud of Dark otherwise, and below 40 % a coin flip each beat to leave
//! for the roof as the second form (29205) on `KELBIM_SECOND`. Killing
//! either form ends on `KELBIM_DEAD`.
//!
//! Java quirks kept:
//! - These scripts listen to `Instance.setStatus`, but the manager moves the
//!   fortress through its schedule by setting the parameter and calling only
//!   its own handler. Nothing calls `setStatus(KELBIM_FIRST)`, so Kelbim never
//!   spawns from the schedule.
//! - `PHASE_CHECK` is read with a default instead of set, so the under-40 %
//!   coin flips again every beat and a killed first form flips too.
//! - The second form's guards are the first form's groups, and do not attack.
//! - `onNpcDespawn` is never registered, so a deleted Kelbim's think task is
//!   still held and no new one starts until a status change stops it. Here
//!   its beats stop with the NPC, as every NPC-bound timer does.
//! - A guard's `thinkAction` runs only inside the fortress (Java throws
//!   elsewhere).

use super::kelbim_fortress_manager::{
    CLOSED, INSTANCE_TEMPLATE_ID, KELBIM_DEAD, KELBIM_FIRST, KELBIM_SECOND, NORMAL,
    TASK_KELBIM_CHECK_STATUS, VARIABLE_KELBIM_GUARD_STATUS,
};
use super::shared_zone;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KELBIM_FIRST_NPC_ID: i32 = 29206;
const KELBIM_SECOND_NPC_ID: i32 = 29205;

const CLOUD_OF_DARK: i32 = 48670;
const DANCING_BLADE: i32 = 48671;
const FATAL_STRIKE: i32 = 48669;
const FROST_STORM: i32 = 48672;
const REFLECTION_ARMOR: i32 = 48673;

/// `NpcStringId.CASTLE_MASTER_KELBIM_HAS_APPEARED`.
const CASTLE_MASTER_KELBIM_HAS_APPEARED: i32 = 1804992;
/// `NpcStringId.FOLLOW_ME_TO_THE_ROOF_AND_I_LL_SHOW_YOU_MY_TRUE_POWER`.
const FOLLOW_ME_TO_THE_ROOF: i32 = 1804995;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

pub const GUARD_IDS: &[i32] = &[18853, 18854, 18855, 18856, 18857, 18858, 18859];
/// The guards' attack by the fortress's guard status.
const GUARD_SKILLS: [i32; 9] = [
    48664, 48665, 48666, 48667, 48668, 48665, 48666, 48667, 48668,
];

/// The player's instance when it is the fortress.
fn fortress_of(ctx: &QuestCtx) -> Option<i32> {
    let instance_id = ctx.player_instance();
    (ctx.instance_template(instance_id) == INSTANCE_TEMPLATE_ID).then_some(instance_id)
}

/// `onAttack` / `onSpellFinished`: the think task, unless one is held.
fn start_think(ctx: &mut QuestCtx) {
    let Some(instance_id) = fortress_of(ctx) else {
        return;
    };
    if !shared_zone::has_task(ctx, TASK_KELBIM_CHECK_STATUS, instance_id) {
        let npc = ctx.npc;
        shared_zone::start_repeating_task(ctx, TASK_KELBIM_CHECK_STATUS, instance_id, 2000, npc);
    }
}

/// `checkAndAddGuard`: one more guard group each 5 % of HP lost, from 95 %
/// to 50 %. The first form's guard goes for its target.
fn check_and_add_guard(ctx: &mut QuestCtx, instance_id: i32, npc: i32, attack: bool) {
    let hp_percent = ctx.current_hp_percent(npc);
    let guard_status = ctx.instance_param(instance_id, VARIABLE_KELBIM_GUARD_STATUS);
    if !(0..=9).contains(&guard_status) || i64::from(hp_percent) >= 95 - 5 * guard_status {
        return;
    }
    ctx.set_instance_param(instance_id, VARIABLE_KELBIM_GUARD_STATUS, guard_status + 1);
    let group = format!(
        "KELBIM_01_GUARD_0{}",
        1 + ctx.world.roll(GUARD_IDS.len() as i32)
    );
    let guard = ctx
        .spawn_npcs_group(instance_id, &group, true, true)
        .first()
        .copied();
    if attack
        && let Some(guard) = guard
        && let Some(target) = ctx.target_of(npc)
    {
        ctx.seed_npc_attack(guard, target);
    }
}

/// The forms' skill rotation: Reflection Armor first, then `common` three
/// times in four, else `rare` one time in four.
fn cast_rotation(ctx: &mut QuestCtx, npc: i32, common: i32, rare: i32) {
    if ctx.is_casting_now(npc) || ctx.is_movement_disabled(npc) {
        return;
    }
    if ctx.buff_level(npc, REFLECTION_ARMOR).is_none() {
        ctx.apply_skill_effects(REFLECTION_ARMOR, 1, npc, npc);
    } else if ctx.world.roll(100_000) < 75_000 {
        ctx.npc_do_cast(npc, common, 1);
    } else if ctx.world.roll(100_000) < 25_000 {
        ctx.npc_do_cast(npc, rare, 1);
    }
}

/// Despawn a form's group and its seven guard groups.
fn despawn_form(ctx: &mut QuestCtx, instance_id: i32, form: &str) {
    ctx.despawn_instance_group(instance_id, form);
    for index in 1..=7 {
        ctx.despawn_instance_group(instance_id, &format!("{form}_GUARD_0{index}"));
    }
}

/// `KelbimFortressKelbimFirst`.
pub struct KelbimFortressKelbimFirst;

impl QuestScript for KelbimFortressKelbimFirst {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "KelbimFortressKelbimFirst"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KelbimFortress/KelbimRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[KELBIM_FIRST_NPC_ID]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KELBIM_FIRST_NPC_ID]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[KELBIM_FIRST_NPC_ID]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[INSTANCE_TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, _status: i32) {
        let status = ctx.instance_status(instance_id);
        if matches!(status, NORMAL | CLOSED | KELBIM_SECOND | KELBIM_DEAD) {
            despawn_form(ctx, instance_id, "KELBIM_01");
        } else if status == KELBIM_FIRST {
            ctx.instance_screen_message_npc_string(
                instance_id,
                CASTLE_MASTER_KELBIM_HAS_APPEARED,
                TOP_CENTER,
                10_000,
                true,
            );
            if let Some(&kelbim) = ctx
                .spawn_npcs_group(instance_id, "KELBIM_01", false, true)
                .first()
            {
                ctx.set_npc_undying(kelbim, true);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        start_think(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        start_think(ctx);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(instance_id) = fortress_of(ctx) else {
            return;
        };
        if ctx.world.roll(2) == 0 {
            let npc = ctx.npc;
            ctx.delete_npc_of(npc);
            ctx.instance_screen_message_npc_string(
                instance_id,
                FOLLOW_ME_TO_THE_ROOF,
                TOP_CENTER,
                7000,
                true,
            );
            ctx.set_instance_status(instance_id, KELBIM_SECOND);
        } else {
            ctx.set_instance_status(instance_id, KELBIM_DEAD);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((TASK_KELBIM_CHECK_STATUS, instance_id)) = shared_zone::task_of(event) else {
            return;
        };
        let npc = ctx.npc;
        check_and_add_guard(ctx, instance_id, npc, true);
        cast_rotation(ctx, npc, DANCING_BLADE, CLOUD_OF_DARK);
        if ctx.current_hp_percent(npc) < 40 {
            if ctx.world.roll(2) == 0 {
                ctx.delete_npc_of(npc);
                ctx.instance_screen_message_npc_string(
                    instance_id,
                    FOLLOW_ME_TO_THE_ROOF,
                    TOP_CENTER,
                    7000,
                    false,
                );
                ctx.set_instance_status(instance_id, KELBIM_SECOND);
            }
            ctx.set_npc_undying(npc, false);
        }
    }
}

/// `KelbimFortressKelbimSecond`.
pub struct KelbimFortressKelbimSecond;

impl QuestScript for KelbimFortressKelbimSecond {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "KelbimFortressKelbimSecond"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KelbimFortress/KelbimRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[KELBIM_SECOND_NPC_ID]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KELBIM_SECOND_NPC_ID]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[KELBIM_SECOND_NPC_ID]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[INSTANCE_TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, _status: i32) {
        let status = ctx.instance_status(instance_id);
        if matches!(status, NORMAL | CLOSED | KELBIM_DEAD | KELBIM_FIRST) {
            despawn_form(ctx, instance_id, "KELBIM_02");
        } else if status == KELBIM_SECOND {
            ctx.spawn_npcs_group(instance_id, "KELBIM_02", false, true);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        start_think(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        start_think(ctx);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if let Some(instance_id) = fortress_of(ctx) {
            ctx.set_instance_status(instance_id, KELBIM_DEAD);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((TASK_KELBIM_CHECK_STATUS, instance_id)) = shared_zone::task_of(event) else {
            return;
        };
        let npc = ctx.npc;
        check_and_add_guard(ctx, instance_id, npc, false);
        cast_rotation(ctx, npc, FATAL_STRIKE, FROST_STORM);
    }
}

/// `KelbimFortressKelbimGuards`.
pub struct KelbimFortressKelbimGuards;

impl QuestScript for KelbimFortressKelbimGuards {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "KelbimFortressKelbimGuards"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KelbimFortress/KelbimRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        GUARD_IDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// `thinkAction`: the attack the guard status picks, when free to cast.
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let Some(instance_id) = fortress_of(ctx) else {
            return;
        };
        let npc = ctx.npc;
        if ctx.is_casting_now(npc) || ctx.is_movement_disabled(npc) {
            return;
        }
        let status = ctx.instance_param(instance_id, VARIABLE_KELBIM_GUARD_STATUS);
        let skill = usize::try_from(status)
            .ok()
            .and_then(|s| GUARD_SKILLS.get(s))
            .copied()
            .unwrap_or(GUARD_SKILLS[0]);
        ctx.npc_do_cast(npc, skill, 1);
    }
}
