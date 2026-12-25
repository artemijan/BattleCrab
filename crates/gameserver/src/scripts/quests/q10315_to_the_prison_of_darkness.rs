//! To the Prison of Darkness (10315) — port of
//! `dist/game/data/scripts/quests/Q10315_ToThePrisonOfDarkness/`: after 10307
//! or 10311, Slaski sends the player after the cat Opera. F217.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10307_the_corrupted_leader_his_truth::QUEST_NAME as HIS_TRUTH;
use crate::scripts::quests::q10311_peaceful_days_are_over::QUEST_NAME as PEACEFUL_DAYS;

pub const QUEST_NAME: &str = "Q10315_ToThePrisonOfDarkness";

const SLASKI: i32 = 32893;
const OPERA: i32 = 32946;
const ENCHANT_WEAPON_R: i32 = 17526;
const MIN_LEVEL: i32 = 90;

pub struct Q10315ToThePrisonOfDarkness;

impl QuestScript for Q10315ToThePrisonOfDarkness {
    fn id(&self) -> i32 {
        10315
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10315_ToThePrisonOfDarkness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SLASKI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SLASKI, OPERA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let sent = ctx.other_quest_completed(HIS_TRUTH) || ctx.other_quest_completed(PEACEFUL_DAYS);
        (ctx.player_level() < MIN_LEVEL || !sent).then(|| "32893-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32893-02.htm" | "32893-03.htm" | "32946-02.html" => {}
            "32893-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32946-03.html" if ctx.is_cond(1) => {
                ctx.give_adena(279_513, false);
                ctx.give_items(ENCHANT_WEAPON_R, 1);
                ctx.add_exp_and_sp(4_038_093, 969);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.npc_id {
            SLASKI if ctx.is_created() => "32893-01.htm",
            SLASKI if ctx.is_completed() => "Complete.html",
            SLASKI => "32893-05.html",
            _ if ctx.is_completed() => "32946-00.html",
            _ if ctx.is_cond(1) => "32946-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
