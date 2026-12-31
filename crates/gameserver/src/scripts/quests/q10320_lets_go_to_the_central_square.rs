//! Let's Go To The Central Square (10320) — port of
//! `dist/game/data/scripts/quests/Q10320_LetsGoToTheCentralSquare/`, the first
//! step of Talking Island's newbie chain.
//!
//! Pantheon sends the player to Theodore in the central square.
//!
//! Not ported on purpose: Java flags a new non-Ertheia character
//! (`TI_presentation_movie`) and plays the island's presentation movie (101 /
//! 102) on the first walk into the square's zone (200034). Nothing in the
//! quest depends on it.

use crate::game_loop::quests::tables::POINT_THE_ARROW;
use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{MaxLevel, NotRace},
    Press::{AcceptWith, DoWhen, Show},
    StartRule,
    Step::{ExpSp, Finish},
    TalkPage,
    When::{Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10320_LetsGoToTheCentralSquare";

// NPCs
const PANTHEON: i32 = 32972;
const THEODORE: i32 = 32975;

const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MaxLevel(MAX_LEVEL), "32972-01a.html"),
    (NotRace(ERTHEIA), "32972-01b.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (PANTHEON, Created, "32972-01.htm"),
    (PANTHEON, Started, "32972-04.html"),
    (PANTHEON, Completed, "32972-05.html"),
    (ANY, Created, "32975-04.html"),
    (ANY, Started, "32975-01.html"),
    (ANY, Completed, "32975-03.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32972-03.html", AcceptWith(POINT_THE_ARROW)),
    ("32972-02.htm", Show),
    ("32975-02.html", DoWhen(Started, &[ExpSp(84, 5), Finish])),
];

/// [`QuestCtx::press`], showing a tutorial window along with one of the pages.
/// Also Qualifications of the Seeker (10321).
pub(in crate::scripts) fn press_and_guide(
    ctx: &mut QuestCtx,
    buttons: &[Button],
    event: &str,
    (guided, tutorial): (&str, i32),
) -> Option<String> {
    let page = ctx.press(buttons, event)?;
    if page == guided {
        ctx.tutorial_show_id(tutorial);
    }
    Some(page)
}

pub struct Q10320LetsGoToTheCentralSquare;

impl QuestScript for Q10320LetsGoToTheCentralSquare {
    fn id(&self) -> i32 {
        10320
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10320_LetsGoToTheCentralSquare"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PANTHEON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PANTHEON, THEODORE]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        press_and_guide(ctx, BUTTONS, event, ("32972-03.html", 9))
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
