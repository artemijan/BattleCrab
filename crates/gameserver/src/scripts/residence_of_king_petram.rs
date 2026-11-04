//! `ai/areas/DwellingOfSpiritsResidence/ResidenceOfKingPetram`: King Petram
//! (29108) and his Fragments (29117) and Pieces (29116). Everything here
//! runs only inside an instance; Petram lives in the Dwelling of Spirits
//! instance, which comes with the instances milestone.
//!
//! - Under 75%, 50% and 10% HP Petram enters stages 1, 2 and 3. Each new
//!   stage, 100 ms after the hit, he casts Earth Energy (50066), turns
//!   invulnerable under the EARTH_KING_BARRIER2_AVE visual, shouts, and calls
//!   that stage's minions: 4 Fragments, 8 Fragments, then 12 Pieces, around
//!   him.
//! - From 200 ms after a call, and every 10.1 seconds while Petram lives,
//!   each minion of the current stage casts 5712 (a heal) on him.
//! - The barrier falls half a second after a minion kill leaves at most 0
//!   (stage 1), 4 (stage 2) or 6 (stage 3) of the stage's minions alive:
//!   Petram casts Earth Fury (50059), loses the visual and the invulnerability,
//!   shouts again, and the minions still standing are removed.
//!
//! Java quirks kept:
//! - One hit that crosses two thresholds flags both stages but calls only
//!   the later stage's minions, once.
//! - The shouts are plain text, not NpcStrings: "HaHa, fighters lets kill
//!   them. Now Im invul!!!" and "Nooooo... Nooooo...".
//! - The heal is cast without `checkUseConditions`, through `doCast`'s own
//!   checks; its 15-second cast outlasts the 10.1-second loop, so a minion
//!   mid-cast skips the next round.
//! - Removing the minions goes through slots `minion0`..`minion11`, so a
//!   stage-1 or stage-2 slot left from an earlier call is cleared too, and a
//!   minion counted for a stage is always the newest call's.
//! - The heal loop keeps running on the removed minions until Petram dies;
//!   their casts just fail.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PETRAM: i32 = 29108;
const PETRAM_PIECE: i32 = 29116;
const PETRAM_FRAGMENT: i32 = 29117;
const EARTH_ENERGY: i32 = 50066;
const EARTH_FURY: i32 = 50059;
const SUPPORT_HEAL: i32 = 5712;
const BARRIER: &str = "EARTH_KING_BARRIER2_AVE";
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;
const INVUL_SHOUT: &str = "HaHa, fighters lets kill them. Now Im invul!!!";
const BREAK_SHOUT: &str = "Nooooo... Nooooo...";
/// `StageData._hpPercents`.
const HP_PERCENTS: [i32; 3] = [75, 50, 10];
/// How many minion slots `REMOVE_INVUL` clears.
const MINION_SLOTS: usize = 12;

const RING_4: [(i32, i32, i32, i32); 4] = [
    (221543, 191530, -15486, 1131),
    (222069, 192019, -15486, 49364),
    (222595, 191479, -15486, 34013),
    (222077, 191017, -15486, 16383),
];
const RING_8: [(i32, i32, i32, i32); 8] = [
    (221069, 191544, -15486, 2280),
    (221366, 192223, -15486, 56731),
    (222067, 192508, -15486, 50632),
    (222765, 192216, -15486, 39607),
    (223057, 191472, -15486, 33154),
    (222773, 190814, -15486, 25376),
    (222063, 190516, -15486, 16383),
    (221342, 190800, -15486, 10837),
];

/// `StageData.getMinionsStageData(stage)`: the minions of a stage, in slot
/// order. Stage 3 is the 4-ring and then the 8-ring, as Pieces.
fn stage_minions(stage: usize) -> Vec<(i32, (i32, i32, i32, i32))> {
    match stage {
        0 => RING_4.iter().map(|&at| (PETRAM_FRAGMENT, at)).collect(),
        1 => RING_8.iter().map(|&at| (PETRAM_FRAGMENT, at)).collect(),
        _ => RING_4
            .iter()
            .chain(RING_8.iter())
            .map(|&at| (PETRAM_PIECE, at))
            .collect(),
    }
}

/// The stage's barrier breaks once at most this many of its minions live.
fn alive_to_break(stage: usize) -> usize {
    match stage {
        0 => 0,
        1 => 4,
        _ => 6,
    }
}

fn stage_key(stage: usize) -> String {
    format!("stage{stage}")
}

fn minion_key(index: usize) -> String {
    format!("minion{index}")
}

/// `startQuestTimer`: Java skips a name already pending for the same NPC and
/// player.
fn start_timer(ctx: &mut QuestCtx, event: &str, ms: u64, npc: i32) {
    if !ctx.has_timer(event, npc, 0) {
        ctx.add_timer(event, ms, npc, 0);
    }
}

/// `getHigherStage`: the highest flagged stage, 0 when none is.
fn higher_stage(ctx: &QuestCtx, instance: i32) -> usize {
    (0..HP_PERCENTS.len())
        .rev()
        .find(|&stage| ctx.instance_param(instance, &stage_key(stage)) != 0)
        .unwrap_or(0)
}

fn stage_minion_oids(ctx: &QuestCtx, instance: i32, stage: usize) -> Vec<i32> {
    (0..stage_minions(stage).len())
        .map(|i| ctx.instance_param(instance, &minion_key(i)) as i32)
        .collect()
}

/// `setInvul` plus the barrier visual.
fn set_barrier(ctx: &mut QuestCtx, petram: i32, on: bool) {
    crate::game_loop::helpers::update_admin_flags(ctx.world, petram, |f| f.invul = on);
    ctx.set_abnormal_visual(petram, BARRIER, on);
}

fn spawn_minion(ctx: &mut QuestCtx, instance: i32) {
    let Some(petram) = ctx.instance_npc(instance, PETRAM) else {
        return;
    };
    ctx.npc_do_cast(petram, EARTH_ENERGY, 1);
    set_barrier(ctx, petram, true);
    crate::game_loop::npc::say::npc_say_text_typed(ctx.world, petram, NPC_SHOUT, INVUL_SHOUT);
    let npc = ctx.npc;
    let stage = higher_stage(ctx, instance);
    for (index, (npc_id, at)) in stage_minions(stage).into_iter().enumerate() {
        let oid = ctx.add_spawn(npc_id, at, false, 0, instance).unwrap_or(0);
        if oid != 0 {
            ctx.set_npc_summoner(oid, npc);
        }
        ctx.set_instance_param(instance, &minion_key(index), i64::from(oid));
    }
    start_timer(ctx, "SUPPORT_PETRAM", 200, npc);
}

fn support_petram(ctx: &mut QuestCtx, instance: i32) {
    let Some(petram) = ctx
        .instance_npc(instance, PETRAM)
        .filter(|&p| !ctx.is_oid_dead(p))
    else {
        return;
    };
    let stage = higher_stage(ctx, instance);
    for minion in stage_minion_oids(ctx, instance, stage) {
        ctx.npc_cast(minion, petram, SUPPORT_HEAL, 1);
    }
    let npc = ctx.npc;
    start_timer(ctx, "SUPPORT_PETRAM", 10_100, npc);
}

fn remove_invul(ctx: &mut QuestCtx, instance: i32) {
    if let Some(petram) = ctx.instance_npc(instance, PETRAM) {
        ctx.npc_do_cast(petram, EARTH_FURY, 1);
        set_barrier(ctx, petram, false);
        crate::game_loop::npc::say::npc_say_text_typed(ctx.world, petram, NPC_SHOUT, BREAK_SHOUT);
    }
    for index in 0..MINION_SLOTS {
        let minion = ctx.instance_param(instance, &minion_key(index)) as i32;
        if minion != 0 && ctx.npc_location(minion).is_some() {
            ctx.delete_npc_of(minion);
        }
    }
}

pub struct ResidenceOfKingPetram;

impl QuestScript for ResidenceOfKingPetram {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ResidenceOfKingPetram"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DwellingOfSpiritsResidence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn attack_npcs(&self) -> &[i32] {
        &[PETRAM]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[PETRAM_PIECE, PETRAM_FRAGMENT]
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        // `world.getParameters()` throws outside an instance.
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let (npc, hp) = (ctx.npc, ctx.current_hp_percent(ctx.npc));
        for (stage, &threshold) in HP_PERCENTS.iter().enumerate() {
            let key = stage_key(stage);
            if hp < threshold && ctx.instance_param(instance, &key) == 0 {
                ctx.set_instance_param(instance, &key, 1);
                start_timer(ctx, "SPAWN_MINION", 100, npc);
            }
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        match event {
            "SPAWN_MINION" => spawn_minion(ctx, instance),
            "SUPPORT_PETRAM" => support_petram(ctx, instance),
            "REMOVE_INVUL" => remove_invul(ctx, instance),
            _ => {}
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let stage = higher_stage(ctx, instance);
        let alive = stage_minion_oids(ctx, instance, stage)
            .into_iter()
            .filter(|&oid| oid != 0 && !ctx.is_oid_dead(oid))
            .count();
        if alive <= alive_to_break(stage)
            && let Some(petram) = ctx.instance_npc(instance, PETRAM)
        {
            start_timer(ctx, "REMOVE_INVUL", 500, petram);
        }
    }
}
