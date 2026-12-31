//! Exalted Guide To Power (10879) — port of
//! `dist/game/data/scripts/quests/Q10879_ExaltedGuideToPower/`: Lionel
//! Hunter's fifth test, once, from 105 after the fourth: the certificates of
//! four who test in their turn (10880-10883). F176 on the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{AcceptWith, DoWhen, Show},
    StartRule,
    Step::{Finish, Give},
    TalkPage,
    When::{Completed, Created, Meets, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::exalted;

const LIONEL: i32 = 33907;
const MASTER_CYPHONA_CERTIFICATE: i32 = 47835;
const DINFORD_CERTIFICATE: i32 = 47836;
const SETTLEN_SERTIFICATE: i32 = 47837;
const ADMIRAL_KEUCEREUS_CERTIFICATE: i32 = 47838;
const LIONEL_MISSION_LIST_5: i32 = 47834;
const VITALITY_OF_THE_EXALTED: i32 = 47855;
const DIGNITY_OF_THE_EXALTED: i32 = 47853;
const MIN_LEVEL: i32 = 105;
const MIN_COMPLETE_LEVEL: i32 = 104;

const CERTIFICATES: [i32; 4] = [
    MASTER_CYPHONA_CERTIFICATE,
    DINFORD_CERTIFICATE,
    SETTLEN_SERTIFICATE,
    ADMIRAL_KEUCEREUS_CERTIFICATE,
];
/// Every test is passed, and the level is there.
fn passed(ctx: &QuestCtx) -> bool {
    exalted::passed(ctx, MIN_COMPLETE_LEVEL, &CERTIFICATES)
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33907-00.htm"),
    (
        Finished("Q10873_ExaltedReachingAnotherLevel"),
        "33907-00.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33907-03.htm", Show),
    ("33907-04.htm", Show),
    (
        "33907-05.html",
        AcceptWith(&[Give(LIONEL_MISSION_LIST_5, 1)]),
    ),
    (
        "33907-08.html",
        DoWhen(
            Meets(passed),
            &[
                Give(VITALITY_OF_THE_EXALTED, 1),
                Give(DIGNITY_OF_THE_EXALTED, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33907-01.htm"),
    (ANY, Meets(passed), "33907-07.html"),
    (ANY, Started, "33907-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10879ExaltedGuideToPower;

impl QuestScript for Q10879ExaltedGuideToPower {
    fn id(&self) -> i32 {
        10879
    }

    fn name(&self) -> &'static str {
        "Q10879_ExaltedGuideToPower"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10879_ExaltedGuideToPower"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_MISSION_LIST_5,
            MASTER_CYPHONA_CERTIFICATE,
            DINFORD_CERTIFICATE,
            SETTLEN_SERTIFICATE,
            ADMIRAL_KEUCEREUS_CERTIFICATE,
        ]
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
