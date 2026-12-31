//! The Lost Garden Of Spirits (10830) — port of
//! `dist/game/data/scripts/quests/Q10830_TheLostGardenOfSpirits/`: a hundred
//! charges of unstable energy from the spirits of the garden, for Cyphona,
//! once, from 100 after "In Search of the Cause". F176 on the start button.
//! F237: the last button paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const CYPHONIA: i32 = 34055;
const MONSTERS: [i32; 8] = [23550, 23551, 23552, 23553, 23555, 23556, 23557, 23558];
const UNSTABLE_SPIRITS_ENERGY: i32 = 45821;
const SOE: i32 = 46158;
const MIN_LEVEL: i32 = 100;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34055-00.htm"),
    (Finished("Q10829_InSearchOfTheCause"), "34055-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34055-02.htm", Show),
    ("34055-03.htm", Show),
    ("34055-04.htm", Accept),
    (
        "34055-07.html",
        Do(2, &[Give(SOE, 1), ExpSp(1_637_472_704, 14_237_820), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34055-01.htm"),
    (ANY, At(1), "34055-05.html"),
    (ANY, Started, "34055-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10830TheLostGardenOfSpirits;

impl QuestScript for Q10830TheLostGardenOfSpirits {
    fn id(&self) -> i32 {
        10830
    }

    fn name(&self) -> &'static str {
        "Q10830_TheLostGardenOfSpirits"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10830_TheLostGardenOfSpirits"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CYPHONIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CYPHONIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[UNSTABLE_SPIRITS_ENERGY]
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
        kills::collect(ctx, 1, (UNSTABLE_SPIRITS_ENERGY, 100, 0.5), true);
    }
}
