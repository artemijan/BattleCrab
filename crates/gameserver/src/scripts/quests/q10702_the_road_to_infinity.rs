//! The Road To Infinity (10702) — port of
//! `dist/game/data/scripts/quests/Q10702_TheRoadToInfinity/`: Keucereus'
//! introduction carried to Tepios at the Seed of Infinity, once, from 95. F176
//! on the start button.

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
const TEPIOS: i32 = 32603;
const KEUCEREUS_INTRODUCTION_SOI: i32 = 38578;
const MIN_LEVEL: i32 = 95;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32548-06.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32548-02.htm", Show),
    ("32548-03.htm", Show),
    (
        "32548-04.html",
        AcceptOnce(&[Give(KEUCEREUS_INTRODUCTION_SOI, 1)]),
    ),
    (
        "32603-02.html",
        Do(1, &[Adena(18_243), ExpSp(8_528_625, 2_046), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (KEUCEREUS, Created, "32548-01.htm"),
    (KEUCEREUS, Started, "32548-05.html"),
    (KEUCEREUS, Completed, ALREADY_COMPLETED),
    (TEPIOS, Started, "32603-01.html"),
];

pub struct Q10702TheRoadToInfinity;

impl QuestScript for Q10702TheRoadToInfinity {
    fn id(&self) -> i32 {
        10702
    }

    fn name(&self) -> &'static str {
        "Q10702_TheRoadToInfinity"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10702_TheRoadToInfinity"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS, TEPIOS]
    }

    fn quest_items(&self) -> &[i32] {
        &[KEUCEREUS_INTRODUCTION_SOI]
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
