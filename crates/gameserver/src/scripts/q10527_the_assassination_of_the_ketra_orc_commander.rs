//! The Assassination of the Ketra Orc Commander (10527) — port of
//! `dist/game/data/scripts/quests/Q10527_TheAssassinationOfTheKetraOrcCommander/`:
//! after 10526, Lugonnes sends an Ertheia mage of 76–80 after Commander
//! Tayr. F176: the start button checks nothing; the port checks race, class
//! group, level and 10526. F199: a player under 76 or over 80, or who had
//! not finished 10526, was turned away with `33852-00a.html`, which is not
//! in the quest's folder, so the dialog came up blank; the port shows
//! `33852-00a.htm`, the page 10528 shows for the same refusal.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10527_TheAssassinationOfTheKetraOrcCommander";

const LUGONNES: i32 = 33852;
const COMMANDER_TAYR: i32 = 27500;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "MAGE_GROUP";
// The refusals: not Ertheia; not of the class group; level or 10526.
const NOT_ERTHEIA: &str = "33852-00.html";
const WRONG_CLASS: &str = "33852-00a.htm";
const NOT_YET: &str = "33852-00a.htm";

pub struct Q10527TheAssassinationOfTheKetraOrcCommander;

impl QuestScript for Q10527TheAssassinationOfTheKetraOrcCommander {
    fn id(&self) -> i32 {
        10527
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10527_TheAssassinationOfTheKetraOrcCommander"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[COMMANDER_TAYR]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_race() != ERTHEIA {
            NOT_ERTHEIA
        } else if !ctx.is_in_category(CLASS_GROUP) {
            WRONG_CLASS
        } else if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx
                .other_quest_completed(super::q10526_the_dark_secret_of_the_ketra_orcs::QUEST_NAME)
        {
            NOT_YET
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33852-02.htm" | "33852-03.htm" => {}
            "33852-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33852-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(327446943, 1839);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("33852-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33852-05.html"),
                2 => Some("33852-06.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
