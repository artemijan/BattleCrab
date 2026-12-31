//! Kartia's Seed (10405) — port of
//! `dist/game/data/scripts/quests/Q10405_KartiasSeed/`: Shuvann in the
//! Fields of Massacre wants a hundred of Kartia's mutated seeds, for the
//! other races at 61–65. F176: the start button checks nothing; the port
//! checks the race and level.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;

pub const QUEST_NAME: &str = "Q10405_KartiasSeed";

const SHUVANN: i32 = 33867;
/// The Fields of Massacre's monsters, shared with 10786.
pub const FIELDS_OF_MASSACRE_MONSTERS: [i32; 14] = [
    21001, // Archer of Destruction
    21003, // Graveyard Lich
    21004, // Dismal Pole
    21005, // Graveyard Predator
    21002, // Doom Scout
    21006, // Doom Servant
    21007, // Doom Guard
    21008, // Doom Archer
    21009, // Doom Trooper
    21010, // Doom Warrior
    20674, // Doom Knight
    20974, // Spiteful Soul Leader
    20975, // Spiteful Soul Wizard
    20976, // Spiteful Soul Warrior
];
const KARTIA_SEED: i32 = 36714;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33867-09.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33867-08.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33867-02.htm", Show),
    ("33867-03.htm", Show),
    ("33867-04.htm", Accept),
    (
        "33867-07.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 31_303_665, 1500)],
        ),
    ),
];

pub struct Q10405KartiasSeed;

impl QuestScript for Q10405KartiasSeed {
    fn id(&self) -> i32 {
        10405
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10405_KartiasSeed"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FIELDS_OF_MASSACRE_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[KARTIA_SEED]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33867-01.htm", "33867-05.html", "33867-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_without_npc(ctx, 1, (KARTIA_SEED, 100, 1.0), false);
    }
}
