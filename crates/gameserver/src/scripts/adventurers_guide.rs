//! Adventurers' Guide AI — port of
//! `dist/game/data/scripts/ai/others/AdventurersGuide/`. The guides (32327,
//! and the apprentice 33950) buff adventurers up to level 94 and lower a
//! Shilen's Breath of level 3 or more to 2.

use crate::game_loop::combat::death::shilens_breath;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::class_names;

const ADVENTURERS_GUIDE: [i32; 2] = [32327, 33950];

/// Blessing of Protection.
const BLESS_PROTECTION: i32 = 5182;
/// Knight's, Warrior's and Wizard's Harmony (Adventurer).
const KNIGHT: i32 = 15648;
const WARRIOR: i32 = 15649;
const WIZARD: i32 = 15650;
/// The melodies and sonatas every set includes.
const GROUP_BUFFS: [i32; 7] = [15642, 15643, 15644, 15645, 15651, 15652, 15653];

const MAX_LEVEL_BUFFS: i32 = 94;
const MIN_LEVEL_PROTECTION: i32 = 40;

pub struct AdventurersGuide;

/// `applyBuffs`: the group buffs, the chosen harmony, and the protection
/// blessing for a character under 40 still in their first class.
fn apply_buffs(ctx: &mut QuestCtx, harmony: i32) -> Option<String> {
    if ctx.player_level() > MAX_LEVEL_BUFFS {
        return Some("guide-noBuffs.html".to_string());
    }
    for id in GROUP_BUFFS {
        ctx.npc_trigger_cast_on_player(id, 1);
    }
    ctx.npc_trigger_cast_on_player(harmony, 1);
    if ctx.player_level() < MIN_LEVEL_PROTECTION
        && class_names::class_level(ctx.player_class_id()) <= 1
    {
        ctx.npc_trigger_cast_on_player(BLESS_PROTECTION, 1);
    }
    None
}

impl QuestScript for AdventurersGuide {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AdventurersGuide"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/AdventurersGuide"
    }
    fn start_npcs(&self) -> &[i32] {
        &ADVENTURERS_GUIDE
    }
    fn talk_npcs(&self) -> &[i32] {
        &ADVENTURERS_GUIDE
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ADVENTURERS_GUIDE
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "guide-01.html" | "guide-02.html" | "guide-03.html" | "guide-04.html"
            | "guide-05.html" => Some(event.to_string()),
            "index" => Some(format!("{}.html", ctx.npc_id)),
            "weakenBreath" => {
                if shilens_breath::level(ctx.world, ctx.player) < 3 {
                    return Some("guide-noBreath.html".to_string());
                }
                shilens_breath::set_level(ctx.world, ctx.player, 2);
                Some("guide-cleanedBreath.html".to_string())
            }
            "knight" => apply_buffs(ctx, KNIGHT),
            "warrior" => apply_buffs(ctx, WARRIOR),
            "wizard" => apply_buffs(ctx, WIZARD),
            _ => None,
        }
    }
}
