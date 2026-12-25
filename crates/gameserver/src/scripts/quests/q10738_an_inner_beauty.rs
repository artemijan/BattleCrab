//! An Inner Beauty (10738) — port of
//! `dist/game/data/scripts/quests/Q10738_AnInnerBeauty/`: Grakon's note to
//! Evna.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10738_AnInnerBeauty";

const GRAKON: i32 = 33947;
const EVNA: i32 = 33935;
const GRAKON_S_NOTE: i32 = 39521;
const MIN_LEVEL: i32 = 5;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

pub struct Q10738AnInnerBeauty;

impl QuestScript for Q10738AnInnerBeauty {
    fn id(&self) -> i32 {
        10738
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10738_AnInnerBeauty"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GRAKON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GRAKON, EVNA]
    }
    fn quest_items(&self) -> &[i32] {
        &[GRAKON_S_NOTE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33947-00.htm") {
            return Some(html);
        }
        if !ctx.other_quest_completed(crate::scripts::quests::q10737_grakons_warehouse::QUEST_NAME)
        {
            return Some("33947-00.htm".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33947-02.htm" | "33947-03.htm" | "33935-02.html" => {}
            // F85: Java hands out a note on every press.
            "33947-04.htm" => {
                if ctx.is_created() && self.start_condition_html(ctx).is_none() {
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                    ctx.give_items(GRAKON_S_NOTE, 1);
                }
            }
            "33935-03.html" => {
                if ctx.is_started() {
                    ctx.add_exp_and_sp(2625, 1);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = if ctx.is_completed() {
            ctx.already_completed_html()
        } else {
            ctx.no_quest_html()
        };
        match ctx.npc_id {
            GRAKON if ctx.is_created() => html = "33947-01.htm".to_string(),
            GRAKON if ctx.is_started() => html = "33947-05.html".to_string(),
            EVNA if ctx.is_started() => html = "33935-01.html".to_string(),
            _ => {}
        }
        Some(html)
    }
}
