//! `ai/areas/DwellingOfSpiritsResidence/ResidenceOfQueenNebula`: Queen
//! Nebula (29106) and her Water Slimes (29111).
//!
//! - Five minutes after she spawns, and every five minutes after that, Nebula
//!   casts Aqua Summon (50037) and calls in 4-6 Water Slimes around herself.
//!   Each round also starts her Aqua Rage loop on a player of the instance,
//!   45-75 seconds out, if it isn't running for that player already.
//! - The loop runs every 5 seconds. When the player is within 1000 of her,
//!   Nebula casts Aqua Rage (50036) one level above the one the player
//!   carries (level 1 when they carry none). At level 4 she casts level 5 and,
//!   100 ms later, a player carrying level 5 is frozen in place under the
//!   FROZEN_PILLAR visual for 5 seconds, after which level 5 is taken off.
//! - Killing a Water Slime has an even chance to step the killer's Aqua Rage
//!   down one level (from level 1, to none).
//!
//! The slime rounds need an instance with a player inside; Nebula lives in
//! the Dwelling of Spirits instance, which comes with the instances
//! milestone.
//!
//! Java quirks kept:
//! - `world.getPlayers().stream().findAny().get()` throws on an empty
//!   instance, which ends the round and with it the five-minute chain: no
//!   more slimes for that Nebula. With several players the loop goes to one
//!   of them (here the lowest object id) and stays with them.
//! - The slime count `for (i = 0; i < getRandom(4, 6); i++)` re-rolls its
//!   bound every pass.
//! - The loop never checks Nebula is alive. Her kill cancels the loop only
//!   for the killer, so a loop on another player keeps running until her
//!   body decays (and a dead Nebula's casts fail). The slime timer has no
//!   player, so the kill never cancels it either; it too ends at decay.
//! - Aqua Rage takes 1.5 s to cast, so 100 ms after a level-5 cast starts the
//!   player does not carry level 5 yet unless an earlier one is still on
//!   them: the freeze usually does not happen.
//! - Aqua Rage is a self-cast point-blank skill, so the level Nebula picks
//!   from one player's buff lands on everyone around her.
//! - A slime's step-down applies the lower level as a fresh effect with the
//!   player as both caster and target.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NEBULA: i32 = 29106;
const WATER_SLIME: i32 = 29111;
const AQUA_RAGE: i32 = 50036;
const AQUA_SUMMON: i32 = 50037;
const SLIME_ROUND_MS: u64 = 300_000;
const RAGE_LOOP_MS: u64 = 5000;
const RAGE_RANGE: i32 = 1000;
const FROZEN_PILLAR: &str = "FROZEN_PILLAR";

/// `startQuestTimer`: Java skips a name already pending for the same NPC and
/// player.
fn start_timer(ctx: &mut QuestCtx, event: &str, ms: u64, npc: i32, player: i32) {
    if !ctx.has_timer(event, npc, player) {
        ctx.add_timer(event, ms, npc, player);
    }
}

fn aqua_rage_level(ctx: &QuestCtx, player: i32) -> i32 {
    ctx.buff_level(player, AQUA_RAGE).unwrap_or(0)
}

fn spawn_water_slime(ctx: &mut QuestCtx) {
    let instance = ctx.npc_instance();
    if instance == 0 {
        return;
    }
    let Some(player) = ctx.instance_first_player(instance) else {
        return;
    };
    let npc = ctx.npc;
    let delay = (60_000 + ctx.roll(30_001) - 15_000) as u64;
    start_timer(ctx, "CAST_AQUA_RAGE", delay, npc, player);
    if ctx.npc_id != NEBULA {
        return;
    }
    ctx.npc_do_cast(npc, AQUA_SUMMON, 1);
    let Some(at) = ctx.npc_location(npc) else {
        return;
    };
    let mut i = 0;
    while i < 4 + ctx.roll(3) {
        if let Some(slime) = ctx.add_spawn(WATER_SLIME, at, true, 0, instance) {
            ctx.set_npc_summoner(slime, npc);
        }
        start_timer(ctx, "SPAWN_WATER_SLIME", SLIME_ROUND_MS, npc, 0);
        i += 1;
    }
}

fn cast_aqua_rage(ctx: &mut QuestCtx) {
    let (npc, player) = (ctx.npc, ctx.player);
    start_timer(ctx, "CAST_AQUA_RAGE", RAGE_LOOP_MS, npc, player);
    if !ctx.in_range_of_npc(player, RAGE_RANGE, true) {
        return;
    }
    match aqua_rage_level(ctx, player) {
        5 => crate::game_loop::skills::cast::abort_cast(ctx.world, npc),
        4 => {
            if ctx.npc_do_cast(npc, AQUA_RAGE, 5) {
                start_timer(ctx, "PLAYER_PARA", 100, npc, player);
            }
        }
        level @ 1..=3 => {
            ctx.npc_do_cast(npc, AQUA_RAGE, level + 1);
        }
        _ => {
            ctx.npc_do_cast(npc, AQUA_RAGE, 1);
        }
    }
}

fn set_frozen(ctx: &mut QuestCtx, player: i32, frozen: bool) {
    use crate::model::components::combat::Immobilized;
    ctx.set_abnormal_visual(player, FROZEN_PILLAR, frozen);
    if frozen {
        ctx.world.objects.add_components(&player, Immobilized);
    } else {
        ctx.world.objects.remove_component::<Immobilized>(&player);
    }
}

pub struct ResidenceOfQueenNebula;

impl QuestScript for ResidenceOfQueenNebula {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ResidenceOfQueenNebula"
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
    fn spawn_npcs(&self) -> &[i32] {
        &[NEBULA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[NEBULA, WATER_SLIME]
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        start_timer(ctx, "SPAWN_WATER_SLIME", SLIME_ROUND_MS, npc, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let player = ctx.player;
        match event {
            "SPAWN_WATER_SLIME" => spawn_water_slime(ctx),
            "CAST_AQUA_RAGE" => cast_aqua_rage(ctx),
            "PLAYER_PARA" => {
                if aqua_rage_level(ctx, player) == 5 {
                    set_frozen(ctx, player, true);
                    let npc = ctx.npc;
                    start_timer(ctx, "PLAYER_UNPARA", 5000, npc, player);
                }
            }
            "PLAYER_UNPARA" => {
                crate::game_loop::skills::effects::handle_buff_expire(ctx.world, player, AQUA_RAGE);
                set_frozen(ctx, player, false);
            }
            _ => {}
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.npc_id == NEBULA {
            ctx.cancel_timer("CAST_AQUA_RAGE", npc, player);
            ctx.cancel_timer("SPAWN_WATER_SLIME", npc, player);
            return;
        }
        let level = aqua_rage_level(ctx, player);
        if !(1..=4).contains(&level) || ctx.roll(2) == 0 {
            return;
        }
        crate::game_loop::skills::effects::handle_buff_expire(ctx.world, player, AQUA_RAGE);
        if level > 1 {
            ctx.apply_skill_effects(AQUA_RAGE, level - 1, player, player);
        }
    }
}
