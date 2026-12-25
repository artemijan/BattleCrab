//! To The Ruins Of Ye Sagira (10330) — port of
//! `dist/game/data/scripts/quests/Q10330_ToTheRuinsOfYeSagira/`: the race's
//! master sends the player to Mila, who sends them to Lakcis at the ruins.
//!
//! Mila's `32169-06.html` button, dead in Java, shows its page here.
//!
//! F80: Java's reward button (`32977-02.html`) asks only that the quest be
//! under way, so it pays at cond 1, before Mila. Here it pays at cond 2.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10330_ToTheRuinsOfYeSagira";

// NPCs
const FRANCO: i32 = 32153; // Human
const RIVIAN: i32 = 32147; // Elf
const TOOK: i32 = 32150; // Orc
const DEVON: i32 = 32160; // Dark Elf
const MOKA: i32 = 32157; // Dwarf
const VALFAR: i32 = 32146; // Kamael
const MILA: i32 = 30006;
const LAKCIS: i32 = 32977;

// Items
const RING_OF_KNOWLEDGE: i32 = 875;
const HEALING_POTION: i32 = 1060;

const MIN_LEVEL: i32 = 7;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

/// Each master and the race (`Race` ordinal) it takes the quest from.
const MASTERS: [(i32, i32); 6] = [
    (FRANCO, 0),
    (RIVIAN, 1),
    (DEVON, 2),
    (TOOK, 3),
    (MOKA, 4),
    (VALFAR, 5),
];

pub struct Q10330ToTheRuinsOfYeSagira;

impl QuestScript for Q10330ToTheRuinsOfYeSagira {
    fn id(&self) -> i32 {
        10330
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10330_ToTheRuinsOfYeSagira"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FRANCO, RIVIAN, TOOK, DEVON, MOKA, VALFAR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FRANCO, RIVIAN, TOOK, DEVON, MOKA, VALFAR, MILA, LAKCIS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("noRace.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "noLevel.html") {
            return Some(html);
        }
        if !ctx.other_quest_completed(crate::scripts::quests::q10544_seeker_supplies::QUEST_NAME) {
            return Some("noLevel.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32169-02.html" | "32153-02.htm" | "32153-03.htm" | "32147-02.htm" | "32147-03.htm"
            | "32150-02.htm" | "32150-03.htm" | "32160-02.htm" | "32160-03.htm"
            | "32157-02.htm" | "32157-03.htm" | "32146-02.htm" | "32146-03.htm"
            | "32169-05.html" => Some(event.to_string()),
            // Mila's last button: the page ships with the quest, but Java's
            // event list leaves it out, so the click answered nothing.
            "32169-06.html" => Some(event.to_string()),
            "32153-04.htm" | "32147-04.htm" | "32150-04.htm" | "32160-04.htm" | "32157-04.htm"
            | "32146-04.htm" => {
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
            "32169-03.html" => {
                ctx.set_cond(2, true);
                Some(event.to_string())
            }
            "32977-02.html" if ctx.is_cond(2) => {
                ctx.give_items(RING_OF_KNOWLEDGE, 2);
                ctx.give_items(HEALING_POTION, 100);
                ctx.add_exp_and_sp(20100, 11);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if ctx.is_created() {
            let &(_, race) = MASTERS.iter().find(|&&(m, _)| m == npc)?;
            let suffix = if ctx.player_race() == race {
                "01.htm"
            } else {
                "00.html"
            };
            return Some(format!("{npc}-{suffix}"));
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let html = match (npc, ctx.cond()) {
            (MILA, 1) => "32169-01.html".to_string(),
            (MILA, 2) => "32169-04.html".to_string(),
            (LAKCIS, 2) => "32977-01.html".to_string(),
            (m, 1) if MASTERS.iter().any(|&(x, _)| x == m) => format!("{m}-05.html"),
            _ => return None,
        };
        Some(html)
    }
}
