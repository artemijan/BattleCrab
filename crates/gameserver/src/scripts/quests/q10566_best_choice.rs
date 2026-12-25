//! Best Choice (10566) — port of
//! `dist/game/data/scripts/quests/Q10566_BestChoice/`: Herphah sends a premium
//! player for the five certificates of `best_choice_missions`.
//!
//! F176 on the start button. F224: the support box was handed out at any step;
//! two pages never showed; a window closed on the last page left the quest
//! without an end; and who gave the quest up lost certificates that cannot be
//! earned twice. What counts here is the missions done, not the papers held.

use crate::game_loop::admin::premium::has_premium_status;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::best_choice_missions::{Q10575, Q10576, Q10577, Q10578, Q10579};
use crate::scripts::quests::q10560_way_of_wandering_knight::HERPHAH;

pub const QUEST_NAME: &str = "Q10566_BestChoice";

const HERPHAHS_MISSION_LIST: i32 = 48172;
const HERPHAHS_SUPPORT_BOX: i32 = 48250;
pub const MIN_LEVEL: i32 = 95;

pub struct Q10566BestChoice;

impl QuestScript for Q10566BestChoice {
    fn id(&self) -> i32 {
        10566
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10566_BestChoice"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            Q10575.certificate,
            Q10576.certificate,
            Q10577.certificate,
            Q10578.certificate,
            Q10579.certificate,
            HERPHAHS_MISSION_LIST,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("noLevel.html".to_string());
        }
        (!has_premium_status(ctx.world, ctx.player)).then(|| "34362-99.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34362-02.htm" | "34362-03.htm" => {}
            "34362-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                ctx.give_items(HERPHAHS_MISSION_LIST, 1);
            }
            "34362-07.html" if ctx.is_cond(2) => {
                ctx.give_items(HERPHAHS_SUPPORT_BOX, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() {
            return Some("34362-01.htm".to_string());
        }
        let all_done = [Q10575, Q10576, Q10577, Q10578, Q10579]
            .iter()
            .all(|m| ctx.other_quest_completed(m.name));
        if ctx.is_cond(1) && all_done {
            ctx.set_cond(2, true);
        }
        let page = if ctx.is_cond(2) {
            "34362-06.html"
        } else {
            "34362-05.html"
        };
        Some(page.to_string())
    }
}
