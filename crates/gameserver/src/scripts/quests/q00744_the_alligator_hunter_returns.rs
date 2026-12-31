//! The Alligator Hunter Returns (744) — port of
//! `dist/game/data/scripts/quests/Q00744_TheAlligatorHunterReturns/`, a
//! repeatable: Bathis sends the player to Enron, 150 Alligator Leathers go
//! to Head Blacksmith Flutter.
//!
//! F172: Java's start button and Enron's go-ahead button return no page,
//! so the dialog just closes; the port shows the pages the buttons name.
//! Round 22: Enron's and Flutter's buttons answer at their own NPC.

use crate::game_loop::quests::tables::{
    Cond::{Levels, MainClass},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};

pub const QUEST_NAME: &str = "Q00744_TheAlligatorHunterReturns";

// NPCs
const BATHIS: i32 = 30332;
const ENRON: i32 = 33860;
const FLUTTER: i32 = 30677;
const MONSTERS: [i32; 9] = [
    20135, // Alligator
    20804, // Crokian Lad
    20805, // Dailaon Lad
    20806, // Crokian Lad Warrior
    20807, // Farhite Lad
    20808, // Nos Lad
    20991, // Swamp Tribe
    20992, // Swamp Alligator
    20993, // Swamp Warrior
];
const ALLIGATOR_LEATHER: i32 = 47046;

const MIN_LEVEL: i32 = 40;
const MAX_LEVEL: i32 = 45;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "captain_bathia_q0744_02.htm"),
    (MainClass, "captain_bathia_q0744_03.htm"),
];

pub struct Q00744TheAlligatorHunterReturns;

impl QuestScript for Q00744TheAlligatorHunterReturns {
    fn id(&self) -> i32 {
        744
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00744_TheAlligatorHunterReturns"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BATHIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BATHIS, ENRON, FLUTTER]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[ALLIGATOR_LEATHER]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "captain_bathia_q0744_04.htm"
            | "captain_bathia_q0744_05.htm"
            | "enron_q0744_02.htm" => Some(event.to_string()),
            "captain_bathia_q0744_06.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                Some(event.to_string())
            }
            // J, fixed: Java acts on whichever NPC was last talked to; this button
            // answers at its own NPC only.
            "enron_q0744_03.htm" if ctx.npc_id == ENRON && ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                Some(event.to_string())
            }
            // J, fixed: Java acts on whichever NPC was last talked to; this button
            // answers at its own NPC only.
            "head_blacksmith_flutter_q0744_03.htm" if ctx.npc_id == FLUTTER && ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest_type(QuestType::Repeatable, true);
                ctx.add_exp_and_sp(7_574_218, 1380);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(2)
            && ctx.give_item_randomly(ALLIGATOR_LEATHER, 1, 150, 1.0, true)
            && ctx.quest_items_count(ALLIGATOR_LEATHER) >= 150
        {
            ctx.set_cond(3, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if ctx.is_completed() {
            ctx.set_state(data::model::quest::state::CREATED);
            return Some(ctx.no_quest_html());
        }
        let page = if ctx.is_created() {
            match npc {
                BATHIS if ctx.player_level() >= MIN_LEVEL => Some("captain_bathia_q0744_01.htm"),
                BATHIS => Some("captain_bathia_q0744_02.htm"),
                _ => None,
            }
        } else {
            match (npc, ctx.cond()) {
                (BATHIS, _) => Some("captain_bathia_q0744_07.htm"),
                (ENRON, 1) => Some("enron_q0744_01.htm"),
                (ENRON, 2) => Some("enron_q0744_04.htm"),
                (ENRON, 3) => Some("enron_q0744_05.htm"),
                (FLUTTER, 1 | 2) => Some("head_blacksmith_flutter_q0744_01.htm"),
                (FLUTTER, 3) => Some("head_blacksmith_flutter_q0744_02.htm"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
