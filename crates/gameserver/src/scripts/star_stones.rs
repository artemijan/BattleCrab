//! StarStones — port of `ai/others/StarStones`. Star Stone Collection
//! (skill 932) on a red, blue or green star stone extracts its stone and
//! removes it; the higher the skill level, the better the odds.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::sm_ids;

const MOBS: [i32; 9] = [
    18684, 18685, 18686, 18687, 18688, 18689, 18690, 18691, 18692,
];
const STAR_STONE_COLLECTION: i32 = 932;
const COLLECTION_RATE: i32 = 1;

pub struct StarStones;

impl QuestScript for StarStones {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "StarStones"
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
    fn skill_see_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, skill_level: i32, _targets: &[i32]) {
        if skill_id != STAR_STONE_COLLECTION {
            return;
        }
        let item_id = match ctx.npc_id {
            18684..=18686 => 14009, // Red
            18687..=18689 => 14010, // Blue
            18690..=18692 => 14011, // Green
            _ => return,
        };
        if ctx.roll(100) < 33 {
            ctx.send_sm(sm_ids::YOUR_COLLECTION_HAS_SUCCEEDED);
            // `getRandom(COLLECTION_RATE + 1, 2 * COLLECTION_RATE)`.
            let count = COLLECTION_RATE + 1 + ctx.roll(COLLECTION_RATE);
            ctx.give_items(item_id, i64::from(count));
        } else if (skill_level == 1 && ctx.roll(100) < 15)
            || (skill_level == 2 && ctx.roll(100) < 50)
            || (skill_level == 3 && ctx.roll(100) < 75)
        {
            ctx.send_sm(sm_ids::YOUR_COLLECTION_HAS_SUCCEEDED);
            // `getRandom(1, COLLECTION_RATE)`.
            let count = 1 + ctx.roll(COLLECTION_RATE);
            ctx.give_items(item_id, i64::from(count));
        } else {
            ctx.send_sm(sm_ids::THE_COLLECTION_HAS_FAILED);
        }
        ctx.delete_npc();
    }
}
