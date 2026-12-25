//! Failure and Its Consequences (10392) — port of
//! `dist/game/data/scripts/quests/Q10392_FailureAndItsConsequences/`: Iason
//! wants thirty Suspicious Fragments from the swamp tribes of Alligator
//! Island, and Eli pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10392_FailureAndItsConsequences";

// NPCs
const IASON: i32 = 33859;
const ELI: i32 = 33858;
const MONSTERS: [i32; 3] = [
    20991, // Swamp Tribe
    20992, // Swamp Alligator
    20993, // Swamp Warrior
];
const FRAGMENT: i32 = 36709; // Suspicious Fragment

const MIN_LEVEL: i32 = 40;
const MAX_LEVEL: i32 = 46;
const ERTHEIA: i32 = 6;

pub struct Q10392FailureAndItsConsequences;

impl QuestScript for Q10392FailureAndItsConsequences {
    fn id(&self) -> i32 {
        10392
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10392_FailureAndItsConsequences"
    }
    fn start_npcs(&self) -> &[i32] {
        &[IASON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[IASON, ELI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33859-10.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33859-09.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10391_a_suspicious_helper::QUEST_NAME))
            .then(|| "33859-09.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33859-02.htm" | "33859-03.htm" | "33858-02.html" | "33858-03.html" => {
                Some(event.to_string())
            }
            "33859-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33859-07.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                Some(event.to_string())
            }
            "33858-04.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(4175045, 559);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly_range(FRAGMENT, 1, 4, 30, 0.8, true)
        {
            ctx.set_cond(2, false);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let page = if ctx.is_created() {
            (npc == IASON).then_some("33859-01.htm")
        } else if ctx.is_started() {
            match (npc, ctx.cond()) {
                (IASON, 1) => Some("33859-05.html"),
                (IASON, 2) => Some("33859-06.html"),
                (IASON, 3) => Some("33859-08.html"),
                (ELI, 3) => Some("33858-01.html"),
                _ => None,
            }
        } else if npc == IASON {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
