//! The `ai/areas` kill ambushes: a monster's death may call out a guard that
//! goes for the killer. Seven Java scripts of one shape:
//! - `Cemetery`, `FieldOfMassacre`, `PlainsOfGlory`, `SilentValley` and
//!   `WarTornPlains`: 10%, the guard takes the corpse's place for 5 minutes.
//! - `WastelandOasis`: 10%, Vander for an Oasis Creature, an Elite Raider for
//!   the other two; it takes the corpse's place and stays.
//! - `SelMahumThief`: 20%, a Sel Mahum Thief beside the corpse for 5
//!   minutes, set on the player even when a summon made the kill.
//!
//! Java quirks kept: a summon's kill sets the guard on the first servitor,
//! else the pet (`killing_playable`).

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `addSpawn(…, 300000)`: five minutes.
const GUARD_LIFE_MS: u64 = 300_000;

/// `addSpawn(guard, npc, false, life)`, `addAttackPlayerDesire(guard,
/// attacker)`, `npc.deleteMe()`. A `life` of 0 never despawns.
fn ambush(ctx: &mut QuestCtx, guard: i32, life_ms: u64) {
    let target = ctx.killing_playable();
    if let Some(spawned) = ctx.spawn_attacker_on(guard, false, target)
        && life_ms > 0
    {
        ctx.schedule_despawn(spawned, life_ms);
    }
    ctx.delete_npc();
}

pub struct Cemetery;

impl QuestScript for Cemetery {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Cemetery"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Cemetery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            21000, 20999, 20998, 20997, 20996, 20678, 20675, 20669, 20668, 20666,
        ]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 10 {
            ambush(ctx, 22128, GUARD_LIFE_MS); // Grave Warden
        }
    }
}

pub struct FieldOfMassacre;

impl QuestScript for FieldOfMassacre {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FieldOfMassacre"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FieldofMassacre"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            21001, 21003, 21004, 21005, 20674, 21002, 21006, 21007, 21008, 21009, 21010,
        ]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 10 {
            ambush(ctx, 22101, GUARD_LIFE_MS); // Guard Butcher
        }
    }
}

pub struct PlainsOfGlory;

impl QuestScript for PlainsOfGlory {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PlainsOfGlory"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/PlainsOfGlory"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[20681, 20682, 20683, 20684, 20685, 20686, 24014]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 10 {
            ambush(ctx, 22102, GUARD_LIFE_MS); // Guard of Honor
        }
    }
}

pub struct SilentValley;

impl QuestScript for SilentValley {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SilentValley"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/SilentValley"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[20967, 20968, 20969, 20970, 20971, 20972]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 10 {
            ambush(ctx, 22106, GUARD_LIFE_MS); // Ancient Guardian
        }
    }
}

pub struct WarTornPlains;

impl QuestScript for WarTornPlains {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WarTornPlains"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/WarTornPlains"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[20659, 20660, 20661, 20662, 20663, 20664, 20665, 20667]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 10 {
            ambush(ctx, 22103, GUARD_LIFE_MS); // Fierce Guard
        }
    }
}

const OASIS_CREATURE: i32 = 22918;

pub struct WastelandOasis;

impl QuestScript for WastelandOasis {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WastelandOasis"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Wasteland"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        // Oasis Creature, Archon of Darkness, Assassin of Darkness.
        &[OASIS_CREATURE, 22924, 22927]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(10) == 0 {
            // Vander, else an Elite Raider.
            let guard = if ctx.npc_id == OASIS_CREATURE {
                22928
            } else {
                22923
            };
            ambush(ctx, guard, 0);
        }
    }
}

pub struct SelMahumThief;

impl QuestScript for SelMahumThief {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SelMahumThief"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/SelMahumBase"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[22239, 22238, 22240, 22237, 22254]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < 20 {
            let player = ctx.player;
            if let Some(thief) = ctx.spawn_attacker_on(22241, false, player) {
                ctx.schedule_despawn(thief, GUARD_LIFE_MS);
            }
        }
    }
}
