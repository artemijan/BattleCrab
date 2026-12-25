//! Exploring the Dimension - Sealing the Dimension (10373) — port of
//! `dist/game/data/scripts/quests/Q10373_ExploringTheDimensionSealingTheDimension/`:
//! thirty remnants of the rift for Beloa, who gives a belt and an agathion,
//! once, from 95. F176 on the start button. F237: the page shown with the pay
//! does not exist.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const BELOA: i32 = 34227;
const RUNE_STONE: i32 = 39738;
const COMMANDO_BELT: i32 = 47044;
const REMNANT_OF_THE_RIFT: i32 = 46787;
const ZODIAC_AGATHION: i32 = 45577;
const MIN_LEVEL: i32 = 95;

pub struct Q10373ExploringTheDimensionSealingTheDimension;

impl QuestScript for Q10373ExploringTheDimensionSealingTheDimension {
    fn id(&self) -> i32 {
        10373
    }

    fn name(&self) -> &'static str {
        "Q10373_ExploringTheDimensionSealingTheDimension"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10373_ExploringTheDimensionSealingTheDimension"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BELOA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELOA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "34227-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("34227-00a.htm".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34227-05.htm",
            (_, _) if ctx.is_started() && ctx.quest_items_count(REMNANT_OF_THE_RIFT) >= 30 => {
                ctx.take_items(REMNANT_OF_THE_RIFT, -1);
                ctx.give_items(COMMANDO_BELT, 1);
                ctx.give_items(ZODIAC_AGATHION, 1);
                ctx.give_items(RUNE_STONE, 1);
                ctx.add_exp_and_sp(12_113_489_880, 12_113_460);
                ctx.exit_quest(false, true);
                "34227-00a.htm"
            }
            (_, _) if ctx.is_started() => "34227-05a.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
