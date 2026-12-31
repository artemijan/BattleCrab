//! The Road To Destruction (10701) — port of
//! `dist/game/data/scripts/quests/Q10701_TheRoadToDestruction/`: Keucereus'
//! introduction carried to Allenos at the Seed of Destruction, once, from 93.
//! F176 on the start button.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, Button,
    Cond::MinLevel,
    Press::{AcceptOnce, Do, Show},
    StartRule,
    Step::{Adena, ExpSp, Finish, Give},
    TalkPage,
    When::{Completed, Created, Started},
};

const KEUCEREUS: i32 = 32548;
const ALLENOS: i32 = 32526;
const KEUCEREUS_INTRODUCTION_SOD: i32 = 38577;
const MIN_LEVEL: i32 = 93;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32548-06.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32548-02.htm", Show),
    ("32548-03.htm", Show),
    (
        "32548-04.html",
        AcceptOnce(&[Give(KEUCEREUS_INTRODUCTION_SOD, 1)]),
    ),
    (
        "32526-02.html",
        Do(1, &[Adena(17_612), ExpSp(8_173_305, 1_961), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (KEUCEREUS, Created, "32548-01.htm"),
    (KEUCEREUS, Started, "32548-05.html"),
    (KEUCEREUS, Completed, ALREADY_COMPLETED),
    (ALLENOS, Started, "32526-01.html"),
];

pub struct Q10701TheRoadToDestruction;

impl QuestScript for Q10701TheRoadToDestruction {
    fn id(&self) -> i32 {
        10701
    }

    fn name(&self) -> &'static str {
        "Q10701_TheRoadToDestruction"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10701_TheRoadToDestruction"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS, ALLENOS]
    }

    fn quest_items(&self) -> &[i32] {
        &[KEUCEREUS_INTRODUCTION_SOD]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
