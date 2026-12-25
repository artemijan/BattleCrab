//! The Alphabet of the Giants (10399) — port of
//! `dist/game/data/scripts/quests/Q10399_TheAlphabetOfTheGiants/`: Bacon's
//! fifty Giant's alphabet tablets from the stakatos and Laikels.
//!
//! F176: Bacon's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10399_TheAlphabetOfTheGiants";

const BACON: i32 = 33846;
pub(in crate::scripts) const STAKATO_AND_LAIKEL: [i32; 2] = [
    23309, // Corpse Looter Stakato
    23310, // Lesser Laikel
];
const TABLET: i32 = 36667;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;

pub struct Q10399TheAlphabetOfTheGiants;

impl QuestScript for Q10399TheAlphabetOfTheGiants {
    fn id(&self) -> i32 {
        10399
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10399_TheAlphabetOfTheGiants"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &STAKATO_AND_LAIKEL
    }
    fn quest_items(&self) -> &[i32] {
        &[TABLET]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33846-08.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33846-07.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10398_a_suspicious_badge::QUEST_NAME))
            .then(|| "33846-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33846-02.htm" => {}
            "33846-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33846-06.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(8779765, 914);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("33846-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33846-04.html"),
                2 => Some("33846-05.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(TABLET, 1, 50, 1.0, true)
        {
            ctx.set_cond(2, false);
        }
    }
}
