//! Defending the Forsaken Plains (747) — port of
//! `dist/game/data/scripts/quests/Q00747_DefendingTheForsakenPlains/`, a
//! repeatable main-class hunt at 56–60: Paterson sends the player to
//! Eblune, two hundred marks from the plains and two hundred from the
//! plateau.
//!
//! F172 (as in 744): Paterson's start button and Eblune's go-ahead button
//! return no page, so the dialog closes without a word; the port shows the
//! pages they name. F176: the start button checks nothing; the port checks
//! Paterson's offer. Round 22: Eblune's and Paterson's buttons answer at
//! their own NPC.

use crate::game_loop::quests::tables::{
    Cond::{Levels, MainClass},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10402_nowhere_to_turn::FORSAKEN_PLAINS_MONSTERS;
use crate::scripts::quests::q10403_the_guardian_giant::PLATEAU_MONSTERS;

pub const QUEST_NAME: &str = "Q00747_DefendingTheForsakenPlains";

const PATERSON: i32 = 33864;
const EBLUNE: i32 = 33865;
const KILLS: [i32; 12] = [
    FORSAKEN_PLAINS_MONSTERS[0],
    FORSAKEN_PLAINS_MONSTERS[1],
    FORSAKEN_PLAINS_MONSTERS[2],
    FORSAKEN_PLAINS_MONSTERS[3],
    FORSAKEN_PLAINS_MONSTERS[4],
    FORSAKEN_PLAINS_MONSTERS[5],
    FORSAKEN_PLAINS_MONSTERS[6],
    FORSAKEN_PLAINS_MONSTERS[7],
    PLATEAU_MONSTERS[0],
    PLATEAU_MONSTERS[1],
    PLATEAU_MONSTERS[2],
    PLATEAU_MONSTERS[3],
];
const MARK_OF_THE_PLAINS: i32 = 47051;
const MARK_OF_THE_PLATEAU: i32 = 47052;
const PAULINAS_EQUIPMENT_SET_A: i32 = 46851;

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 60;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "petterzan_q0747_02.htm"),
    (MainClass, "petterzan_q0747_03.htm"),
];

pub struct Q00747DefendingTheForsakenPlains;

impl QuestScript for Q00747DefendingTheForsakenPlains {
    fn id(&self) -> i32 {
        747
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00747_DefendingTheForsakenPlains"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PATERSON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PATERSON, EBLUNE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILLS
    }
    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_THE_PLAINS, MARK_OF_THE_PLATEAU]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "petterzan_q0747_04.htm" | "petterzan_q0747_05.htm" | "evluena_q0747_02.htm" => {}
            "petterzan_q0747_06.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            // J, fixed: Java acts on whichever NPC was last talked to; this button
            // answers at its own NPC only.
            "evluena_q0747_03.htm" if ctx.npc_id == EBLUNE && ctx.is_cond(1) => {
                ctx.set_cond(2, false);
            }
            "petterzan_q0747_10.htm" if ctx.npc_id == PATERSON && ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest_type(QuestType::Repeatable, true);
                ctx.add_exp_and_sp(37_709_985, 4701);
                ctx.give_items(PAULINAS_EQUIPMENT_SET_A, 1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            ctx.set_state(data::model::quest::state::CREATED);
            return Some(ctx.no_quest_html());
        }
        let page = if ctx.is_created() {
            (ctx.npc_id == PATERSON).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "petterzan_q0747_01.htm"
                } else {
                    "petterzan_q0747_02.htm"
                }
            })
        } else {
            match (ctx.npc_id, ctx.cond()) {
                (EBLUNE, 1) => Some("evluena_q0747_01.htm"),
                (EBLUNE, 2) => Some("evluena_q0747_04.htm"),
                (EBLUNE, 3) => Some("evluena_q0747_05.htm"),
                (PATERSON, 1) => Some("petterzan_q0747_07.htm"),
                (PATERSON, 2) => Some("petterzan_q0747_08.htm"),
                (PATERSON, 3) => Some("petterzan_q0747_09.htm"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(2) {
            return;
        }
        let mark = if FORSAKEN_PLAINS_MONSTERS.contains(&ctx.npc_id) {
            MARK_OF_THE_PLAINS
        } else {
            MARK_OF_THE_PLATEAU
        };
        if ctx.give_item_randomly(mark, 1, 200, 1.0, true)
            && ctx.quest_items_count(MARK_OF_THE_PLAINS) >= 200
            && ctx.quest_items_count(MARK_OF_THE_PLATEAU) >= 200
        {
            ctx.set_cond(3, true);
        }
    }
}
