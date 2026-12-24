//! Delicious Top Choice Meat (631) — port of
//! `dist/game/data/scripts/quests/Q00631_DeliciousTopChoiceMeat/`:
//! Tunatun's repeatable from 82: 120 Prime Meat from the Beast Farm's
//! full-grown animals for a random Icarus recipe, pieces or spice. F176:
//! the accept button started the quest again from any state, sending a
//! player with all the meat back to cond 1; the port starts only a new
//! quest.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00631_DeliciousTopChoiceMeat";

const TUNATUN: i32 = 31537;
const TOP_QUALITY_MEAT: i32 = 7546;
const PRIME_MEAT: i32 = 15534;
const MIN_LEVEL: i32 = 82;
const PRIME_MEAT_COUNT: i64 = 120;
/// Recipes for the Icarus weapons (60%).
const RECIPE: [i32; 9] = [
    10373, 10374, 10375, 10376, 10377, 10378, 10379, 10380, 10381,
];
/// Icarus weapon pieces, in the same order.
const PIECE: [i32; 9] = [
    10397, 10398, 10399, 10400, 10401, 10402, 10403, 10404, 10405,
];
const GOLDEN_SPICE_CRATE: i32 = 15482;
const CRYSTAL_SPICE_COMPRESSED_PACK: i32 = 15483;
const MOBS: [i32; 8] = [18878, 18879, 18885, 18886, 18892, 18893, 18899, 18900];

/// The meat chance of each full-grown animal.
fn meat_chance(npc_id: i32) -> f64 {
    match npc_id {
        18878 | 18885 => 0.172, // Kookaburra, Cougar
        18879 | 18886 => 0.334, // Kookaburra, Cougar
        18892 | 18899 => 0.182, // Buffalo, Grendel
        18893 | 18900 => 0.349, // Buffalo, Grendel
        _ => 0.0,
    }
}

pub struct Q00631DeliciousTopChoiceMeat;

impl QuestScript for Q00631DeliciousTopChoiceMeat {
    fn id(&self) -> i32 {
        631
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00631_DeliciousTopChoiceMeat"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TUNATUN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TUNATUN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[TOP_QUALITY_MEAT, PRIME_MEAT]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows.
                if ctx.player_level() < MIN_LEVEL {
                    return Some("31537-03.html".to_string());
                }
                if ctx.is_created() {
                    ctx.start_quest();
                }
                Some("31537-02.html".to_string())
            }
            "31537-06.html" => {
                if !ctx.is_cond(2) || ctx.quest_items_count(PRIME_MEAT) < PRIME_MEAT_COUNT {
                    return None;
                }
                let piece = |ctx: &mut QuestCtx| PIECE[ctx.roll(PIECE.len() as i32) as usize];
                let (item, count) = match ctx.roll(10) {
                    0 => (RECIPE[ctx.roll(RECIPE.len() as i32) as usize], 1),
                    1 => (piece(ctx), 1),
                    2 => (piece(ctx), 2),
                    3 => (piece(ctx), 3),
                    4 => {
                        let item = piece(ctx);
                        (item, i64::from(ctx.roll(5) + 2))
                    }
                    5 => {
                        let item = piece(ctx);
                        (item, i64::from(ctx.roll(7) + 2))
                    }
                    6 => (GOLDEN_SPICE_CRATE, 1),
                    7 => (GOLDEN_SPICE_CRATE, 2),
                    8 => (CRYSTAL_SPICE_COMPRESSED_PACK, 1),
                    _ => (CRYSTAL_SPICE_COMPRESSED_PACK, 2),
                };
                ctx.reward_items(item, count);
                ctx.exit_quest(true, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let meat = ctx.quest_items_count(PRIME_MEAT);
        let page = if ctx.is_created() {
            "31537-01.htm"
        } else if ctx.is_started() && ctx.is_cond(1) && meat < PRIME_MEAT_COUNT {
            "31537-04.html"
        } else if ctx.is_started() && ctx.is_cond(2) && meat >= PRIME_MEAT_COUNT {
            "31537-05.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let chance = meat_chance(ctx.npc_id);
        if ctx.retarget_random_party_member(1, 3)
            && ctx.give_item_randomly(PRIME_MEAT, 1, PRIME_MEAT_COUNT, chance, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
