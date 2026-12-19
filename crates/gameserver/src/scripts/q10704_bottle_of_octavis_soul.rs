//! Bottle of Octavis' Soul (10704) — port of
//! `dist/game/data/scripts/quests/Q10704_BottleOfOctavisSoul/`: for a bottle,
//! Lydia gives Resurrected Owner of Hall (10354) once more, which then pays a
//! bottle alone. F176 on the start button. F228: the page that takes the quest
//! never showed.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::quest::state;
use crate::scripts::q10354_resurrected_owner_of_hall::QUEST_NAME as RESURRECTED_OWNER_OF_HALL;

const LYDIA: i32 = 32892;
const BOTTLE_OF_OCTAVIS_SOUL: i32 = 34884;
const MIN_LEVEL: i32 = 95;

pub struct Q10704BottleOfOctavisSoul;

impl QuestScript for Q10704BottleOfOctavisSoul {
    fn id(&self) -> i32 {
        10704
    }
    fn name(&self) -> &'static str {
        "Q10704_BottleOfOctavisSoul"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10704_BottleOfOctavisSoul"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(RESURRECTED_OWNER_OF_HALL))
            .then(|| "32892-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32892-02.html" | "32892-03.html" | "32892-04.html" => {}
            "32892-05.html" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.quest_items_count(BOTTLE_OF_OCTAVIS_SOUL) == 0
                {
                    return None;
                }
                ctx.start_quest();
            }
            "32892-06.html" if ctx.is_cond(1) => {
                if !ctx.other_quest_completed(RESURRECTED_OWNER_OF_HALL)
                    || !ctx.take_items(BOTTLE_OF_OCTAVIS_SOUL, 1)
                {
                    return Some(ctx.no_quest_html());
                }
                ctx.with_other_quest(RESURRECTED_OWNER_OF_HALL, |owner| {
                    owner.set_state(state::CREATED);
                    owner.set_memo_state(1);
                });
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_cond(1) {
            return Some("32892-05.html".to_string());
        }
        Some(
            if ctx.is_created() && ctx.quest_items_count(BOTTLE_OF_OCTAVIS_SOUL) > 0 {
                "32892-01.html".to_string()
            } else {
                ctx.no_quest_html()
            },
        )
    }
}
