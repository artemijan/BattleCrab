//! To The Seed Of Annihilation (10282) — port of
//! `dist/game/data/scripts/quests/Q10282_ToTheSeedOfAnnihilation/`: Kbaldir's
//! orders for Klemis in the Seed of Annihilation, once, from 85. F176 on the
//! start button. Round 22: Klemis has his own word for who is done
//! (`32734-03.htm`); Java's `exitQuest(ONE_TIME)` plays no finish sound, the
//! port keeps it (J, fixed).

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    Press::{AcceptWith, Do, Show},
    StartRule,
    Step::{Adena, ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};

const KBALDIR: i32 = 32733;
const KLEMIS: i32 = 32734;
const SOA_ORDERS: i32 = 15512;
const EAR: i32 = 17527;
const MIN_LV: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LV), "32733-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32733-02.htm", Show),
    ("32733-03.htm", Show),
    ("32733-04.htm", Show),
    ("32733-05.htm", Show),
    ("32733-06.htm", Show),
    ("32733-07.htm", AcceptWith(&[Give(SOA_ORDERS, 1)])),
    (
        "32734-02.htm",
        Do(
            1,
            &[Adena(212_182), Give(EAR, 5), ExpSp(1_148_480, 275), Finish],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (KBALDIR, Created, "32733-01.htm"),
    (KBALDIR, At(1), "32733-08.htm"),
    (KBALDIR, Completed, "32733-09.htm"),
    (KLEMIS, At(1), "32734-01.htm"),
    (ANY, Completed, "32734-03.htm"),
];

pub struct Q10282ToTheSeedOfAnnihilation;

impl QuestScript for Q10282ToTheSeedOfAnnihilation {
    fn id(&self) -> i32 {
        10282
    }

    fn name(&self) -> &'static str {
        "Q10282_ToTheSeedOfAnnihilation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10282_ToTheSeedOfAnnihilation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KBALDIR]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KBALDIR, KLEMIS]
    }

    fn quest_items(&self) -> &[i32] {
        &[SOA_ORDERS]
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
