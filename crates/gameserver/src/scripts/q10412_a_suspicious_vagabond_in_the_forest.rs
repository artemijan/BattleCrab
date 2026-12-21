//! A Suspicious Vagabond in the Forest (10412) — port of
//! `dist/game/data/scripts/quests/Q10412_ASuspiciousVagabondInTheForest/`: Hatuba sends a mage of the other
//! races at 65–70 to find the wounded vagabond. F176: the start button
//! checks nothing; the port checks race, level and class group.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10412_ASuspiciousVagabondInTheForest";

const HATUBA: i32 = 33849;
const VAGABOND: i32 = 33850;
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;

pub struct Q10412ASuspiciousVagabondInTheForest;

impl QuestScript for Q10412ASuspiciousVagabondInTheForest {
    fn id(&self) -> i32 {
        10412
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10412_ASuspiciousVagabondInTheForest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA, VAGABOND]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33849-08.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33849-09.htm") {
            return Some(html);
        }
        (!ctx.is_in_category("MAGE_GROUP")).then(|| "33849-09.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33849-02.htm" | "33849-03.htm" => {}
            "33849-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33849-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(7541520, 226);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let giver = ctx.npc_id == HATUBA;
        let page = if ctx.is_created() {
            giver.then_some("33849-01.htm")
        } else if ctx.is_started() {
            if giver {
                Some(if ctx.is_cond(1) {
                    "33849-05.html"
                } else {
                    "33849-06.html"
                })
            } else if ctx.is_cond(1) {
                ctx.set_cond(2, true);
                Some("33850-01.html")
            } else {
                None
            }
        } else if giver {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
