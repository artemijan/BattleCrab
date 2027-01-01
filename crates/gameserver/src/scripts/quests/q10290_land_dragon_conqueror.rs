use crate::game_loop::quests::tables::Cond::{Holds, MinLevel};
use crate::game_loop::quests::tables::Press::{AcceptWith, Show};
use crate::game_loop::quests::tables::Step::{Adena, ExpSp, Finish, Give};
use crate::game_loop::quests::tables::When::{At, Completed, Created, HoldingAt};
use crate::game_loop::quests::tables::{ANY, Button, StartRule, TalkPage, TalkSteps};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::dragon_slayer;

const THEODRIC: i32 = 30755;
const ANTHARAS: i32 = 29068;
const PORTAL_STONE: i32 = 3865;
const SHABBY_NECKLACE: i32 = 15522;
const MIRACLE_NECKLACE: i32 = 15523;
const ANTHARAS_SLAYER_CIRCLET: i32 = 8568;
const MIN_LEVEL: i32 = 85;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "30755-00.htm"),
    (Holds(PORTAL_STONE, 1), "30755-01.htm"),
];

const BUTTONS: &[Button] = &[
    ("30755-03.html", Show),
    ("30755-04.htm", Show),
    ("30755-05.htm", AcceptWith(&[Give(SHABBY_NECKLACE, 1)])),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "30755-02.htm"),
    (ANY, HoldingAt(1, SHABBY_NECKLACE, 1), "30755-06.html"),
    (ANY, At(1), "30755-07.html"),
    (ANY, HoldingAt(2, MIRACLE_NECKLACE, 1), "30755-08.html"),
    (ANY, Completed, "30755-09.html"),
];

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
