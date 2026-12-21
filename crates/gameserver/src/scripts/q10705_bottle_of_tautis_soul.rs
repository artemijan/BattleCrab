//! Bottle of Tauti's Soul (10705) — port of
//! `dist/game/data/scripts/quests/Q10705_BottleOfTautisSoul/`: for a bottle,
//! Fergason gives An Audience with Tauti (10384) once more, which then pays a
//! bottle alone. F176 on the start button. F227: the page that takes the quest
//! never showed.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::quest::state;
use crate::scripts::q10384_an_audience_with_tauti::QUEST_NAME as AN_AUDIENCE_WITH_TAUTI;

const FERGASON: i32 = 33681;
const BOTTLE_OF_TAUTIS_SOUL: i32 = 35295;
const MIN_LEVEL: i32 = 97;

pub struct Q10705BottleOfTautisSoul;

impl QuestScript for Q10705BottleOfTautisSoul {
    fn id(&self) -> i32 {
        10705
    }
    fn name(&self) -> &'static str {
        "Q10705_BottleOfTautisSoul"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10705_BottleOfTautisSoul"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FERGASON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FERGASON]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(AN_AUDIENCE_WITH_TAUTI))
            .then(|| "33681-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33681-02.html" | "33681-03.html" | "33681-04.html" => {}
            "33681-05.html" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.quest_items_count(BOTTLE_OF_TAUTIS_SOUL) == 0
                {
                    return None;
                }
                ctx.start_quest();
            }
            "33681-06.html" if ctx.is_cond(1) => {
                if !ctx.other_quest_completed(AN_AUDIENCE_WITH_TAUTI)
                    || !ctx.take_items(BOTTLE_OF_TAUTIS_SOUL, 1)
                {
                    return Some(ctx.no_quest_html());
                }
                ctx.with_other_quest(AN_AUDIENCE_WITH_TAUTI, |audience| {
                    audience.set_state(state::CREATED);
                    audience.set_memo_state(1);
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
            return Some("33681-05.html".to_string());
        }
        Some(
            if ctx.is_created() && ctx.quest_items_count(BOTTLE_OF_TAUTIS_SOUL) > 0 {
                "33681-01.html".to_string()
            } else {
                ctx.no_quest_html()
            },
        )
    }
}
