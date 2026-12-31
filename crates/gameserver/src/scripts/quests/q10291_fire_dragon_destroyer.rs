//! Fire Dragon Destroyer (10291) — port of
//! `dist/game/data/scripts/quests/Q10291_FireDragonDestroyer/`: Valakas' death
//! for Klein, whose poor necklace remembers it, for the party or the command
//! channel at the kill, once, from 85 with a floating stone. F176 on the start
//! button.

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

const KLEIN: i32 = 31540;
const VALAKAS: i32 = 29028;
const FLOATING_STONE: i32 = 7267;
const POOR_NECKLACE: i32 = 15524;
const VALOR_NECKLACE: i32 = 15525;
const VALAKAS_SLAYER_CIRCLET: i32 = 8567;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(85), "31540-00.htm"),
    (Holds(FLOATING_STONE, 1), "31540-01.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31540-03.html", Show),
    ("31540-04.htm", Show),
    // J, fixed: Java's re-press gives another necklace.
    ("31540-05.htm", AcceptWith(&[Give(POOR_NECKLACE, 1)])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "31540-02.htm"),
    (ANY, HoldingAt(1, POOR_NECKLACE, 1), "31540-06.html"),
    (ANY, At(1), "31540-07.html"),
    (ANY, HoldingAt(2, VALOR_NECKLACE, 1), "31540-08.html"),
    (ANY, Completed, "31540-09.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[
    ("31540-07.html", &[Give(POOR_NECKLACE, 1)]),
    (
        "31540-08.html",
        &[
            Adena(126_549),
            ExpSp(717_291, 172),
            Give(VALAKAS_SLAYER_CIRCLET, 1),
            Finish,
        ],
    ),
];

pub struct Q10291FireDragonDestroyer;

impl QuestScript for Q10291FireDragonDestroyer {
    fn id(&self) -> i32 {
        10291
    }

    fn name(&self) -> &'static str {
        "Q10291_FireDragonDestroyer"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10291_FireDragonDestroyer"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[VALAKAS]
    }

    fn quest_items(&self) -> &[i32] {
        &[POOR_NECKLACE, VALOR_NECKLACE]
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
        dragon_slayer::prove(ctx, POOR_NECKLACE, VALOR_NECKLACE);
    }
}
