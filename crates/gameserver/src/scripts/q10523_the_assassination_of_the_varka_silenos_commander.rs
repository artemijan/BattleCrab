//! The Assassination of the Varka Silenos Commander (10523) — port of
//! `dist/game/data/scripts/quests/Q10523_TheAssassinationOfTheVarkaSilenosCommander/`:
//! after 10522, Hansen sends an Ertheia fighter of 76–80 after Commander
//! Mos. F176: the start button checks nothing; the port checks race, class
//! group, level and 10522.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10523_TheAssassinationOfTheVarkaSilenosCommander";

const HANSEN: i32 = 33853;
const COMMANDER_MOS: i32 = 27502;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "FIGHTER_GROUP";
// The refusals: not Ertheia; not of the class group; level or 10522.
const NOT_ERTHEIA: &str = "33853-00.html";
const WRONG_CLASS: &str = "33853-00a.htm";
const NOT_YET: &str = "33853-00.html";

pub struct Q10523TheAssassinationOfTheVarkaSilenosCommander;

impl QuestScript for Q10523TheAssassinationOfTheVarkaSilenosCommander {
    fn id(&self) -> i32 {
        10523
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10523_TheAssassinationOfTheVarkaSilenosCommander"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[COMMANDER_MOS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_race() != ERTHEIA {
            NOT_ERTHEIA
        } else if !ctx.is_in_category(CLASS_GROUP) {
            WRONG_CLASS
        } else if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx
                .other_quest_completed(super::q10522_the_dark_secret_of_varka_silenos::QUEST_NAME)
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
            "33853-02.htm" | "33853-03.htm" => {}
            "33853-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33853-07.html" if ctx.is_started() && ctx.is_cond(2) => {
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
            Some("33853-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33853-05.html"),
                2 => Some("33853-06.html"),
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
