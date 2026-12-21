//! Bottle of Istina's Soul (10703) — port of
//! `dist/game/data/scripts/quests/Q10703_BottleOfIstinasSoul/`: for a bottle,
//! Rumiese gives Extreme Challenge: Primal Mother Resurrected (150) once more.
//! F176 on the start button. F229: the page that takes the quest
//! never showed.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::quest::state;
use crate::scripts::q00150_extreme_challenge_primal_mother_resurrected::QUEST_NAME as PRIMAL_MOTHER_RESURRECTED;

const RUMIESE: i32 = 33293;
const BOTTLE_OF_ISTINAS_SOUL: i32 = 34883;
const MIN_LEVEL: i32 = 97;

pub struct Q10703BottleOfIstinasSoul;

impl QuestScript for Q10703BottleOfIstinasSoul {
    fn id(&self) -> i32 {
        10703
    }
    fn name(&self) -> &'static str {
        "Q10703_BottleOfIstinasSoul"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10703_BottleOfIstinasSoul"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(PRIMAL_MOTHER_RESURRECTED))
            .then(|| "33293-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33293-02.html" | "33293-03.html" | "33293-04.html" => {}
            "33293-05.html" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.quest_items_count(BOTTLE_OF_ISTINAS_SOUL) == 0
                {
                    return None;
                }
                ctx.start_quest();
            }
            "33293-06.html" if ctx.is_cond(1) => {
                if !ctx.other_quest_completed(PRIMAL_MOTHER_RESURRECTED)
                    || !ctx.take_items(BOTTLE_OF_ISTINAS_SOUL, 1)
                {
                    return Some(ctx.no_quest_html());
                }
                ctx.with_other_quest(PRIMAL_MOTHER_RESURRECTED, |istina| {
                    istina.set_state(state::CREATED);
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
            return Some("33293-05.html".to_string());
        }
        Some(
            if ctx.is_created() && ctx.quest_items_count(BOTTLE_OF_ISTINAS_SOUL) > 0 {
                "33293-01.html".to_string()
            } else {
                ctx.no_quest_html()
            },
        )
    }
}
