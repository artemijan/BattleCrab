//! Shedding Weight (10543) — port of
//! `dist/game/data/scripts/quests/Q10543_SheddingWeight/`: Shannon gives a
//! Novice Training Log to take to Wilford, who hands out the six Apprentice
//! Adventurer's weapons.
//!
//! F78: Java's reward button (`30005-03.html`) checks nothing, so it pays
//! the six weapons and the experience again on every press, the quest
//! finished or not. Here it pays once, at cond 1.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Finished, MaxLevel, NotRace},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10543_SheddingWeight";

// NPCs
const SHANNON: i32 = 32974;
const WILFORD: i32 = 30005;

// Items
const NOVICE_TRAINING_LOG: i32 = 47601;
/// Staff, Bone Club, Knife, Cestus, Bow and Long Sword.
const APPRENTICE_ADVENTURERS_WEAPONS: [i32; 6] = [7816, 7817, 7818, 7819, 7820, 7821];

const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const WEAPONS_HAVE_BEEN_ADDED_TO_YOUR_INVENTORY: i32 = 1_032_201;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "noRace.html"),
    (MaxLevel(MAX_LEVEL), "noLevel.html"),
    (
        Finished(super::q10542_searching_for_new_power::QUEST_NAME),
        "noLevel.html",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SHANNON, Created, "32974-01.htm"),
    (SHANNON, At(1), "32974-04.html"),
    // Java's cond-5 page; the quest never reaches cond 5.
    (SHANNON, At(5), "32974-05.html"),
    (WILFORD, At(1), "30005-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10543SheddingWeight;

impl QuestScript for Q10543SheddingWeight {
    fn id(&self) -> i32 {
        10543
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10543_SheddingWeight"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHANNON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHANNON, WILFORD]
    }
    fn quest_items(&self) -> &[i32] {
        &[NOVICE_TRAINING_LOG]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32974-02.htm" | "30005-02.html" => Some(event.to_string()),
            "32974-03.htm" => {
                if ctx.accept_quest()? {
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                    ctx.give_items(NOVICE_TRAINING_LOG, 1);
                }
                Some(event.to_string())
            }
            "30005-03.html" if ctx.is_cond(1) => {
                for weapon in APPRENTICE_ADVENTURERS_WEAPONS {
                    ctx.give_items(weapon, 1);
                }
                ctx.tutorial_show_id(24);
                ctx.send_screen_message_npc_string(
                    WEAPONS_HAVE_BEEN_ADDED_TO_YOUR_INVENTORY,
                    TOP_CENTER,
                    10000,
                );
                ctx.add_exp_and_sp(3156, 9);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
