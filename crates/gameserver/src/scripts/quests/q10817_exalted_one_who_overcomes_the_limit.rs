//! Exalted One Who Overcomes The Limit (10817) — port of
//! `dist/game/data/scripts/quests/Q10817_ExaltedOneWhoOvercomesTheLimit/`:
//! Lionel Hunter's second test, once, from 99 after the first: level 100 and
//! the certificates of four who test in their turn (10818-10821). F176 on the
//! start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{AcceptWith, DoWhen, Show},
    StartRule,
    Step::{Finish, Give},
    When::Meets,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::exalted;

const LIONEL: i32 = 33907;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const LIONEL_MISSION_LIST_2: i32 = 45632;
const SPELLBOOK_DIGNITY_OF_THE_EXALTED: i32 = 45923;
const SPELLBOOK_BELIEF_OF_THE_EXALTED: i32 = 45925;
const MIN_LEVEL: i32 = 99;
const MIN_COMPLETE_LEVEL: i32 = 100;

const CERTIFICATES: [i32; 4] = [
    DAICHIR_SERTIFICATE,
    OLYMPIAD_MANAGER_CERTIFICATE,
    ISHUMA_CERTIFICATE,
    SIR_KRISTOF_RODEMAI_CERTIFICATE,
];
/// Every test is passed, and the level is there.
fn passed(ctx: &QuestCtx) -> bool {
    exalted::passed(ctx, MIN_COMPLETE_LEVEL, &CERTIFICATES)
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33907-07.html"),
    (
        Finished("Q10811_ExaltedOneWhoFacesTheLimit"),
        "33907-02.html",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33907-03.htm", Show),
    ("33907-04.htm", Show),
    (
        "33907-05.html",
        AcceptWith(&[Give(LIONEL_MISSION_LIST_2, 1)]),
    ),
    (
        "33907-09.html",
        DoWhen(
            Meets(passed),
            &[
                Give(SPELLBOOK_DIGNITY_OF_THE_EXALTED, 1),
                Give(SPELLBOOK_BELIEF_OF_THE_EXALTED, 1),
                Finish,
            ],
        ),
    ),
];

pub struct Q10817ExaltedOneWhoOvercomesTheLimit;

impl QuestScript for Q10817ExaltedOneWhoOvercomesTheLimit {
    fn id(&self) -> i32 {
        10817
    }

    fn name(&self) -> &'static str {
        "Q10817_ExaltedOneWhoOvercomesTheLimit"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10817_ExaltedOneWhoOvercomesTheLimit"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_MISSION_LIST_2,
            DAICHIR_SERTIFICATE,
            OLYMPIAD_MANAGER_CERTIFICATE,
            ISHUMA_CERTIFICATE,
            SIR_KRISTOF_RODEMAI_CERTIFICATE,
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(exalted::talk(ctx, passed))
    }
}
