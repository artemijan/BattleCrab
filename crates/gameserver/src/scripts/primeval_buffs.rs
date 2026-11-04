//! `ai/areas/PrimevalIsle/SayhaBuff` and `BurningBuff`: a dinosaur's kill
//! grants Benefaction of Blue Hawk, a blow on a Tyrannosaurus grants
//! Burning, each to the player unless it is already on them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `BENEFACTION_OF_BLUE_HAWK`.
const BLUE_HAWK: (i32, i32) = (50123, 1);
/// `BURNING`.
const BURNING: (i32, i32) = (48054, 1);
const TYRANNOSAURUS: i32 = 21978;

/// `if (!attacker.isAffectedBySkill(skill)) skill.applyEffects(attacker,
/// attacker)`.
fn buff_once(ctx: &mut QuestCtx, (id, level): (i32, i32)) {
    let player = ctx.player;
    if ctx.buff_level(player, id).is_none() {
        ctx.apply_skill_effects(id, level, player, player);
    }
}

pub struct SayhaBuff;

impl QuestScript for SayhaBuff {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SayhaBuff"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/PrimevalIsle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            21962,
            21963,
            21964,
            21966,
            21968,
            21969,
            21971,
            21974,
            21976,
            TYRANNOSAURUS,
            22056,
            22057,
            22058,
            22059,
        ]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        buff_once(ctx, BLUE_HAWK);
    }
}

pub struct BurningBuff;

impl QuestScript for BurningBuff {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BurningBuff"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/PrimevalIsle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[TYRANNOSAURUS]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        buff_once(ctx, BURNING);
    }
}
