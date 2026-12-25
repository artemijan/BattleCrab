//! A Suspicious Badge (10398) — port of
//! `dist/game/data/scripts/quests/Q10398_ASuspiciousBadge/`: Andy's fifty
//! badges from the Sea of Spores, for Bacon.
//!
//! F176: Andy's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10398_ASuspiciousBadge";

const ANDY: i32 = 33845;
const BACON: i32 = 33846;
pub(in crate::scripts) const SEA_OF_SPORES_MONSTERS: [i32; 6] = [
    20555, // Giant Fungus
    20558, // Rotting Tree
    23305, // Corroded Skeleton
    23306, // Rotten Corpse
    23307, // Corpse Spider
    23308, // Explosive Spider
];
const BADGE: i32 = 36666;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;

pub struct Q10398ASuspiciousBadge;

impl QuestScript for Q10398ASuspiciousBadge {
    fn id(&self) -> i32 {
        10398
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10398_ASuspiciousBadge"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANDY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDY, BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &SEA_OF_SPORES_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BADGE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33845-05.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33845-04.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33845-02.htm" => {}
            "33845-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33846-03.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(6135787, 914);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == ANDY).then_some("33845-01.htm")
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                Some(if ctx.npc_id == ANDY {
                    "33845-03.html"
                } else {
                    "33846-01.html"
                })
            } else {
                (ctx.is_cond(2) && ctx.npc_id == BACON).then_some("33846-02.html")
            }
        } else if ctx.npc_id == ANDY {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(BADGE, 1, 50, 0.75, true)
        {
            ctx.set_cond(2, false);
        }
    }
}
