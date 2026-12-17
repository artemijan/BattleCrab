//! Assassination of the Ketra Orc Chief (10427) — port of
//! `dist/game/data/scripts/quests/Q10427_AssassinationOfTheKetraOrcChief/`:
//! after 10426, Lugonnes sends a non-Ertheia wizard of 76–80 after Chief
//! Brakki; Kampf, Sakum's clone, shows up for a minute when the chief falls,
//! and the pay is fifteen of the attribute stone of the player's choice.
//! F176: the start button checks nothing; the port checks race, class
//! group, level and 10426. F198: a player who had not finished 10426 was
//! turned away with `33853-09.htm`, Hansen's page, which is not in this
//! quest's folder, so the dialog went blank; the port shows `33852-09.htm`.

use super::q10421_assassination_of_the_varka_silenos_commander::reward_stone;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10427_AssassinationOfTheKetraOrcChief";

const LUGONNES: i32 = 33852;
const CHIEF_BRAKKI: i32 = 27501;
const KAMPF: i32 = 27516;
const KAMPF_AT: (i32, i32, i32, i32) = (142130, -82520, -6487, 0);
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;

pub struct Q10427AssassinationOfTheKetraOrcChief;

impl QuestScript for Q10427AssassinationOfTheKetraOrcChief {
    fn id(&self) -> i32 {
        10427
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10427_AssassinationOfTheKetraOrcChief"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CHIEF_BRAKKI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33852-08.html".to_string());
        }
        let refused = !ctx.is_in_category("WIZARD_GROUP")
            || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(
                super::q10426_assassination_of_the_ketra_orc_commander::QUEST_NAME,
            );
        refused.then(|| "33852-09.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33852-02.htm" | "33852-04.html" => {}
            "33852-03.htm" => {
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
        let page = if ctx.is_created() {
            Some("33852-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33852-05.html"),
                2 => Some("33852-06.html"),
                _ => None,
            }
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
        if ctx.is_cond(2) {
            ctx.add_spawn(KAMPF, KAMPF_AT, true, 60_000, 0);
        }
    }
}
