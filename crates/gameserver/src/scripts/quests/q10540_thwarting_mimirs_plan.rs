//! Thwarting Mimir's Plan (10540) — port of
//! `dist/game/data/scripts/quests/Q10540_ThwartingMimirsPlan/`: Mimir's death
//! for Krenaht, for every one of the party near it, once, from 100. F176 on
//! the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const KRENAHT: i32 = 34237;
const MIMIR: i32 = 26137;
const MIN_LEVEL: i32 = 100;
const GIANTS_SCROLL_R_GRADE_WEAPON: i32 = 36386;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34237-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34237-02.htm", Show),
    ("34237-03.htm", Show),
    ("34237-04.htm", Accept),
    (
        "34237-06.html",
        Do(
            2,
            &[
                Give(GIANTS_SCROLL_R_GRADE_WEAPON, 1),
                ExpSp(3_954_960_000, 9_491_880),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34237-01.htm"),
    (ANY, At(1), "34237-04.htm"),
    (ANY, Started, "34237-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10540ThwartingMimirsPlan;

impl QuestScript for Q10540ThwartingMimirsPlan {
    fn id(&self) -> i32 {
        10540
    }

    fn name(&self) -> &'static str {
        "Q10540_ThwartingMimirsPlan"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10540_ThwartingMimirsPlan"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[MIMIR]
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

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_within_reach(ctx, false);
    }
}
