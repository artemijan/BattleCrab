use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00146_TheZeroHour";

const KAHMAN: i32 = 31554;
const QUEEN_SHYEED: i32 = 25671;
const KAHMANS_SUPPLY_BOX: i32 = 14849;
const FANG: i32 = 14859;
const MIN_LEVEL: i32 = 81;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31554-02.htm"),
    (
        Finished(super::q00109_in_search_of_the_nest::QUEST_NAME),
        "31554-04.html",
    ),
];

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
    /// The quest's strings are 64001 to 64003, so the chooser's button does not
    /// read the missing 146xx.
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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        if event.eq_ignore_ascii_case("31554-03.htm") {
            ctx.accept_quest()?;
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
            ctx.add_exp_and_sp(154_616, 12500);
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
