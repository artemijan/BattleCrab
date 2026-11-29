//! Port of `instances/PaganTemple/AndreasRaid` — Andreas Van Holter in the
//! Pagan Temple (1021), as the manager spawns him on `ANDREAS_BOSS`: the
//! Normal (29211) or the Bloody (29212), and his acolytes' drop.
//!
//! Attacks and spell ends start the 2 s `ANDREAS_BOSS_THINK_TASK`: the
//! acolyte guard groups, sent at random players within 600, and his skill
//! rotation. The Normal calls the guards at 80, 60, 40 and 20 % HP; the
//! Bloody on every beat under 95 %. Killing him is `ANDREAS_DEAD`, on which
//! both forms despawn their groups.
//!
//! The task is held by the temple, not by Andreas: his object id rides in a
//! port-only parameter, and the beats go on after he is gone, as Java's do.
//!
//! Java quirks kept:
//! - Nothing stops the think task on `ANDREAS_DEAD`; only the temple's
//!   closing does. A dead Andreas reads 0 % HP, so the Bloody's acolytes
//!   come back every 2 s until Saturday, and the Normal's once more if he
//!   died above 20 %.
//! - The Normal's guard threshold is never reset, so after the first week
//!   it calls fewer guards (none once a week reached 20 %).
//! - `onNpcDespawn` is never registered.

use super::pagan_temple_manager::{
    ANDREAS_DEAD, CLOSED, INSTANCE_TEMPLATE_ID, NORMAL, VARIABLE_ANDREAS_BOSS_GUARD_SPAWN_PERCENT,
    VARIABLE_ANDREAS_BOSS_THINK_TASK,
};
use super::shared_zone;
use crate::game_loop::quests::{QuestCtx, QuestScript};

/// Not a Java parameter: the Andreas the think task is about.
const THINK_NPC: &str = "ANDREAS_BOSS_THINK_NPC";

const NORMAL_ANDREAS: i32 = 29211;
const BLOODY_ANDREAS: i32 = 29212;

const TEMPLE_THORNS: i32 = 48698;
const TIROL_ENSLAVE: i32 = 48699;
const FORCE_SIT: i32 = 48701;
const TRIOL_HOLD: i32 = 48703;

const GUARD_GROUPS: [&str; 5] = [
    "AKOLYTH_GUARD_01",
    "AKOLYTH_GUARD_CENTER_LEFT",
    "AKOLYTH_GUARD_CENTER_RIGHT",
    "AKOLYTH_GUARD_FAR_LEFT",
    "AKOLYTH_GUARD_FAR_RIGHT",
];

/// Andreas's acolytes.
const AKOLYTHS: &[i32] = &[29213, 29214];
const AKOLYTH_DROP: i32 = 98231;

/// The player's instance when it is the temple.
fn temple_of(ctx: &QuestCtx) -> Option<i32> {
    let instance_id = ctx.player_instance();
    (ctx.instance_template(instance_id) == INSTANCE_TEMPLATE_ID).then_some(instance_id)
}

/// `onAttack` / `onSpellFinished`: the think task, unless the temple holds
/// one.
fn start_think(ctx: &mut QuestCtx) {
    let Some(instance_id) = temple_of(ctx) else {
        return;
    };
    if !shared_zone::has_task(ctx, VARIABLE_ANDREAS_BOSS_THINK_TASK, instance_id) {
        let npc = ctx.npc;
        ctx.set_instance_param(instance_id, THINK_NPC, i64::from(npc));
        shared_zone::start_repeating_task(
            ctx,
            VARIABLE_ANDREAS_BOSS_THINK_TASK,
            instance_id,
            2000,
            0,
        );
    }
}

/// The think beat's instance and Andreas.
fn think_target(ctx: &QuestCtx, event: &str) -> Option<(i32, i32)> {
    let (name, instance_id) = shared_zone::task_of(event)?;
    (name == VARIABLE_ANDREAS_BOSS_THINK_TASK).then(|| {
        (
            instance_id,
            ctx.instance_param(instance_id, THINK_NPC) as i32,
        )
    })
}

/// The five acolyte groups, each guard running at a random player who was
/// within 600 of Andreas.
fn spawn_guards(ctx: &mut QuestCtx, instance_id: i32, npc: i32) {
    let players = ctx.visible_players(npc, 600);
    let lists: Vec<Vec<i32>> = GUARD_GROUPS
        .iter()
        .map(|group| ctx.spawn_npcs_group(instance_id, group, false, true))
        .collect();
    if players.is_empty() {
        return;
    }
    for guard in lists.into_iter().flatten() {
        ctx.npc_set_running(guard);
        let player = players[ctx.world.roll(players.len() as i32) as usize];
        ctx.seed_npc_attack(guard, player);
    }
}

/// Despawn a form's group and the acolyte groups.
fn despawn_form(ctx: &mut QuestCtx, instance_id: i32, form: &str) {
    ctx.despawn_instance_group(instance_id, form);
    for group in GUARD_GROUPS {
        ctx.despawn_instance_group(instance_id, group);
    }
}

/// `onInstanceStatusChange`: NORMAL, CLOSED and ANDREAS_DEAD clear the
/// form and its acolytes.
fn on_status(ctx: &mut QuestCtx, instance_id: i32, form: &str) {
    if matches!(
        ctx.instance_status(instance_id),
        NORMAL | CLOSED | ANDREAS_DEAD
    ) {
        despawn_form(ctx, instance_id, form);
    }
}

/// `onKill`: Andreas is dead.
fn on_andreas_kill(ctx: &mut QuestCtx) {
    if let Some(instance_id) = temple_of(ctx) {
        ctx.set_instance_status(instance_id, ANDREAS_DEAD);
    }
}

/// `PaganTempleAndreasVanHolterNormal`.
pub struct PaganTempleAndreasVanHolterNormal;

impl PaganTempleAndreasVanHolterNormal {
    fn think(ctx: &mut QuestCtx, instance_id: i32, npc: i32) {
        // `checkAndAddGuard`: the first threshold passed below the last.
        let hp = ctx.current_hp_percent(npc);
        let last = ctx.world.instances.get(instance_id).and_then(|i| {
            i.vars
                .get(VARIABLE_ANDREAS_BOSS_GUARD_SPAWN_PERCENT)
                .copied()
        });
        let reached = [20, 40, 60]
            .into_iter()
            .find(|&p| hp < p && last.unwrap_or(0) > i64::from(p))
            .or_else(|| (hp < 80 && last.unwrap_or(81) > 80).then_some(80));
        if let Some(percent) = reached {
            ctx.set_instance_param(
                instance_id,
                VARIABLE_ANDREAS_BOSS_GUARD_SPAWN_PERCENT,
                i64::from(percent),
            );
            spawn_guards(ctx, instance_id, npc);
        }
        if ctx.is_casting_now(npc) || ctx.is_movement_disabled(npc) {
            return;
        }
        let skill = if ctx.world.roll(100_000) < 95_000 {
            Some((TEMPLE_THORNS, 1))
        } else if ctx.world.roll(100_000) < 35_000 {
            Some((TIROL_ENSLAVE, 1))
        } else if ctx.world.roll(100_000) < 15_000 {
            Some((TRIOL_HOLD, 1))
        } else if ctx.world.roll(100_000) < 2_500 {
            Some((FORCE_SIT, 1))
        } else {
            None
        };
        if let Some((id, level)) = skill {
            ctx.npc_do_cast(npc, id, level);
        }
    }
}

impl QuestScript for PaganTempleAndreasVanHolterNormal {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleAndreasVanHolterNormal"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple/AndreasRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[NORMAL_ANDREAS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[NORMAL_ANDREAS]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[NORMAL_ANDREAS]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[INSTANCE_TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, _status: i32) {
        on_status(ctx, instance_id, "NORMAL_ADREAS");
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        start_think(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        start_think(ctx);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        on_andreas_kill(ctx);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some((instance_id, npc)) = think_target(ctx, event) {
            Self::think(ctx, instance_id, npc);
        }
    }
}

/// `PaganTempleAndreasVanHolterBloody`.
pub struct PaganTempleAndreasVanHolterBloody;

impl PaganTempleAndreasVanHolterBloody {
    fn think(ctx: &mut QuestCtx, instance_id: i32, npc: i32) {
        if ctx.current_hp_percent(npc) < 95 {
            spawn_guards(ctx, instance_id, npc);
        }
        if ctx.is_casting_now(npc) || ctx.is_movement_disabled(npc) {
            return;
        }
        let skill = if ctx.world.roll(100_000) < 95_000 {
            Some((TEMPLE_THORNS, if ctx.world.roll(2) == 0 { 2 } else { 3 }))
        } else if ctx.world.roll(100_000) < 45_000 {
            Some((TIROL_ENSLAVE, 3))
        } else if ctx.world.roll(100_000) < 25_000 {
            Some((TRIOL_HOLD, 1))
        } else if ctx.world.roll(100_000) < 5_000 {
            Some((FORCE_SIT, 2))
        } else {
            None
        };
        if let Some((id, level)) = skill {
            ctx.npc_do_cast(npc, id, level);
        }
    }
}

impl QuestScript for PaganTempleAndreasVanHolterBloody {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleAndreasVanHolterBloody"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple/AndreasRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BLOODY_ANDREAS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BLOODY_ANDREAS]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[BLOODY_ANDREAS]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[INSTANCE_TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, _status: i32) {
        on_status(ctx, instance_id, "BLOODY_ADREAS");
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        start_think(ctx);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        start_think(ctx);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        on_andreas_kill(ctx);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some((instance_id, npc)) = think_target(ctx, event) {
            Self::think(ctx, instance_id, npc);
        }
    }
}

/// `PaganTempleAndreasAkolyth`: an acolyte drops its item 55 % of the time.
pub struct PaganTempleAndreasAkolyth;

impl QuestScript for PaganTempleAndreasAkolyth {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleAndreasAkolyth"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple/AndreasRaid"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        AKOLYTHS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.world.roll(10_000) < 5_500 {
            ctx.drop_item_from_npc(AKOLYTH_DROP, 1);
        }
    }
}
