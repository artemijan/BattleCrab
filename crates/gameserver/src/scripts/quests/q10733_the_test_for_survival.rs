//! The Test For Survival (10733) — port of
//! `dist/game/data/scripts/quests/Q10733_TheTestForSurvival/`: Gereth's
//! recommendation goes to Dia, who sends a fighter to Katalin and a wizard to
//! Ayanthe.
//!
//! Java answers any event it does not know with the event itself (it has no
//! `default` arm), which shows the quest-folder page of that name; kept.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MaxLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10733_TheTestForSurvival";

const GERETH: i32 = 33932;
const DIA: i32 = 34005;
const KATALIN: i32 = 33943;
const AYANTHE: i32 = 33942;
const GERETH_RECOMMENDATION: i32 = 39519;
const MAX_LEVEL: i32 = 20;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MaxLevel(MAX_LEVEL), "33932-04.htm"),
    (
        Finished(super::q10732_a_foreign_land::QUEST_NAME),
        "33932-04.htm",
    ),
];

pub struct Q10733TheTestForSurvival;

impl QuestScript for Q10733TheTestForSurvival {
    fn id(&self) -> i32 {
        10733
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10733_TheTestForSurvival"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GERETH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GERETH, DIA, KATALIN, AYANTHE]
    }
    fn quest_items(&self) -> &[i32] {
        &[GERETH_RECOMMENDATION]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let mut html = event.to_string();
        match event {
            // F85: Java hands out a recommendation on every press.
            "33932-02.htm" if ctx.is_created() && self.start_condition_html(ctx).is_none() => {
                ctx.start_quest();
                ctx.tutorial_show_id(11);
                ctx.give_items(GERETH_RECOMMENDATION, 1);
            }
            "34005-03.html" => {
                if ctx.is_cond(1) && ctx.quest_items_count(GERETH_RECOMMENDATION) > 0 {
                    if ctx.is_mage_class() {
                        ctx.set_cond(3, true);
                    } else {
                        ctx.set_cond(2, true);
                        html = "34005-04.html".to_string();
                    }
                }
            }
            "33942-02.html" | "33943-02.html"
                if (ctx.is_cond(2) || ctx.is_cond(3))
                    && ctx.quest_items_count(GERETH_RECOMMENDATION) > 0 =>
            {
                ctx.add_exp_and_sp(295, 2);
                ctx.exit_quest(false, true);
            }
            _ => {}
        }
        Some(html)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let started = ctx.is_started();
        let html = match ctx.npc_id {
            GERETH if ctx.is_created() => "33932-01.htm".to_string(),
            GERETH if started => "33932-03.html".to_string(),
            DIA if started && ctx.is_cond(1) => "34005-01.html".to_string(),
            KATALIN if started && ctx.is_cond(2) => "33943-01.html".to_string(),
            AYANTHE if started && ctx.is_cond(3) => "33942-01.html".to_string(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }
}
