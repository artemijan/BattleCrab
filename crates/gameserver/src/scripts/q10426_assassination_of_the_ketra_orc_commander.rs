//! Assassination of the Ketra Orc Commander (10426) — port of
//! `dist/game/data/scripts/quests/Q10426_AssassinationOfTheKetraOrcCommander/`:
//! after 10425, Lugonnes sends a non-Ertheia wizard of 76–80 after Commander
//! Tayr, and pays fifteen of the attribute stone of the player's choice.
//! F176: the start button checks nothing; the port checks race, class group,
//! level and 10425.

use super::q10421_assassination_of_the_varka_silenos_commander::reward_stone;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10426_AssassinationOfTheKetraOrcCommander";

const LUGONNES: i32 = 33852;
const COMMANDER_TAYR: i32 = 27500;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
pub struct Q10426AssassinationOfTheKetraOrcCommander;

impl QuestScript for Q10426AssassinationOfTheKetraOrcCommander {
    fn id(&self) -> i32 {
        10426
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10426_AssassinationOfTheKetraOrcCommander"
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
        if ctx.player_race() == ERTHEIA {
            return Some("33852-08.html".to_string());
        }
        let refused = !ctx.is_in_category("WIZARD_GROUP")
            || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(super::q10425_the_ketra_orc_supporters::QUEST_NAME);
        refused.then(|| "33852-09.htm".to_string())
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
            _ => {
                let stone = reward_stone(event)?;
                if !ctx.is_started() || !ctx.is_cond(2) {
                    return None;
                }
                ctx.exit_quest(false, true);
                ctx.give_items(stone, 15);
                ctx.give_story_quest_reward();
                if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_none() {
                    ctx.add_exp_and_sp(327446943, 1839);
                }
                return Some("33852-07.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33852-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33852-05.html"
            } else {
                "33852-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
