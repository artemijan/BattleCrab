//! `ai/areas/Giran/EvasAvatar/EvasAvatar`: for a Wondrous Water of Life, the
//! day's Blessing of Water on the player and every other living player within
//! 500 she can see, and a 5% chance of a Young Mother Tree's Leaf.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const EVAS_AVATAR: i32 = 34455;
const BLESSING_OF_WATER: i32 = 48934;
/// Wondrous Water of Life (Time-limited) Sealed.
const WONDROUS: i32 = 100884;
/// Young Mother Tree's Leaf (Time-limited) Sealed.
const TREE_LEAF: i32 = 100886;
const TREE_LEAF_PROBABILITY: i32 = 5;
const RANGE: f64 = 500.0;

/// `getBuffForDay`: Monday 1 … Friday 5, the weekend 6 (UTC here, the JVM's
/// zone in Java).
fn buff_level_for(now: i64) -> i32 {
    match crate::game_loop::upkeep::restart::calendar_day_of_week(now) {
        day @ 2..=6 => day - 1,
        _ => 6,
    }
}

pub struct EvasAvatar;

impl QuestScript for EvasAvatar {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "EvasAvatar"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Giran/EvasAvatar"
    }
    fn start_npcs(&self) -> &[i32] {
        &[EVAS_AVATAR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[EVAS_AVATAR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[EVAS_AVATAR]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "giveBuff" {
            return None;
        }
        if ctx.quest_items_count(WONDROUS) == 0 {
            return Some("34455-01.html".to_string());
        }
        ctx.take_items(WONDROUS, 1);
        let level = buff_level_for(ctx.world.now_millis());
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.trigger_cast(BLESSING_OF_WATER, level, npc, player);
        // `World.forEachVisibleObjectInRange(npc, Player.class, 500, …)`.
        let instance = crate::game_loop::helpers::instance_of(ctx.world, npc);
        let others: Vec<i32> = ctx
            .world
            .in_game_player_oids()
            .filter(|&p| {
                p != player
                    && crate::game_loop::helpers::instance_of(ctx.world, p) == instance
                    && crate::geo::distance::within_3d(ctx.world, npc, p, RANGE)
                    && !crate::game_loop::helpers::is_dead(ctx.world, p)
            })
            .collect();
        for target in others {
            if ctx.can_see(npc, target) {
                ctx.apply_skill_effects(BLESSING_OF_WATER, level, npc, target);
            }
        }
        if ctx.roll(100) < TREE_LEAF_PROBABILITY {
            ctx.give_items(TREE_LEAF, 1);
        }
        None
    }
}
