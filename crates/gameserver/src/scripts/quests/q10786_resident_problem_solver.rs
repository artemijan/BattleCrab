//! Resident Problem Solver (10786) — port of
//! `dist/game/data/scripts/quests/Q10786_ResidentProblemSolver/`: Shuvann
//! asks an Ertheia at 61–65 to thin out the Fields of Massacre, 150 kills.
//! F176: the start button checks nothing; the port checks race and level.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Levels, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10405_kartias_seed::FIELDS_OF_MASSACRE_MONSTERS;

pub const QUEST_NAME: &str = "Q10786_ResidentProblemSolver";

const SHUVANN: i32 = 33867;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;
const KILL_COUNT_VAR: &str = "KillCount";
const KILL_MONSTERS_IN_THE_FIELDS_OF_MASSACRE: (i32, bool) = (578_611, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33867-00.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33867-01.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33867-03.htm", Show),
    ("33867-04.htm", Show),
    ("33867-05.htm", Accept),
    (
        "33867-08.html",
        ShowAndDo(
            2,
            &[StoryReward, ExpSpFrom(MIN_LEVEL, 38_226_567, 1500), Finish],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33867-02.htm"),
    (ANY, At(1), "33867-06.html"),
    (ANY, Started, "33867-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10786ResidentProblemSolver;

impl QuestScript for Q10786ResidentProblemSolver {
    fn id(&self) -> i32 {
        10786
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10786_ResidentProblemSolver"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FIELDS_OF_MASSACRE_MONSTERS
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
        kills::count_kill_at(ctx, 1, KILL_COUNT_VAR, 150);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(
            ctx,
            1,
            KILL_MONSTERS_IN_THE_FIELDS_OF_MASSACRE,
            KILL_COUNT_VAR,
        )
    }
}
