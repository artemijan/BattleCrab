//! Confronting The Greatest Danger (10824) — port of
//! `dist/game/data/scripts/quests/Q10824_ConfrontingTheGreatestDanger/`: three
//! Marks of Advance from the Dimensional Raid, for Merlot's certificate, once,
//! from 100 while Lionel's third test is on. F176 on the start button. Waits
//! for the Dimensional Raid, which Java has not either: nothing gives the
//! marks, and Merlot stands nowhere.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Begun, MinLevel},
    Press::{Accept, DoWhen, Show},
    StartRule, Step,
    Step::{Finish, Give, NeedLevel, ShowIf, Take},
    TalkPage,
    When::{Completed, Created, Holding, HoldingAt, Started},
};

const MERLOT: i32 = 34019;
const MARK_OF_ADVANCE: i32 = 46058;
const KURTIZ_CERTIFICATE: i32 = 46057;
const MAMMON_CERTIFICATE: i32 = 45635;
const GUSTAV_CERTIFICATE: i32 = 45636;
const MERLOT_SERTIFICATE: i32 = 46056;
const SPELLBOOK_BLESSING_OF_THE_EXALTED: i32 = 45926;
const MIN_LEVEL: i32 = 100;

const MAIN: &str = "Q10823_ExaltedOneWhoShattersTheLimit";
const MARKS: i64 = 3;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34019-02.html"),
    (Begun(MAIN), "34019-03.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34019-01.htm"),
    (ANY, Holding(MARK_OF_ADVANCE, MARKS), "34019-08.html"),
    (ANY, Started, "34019-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The other three masters' certificates.
const OTHERS: [i32; 3] = [KURTIZ_CERTIFICATE, MAMMON_CERTIFICATE, GUSTAV_CERTIFICATE];

/// The steps of the hand-in; the fourth certificate gets another page.
const HAND_IN: &[Step] = &[
    NeedLevel(MIN_LEVEL),
    Take(MARK_OF_ADVANCE, MARKS),
    Give(MERLOT_SERTIFICATE, 1),
    Give(SPELLBOOK_BLESSING_OF_THE_EXALTED, 1),
    Finish,
    ShowIf(|ctx| ctx.holds_all(&OTHERS), "34019-10.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34019-04.htm", Show),
    ("34019-05.htm", Show),
    ("34019-06.html", Accept),
    (
        "34019-09.html",
        DoWhen(HoldingAt(1, MARK_OF_ADVANCE, MARKS), HAND_IN),
    ),
];

pub struct Q10824ConfrontingTheGreatestDanger;

impl QuestScript for Q10824ConfrontingTheGreatestDanger {
    fn id(&self) -> i32 {
        10824
    }

    fn name(&self) -> &'static str {
        "Q10824_ConfrontingTheGreatestDanger"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10824_ConfrontingTheGreatestDanger"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_ADVANCE]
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
