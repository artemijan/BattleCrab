//! Helping Others (10821) — port of
//! `dist/game/data/scripts/quests/Q10821_HelpingOthers/`: 45,000 mentee's
//! marks for Sir Kristof Rodemai's certificate, once, from 99 while Lionel's
//! second test is on. F176 on the start button.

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

const SIR_ERIC_RODEMAI: i32 = 30868;
const MENTEE_MARK: i32 = 33804;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const SPELLBOOK_FAVOR_OF_THE_EXALTED: i32 = 45928;
const MIN_LEVEL: i32 = 99;

const MAIN: &str = "Q10817_ExaltedOneWhoOvercomesTheLimit";
const MARKS: i64 = 45_000;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "30868-02.html"),
    (Begun(MAIN), "30868-03.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "30868-01.htm"),
    (ANY, Holding(MENTEE_MARK, MARKS), "30868-08.html"),
    (ANY, Started, "30868-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The other three masters' certificates.
const OTHERS: [i32; 3] = [
    DAICHIR_SERTIFICATE,
    ISHUMA_CERTIFICATE,
    OLYMPIAD_MANAGER_CERTIFICATE,
];

/// The steps of the hand-in; the fourth certificate gets another page.
const HAND_IN: &[Step] = &[
    NeedLevel(MIN_LEVEL),
    Take(MENTEE_MARK, MARKS),
    Give(SIR_KRISTOF_RODEMAI_CERTIFICATE, 1),
    Give(SPELLBOOK_FAVOR_OF_THE_EXALTED, 1),
    Finish,
    ShowIf(|ctx| ctx.holds_all(&OTHERS), "30868-10.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30868-04.htm", Show),
    ("30868-05.htm", Show),
    ("30868-06.html", Accept),
    (
        "30868-09.html",
        DoWhen(HoldingAt(1, MENTEE_MARK, MARKS), HAND_IN),
    ),
];

pub struct Q10821HelpingOthers;

impl QuestScript for Q10821HelpingOthers {
    fn id(&self) -> i32 {
        10821
    }

    fn name(&self) -> &'static str {
        "Q10821_HelpingOthers"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10821_HelpingOthers"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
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
