//! A Suspicious Helper (10391) — port of
//! `dist/game/data/scripts/quests/Q10391_ASuspiciousHelper/`: Eli's forged
//! card goes to Chel, and Chel's experimental material to Iason.

use crate::game_loop::quests::tables::{
    Cond::{Levels, NotRace},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10391_ASuspiciousHelper";

// NPCs
const ELI: i32 = 33858;
const CHEL: i32 = 33861;
const IASON: i32 = 33859;
// Items
const CARD: i32 = 36707; // Forged Identification Card
const EXP_MATERIAL: i32 = 36708; // Experimental Material

const MIN_LEVEL: i32 = 40;
const MAX_LEVEL: i32 = 46;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "33858-06.htm"),
    (NotRace(ERTHEIA), "33858-07.htm"),
];

pub struct Q10391ASuspiciousHelper;

impl QuestScript for Q10391ASuspiciousHelper {
    fn id(&self) -> i32 {
        10391
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10391_ASuspiciousHelper"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ELI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ELI, CHEL, IASON]
    }
    fn quest_items(&self) -> &[i32] {
        &[CARD, EXP_MATERIAL]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33858-02.htm" | "33858-03.htm" | "33861-02.html" | "33859-02.html"
            | "33859-03.html" => Some(event.to_string()),
            "33858-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.give_items(CARD, 1);
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33861-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.take_items(CARD, -1);
                ctx.give_items(EXP_MATERIAL, 1);
                Some(event.to_string())
            }
            "33859-04.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(388_290, 93);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let page = if ctx.is_created() {
            (npc == ELI).then(|| "33858-01.htm".to_string())
        } else if ctx.is_started() {
            match (npc, ctx.cond()) {
                (ELI, 1) => Some("33858-05.html".to_string()),
                (CHEL, 1) => Some("33861-01.html".to_string()),
                (CHEL, 2) => Some("33861-04.html".to_string()),
                (IASON, 2) => Some("33859-01.html".to_string()),
                _ => None,
            }
        } else {
            (npc == ELI).then(|| ctx.already_completed_html())
        };
        Some(page.unwrap_or_else(|| ctx.no_quest_html()))
    }
}
