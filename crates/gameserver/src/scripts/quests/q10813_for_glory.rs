//! For Glory (10813) — port of
//! `dist/game/data/scripts/quests/Q10813_ForGlory/`: eighty fights in the
//! Olympiad, won or lost, for the Butler's certificate, once, from 99 while
//! Lionel's first test is on. F176 on the start button. F237: the button that
//! paid answered with the page for too low a level. The Ceremony of Chaos
//! counts too.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Begun, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Finish, Give, NeedLevel, Take, Tell},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::exalted::{self, PROOF_OF_BATTLE};

const MYSTERIOUS_BUTLER: i32 = 33685;
const MYSTERIOUS_BUTLER_CERTIFICATE: i32 = 45624;
const BATTLE_QUIKCK_HEALING_POTION: i32 = 45945;
const MIN_LEVEL: i32 = 99;

const NEEDED: i64 = 80;
const MAIN: &str = "Q10811_ExaltedOneWhoFacesTheLimit";

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33685-09.htm"),
    (Begun(MAIN), "33685-07.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33685-02.htm", Show),
    ("33685-03.htm", Show),
    ("33685-04.html", Accept),
    (
        "33685-06.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                Take(PROOF_OF_BATTLE, -1),
                Give(BATTLE_QUIKCK_HEALING_POTION, 120),
                Give(MYSTERIOUS_BUTLER_CERTIFICATE, 1),
                Finish,
                Tell(MAIN, "SUBQUEST_FINISHED_NOTIFY"),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33685-01.htm"),
    (ANY, At(1), "33685-08.html"),
    (ANY, At(2), "33685-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10813ForGlory;

impl QuestScript for Q10813ForGlory {
    fn id(&self) -> i32 {
        10813
    }

    fn name(&self) -> &'static str {
        "Q10813_ForGlory"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10813_ForGlory"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_BUTLER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MYSTERIOUS_BUTLER]
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_BATTLE]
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

    fn handles_olympiad_results(&self) -> bool {
        true
    }

    /// J, fixed: Java registers this listener on the global players'
    /// container, but `OlympiadGameNormal` raises `ON_OLYMPIAD_MATCH_RESULT`
    /// on the Olympiad's own container and the global one only, so in Java
    /// no fight ever gives a proof. The port gives one to the winner and
    /// the loser, as the listener means (none for a tie, whose null winner
    /// the listener would trip over first).
    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, won: Option<bool>) {
        exalted::olympiad_proof(ctx, won, NEEDED);
    }

    fn handles_ceremony_results(&self) -> bool {
        true
    }

    /// A proof whoever won, as in the Olympiad.
    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        self.on_olympiad_match_result(ctx, Some(true));
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
