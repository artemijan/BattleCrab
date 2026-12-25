//! The Zero Hour (146) — port of
//! `dist/game/data/scripts/quests/Q00146_TheZeroHour/`: Kahman, from 81
//! and after In Search of the Nest (109), wants a fang of Queen Shyeed;
//! a party member on the quest gets it when she dies. F176: the start
//! button checked nothing; the port checks state, level and 109.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00146_TheZeroHour";

const KAHMAN: i32 = 31554;
const QUEEN_SHYEED: i32 = 25671;
const KAHMANS_SUPPLY_BOX: i32 = 14849;
const FANG: i32 = 14859;
const MIN_LEVEL: i32 = 81;

pub struct Q00146TheZeroHour;

impl QuestScript for Q00146TheZeroHour {
    fn id(&self) -> i32 {
        146
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00146_TheZeroHour"
    }
    /// Round 22: Java's `getNpcStringId()` override, so the chooser's
    /// button reads "The Zero Hour" (64001–64003), not the missing 146xx.
    fn npc_string_id(&self) -> i32 {
        640
    }
    fn start_npcs(&self) -> &[i32] {
        &[KAHMAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KAHMAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[QUEEN_SHYEED]
    }
    fn quest_items(&self) -> &[i32] {
        &[FANG]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31554-02.htm".to_string())
        } else if !ctx
            .other_quest_completed(crate::scripts::quests::q00109_in_search_of_the_nest::QUEST_NAME)
        {
            Some("31554-04.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        if event.eq_ignore_ascii_case("31554-03.htm") && ctx.is_created() {
            if self.start_condition_html(ctx).is_some() {
                return None;
            }
            ctx.start_quest();
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "31554-01a.htm"
        } else if ctx.is_completed() {
            "31554-01b.htm"
        } else if ctx.is_cond(1) {
            "31554-06.html"
        } else {
            ctx.give_items(KAHMANS_SUPPLY_BOX, 1);
            ctx.add_exp_and_sp(154616, 12500);
            ctx.exit_quest(false, true);
            "31554-05.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(1) || ctx.quest_items_count(FANG) > 0 {
            return;
        }
        ctx.give_items(FANG, 1);
        ctx.set_cond(2, true);
    }
}
