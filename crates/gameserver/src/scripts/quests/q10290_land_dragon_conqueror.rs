//! Land Dragon Conqueror (10290) — port of
//! `dist/game/data/scripts/quests/Q10290_LandDragonConqueror/`: Antharas'
//! death for Theodric, whose shabby necklace remembers it, for the party or
//! the command channel at the kill, once, from 85 with a portal stone. F176 on
//! the start button. F237: only the necklace of the one who struck last was
//! looked at and changed, as often as the party had members.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Holds, MinLevel},
    Press::{AcceptWith, Show},
    StartRule,
    Step::{Adena, ExpSp, Finish, Give},
    TalkPage, TalkSteps,
    When::{At, Completed, Created, HoldingAt},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::dragon_slayer;

const THEODRIC: i32 = 30755;
const ANTHARAS: i32 = 29068;
const PORTAL_STONE: i32 = 3865;
const SHABBY_NECKLACE: i32 = 15522;
const MIRACLE_NECKLACE: i32 = 15523;
const ANTHARAS_SLAYER_CIRCLET: i32 = 8568;
const MIN_LEVEL: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "30755-00.htm"),
    (Holds(PORTAL_STONE, 1), "30755-01.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30755-03.html", Show),
    ("30755-04.htm", Show),
    // J, fixed: Java's re-press gives another necklace.
    ("30755-05.htm", AcceptWith(&[Give(SHABBY_NECKLACE, 1)])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "30755-02.htm"),
    (ANY, HoldingAt(1, SHABBY_NECKLACE, 1), "30755-06.html"),
    (ANY, At(1), "30755-07.html"),
    (ANY, HoldingAt(2, MIRACLE_NECKLACE, 1), "30755-08.html"),
    (ANY, Completed, "30755-09.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[
    ("30755-07.html", &[Give(SHABBY_NECKLACE, 1)]),
    (
        "30755-08.html",
        &[
            Adena(131_236),
            ExpSp(702_557, 168),
            Give(ANTHARAS_SLAYER_CIRCLET, 1),
            Finish,
        ],
    ),
];

pub struct Q10290LandDragonConqueror;

impl QuestScript for Q10290LandDragonConqueror {
    fn id(&self) -> i32 {
        10290
    }

    fn name(&self) -> &'static str {
        "Q10290_LandDragonConqueror"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10290_LandDragonConqueror"
    }

    fn start_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ANTHARAS]
    }

    fn quest_items(&self) -> &[i32] {
        &[MIRACLE_NECKLACE, SHABBY_NECKLACE]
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
    fn talk_steps(&self) -> &[TalkSteps] {
        TALK_STEPS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        dragon_slayer::prove(ctx, SHABBY_NECKLACE, MIRACLE_NECKLACE);
    }
}
