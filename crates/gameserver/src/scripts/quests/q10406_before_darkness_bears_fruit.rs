//! Before Darkness Bears Fruit (10406) — port of
//! `dist/game/data/scripts/quests/Q10406_BeforeDarknessBearsFruit/`: after
//! Kartia's Seed, Shuvann wants ten of Kartia's flowers cut down. F176: the
//! start button checks nothing; the port checks race, level and 10405.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;

pub const QUEST_NAME: &str = "Q10406_BeforeDarknessBearsFruit";

const SHUVANN: i32 = 33867;
const KARTIAS_FLOWER: i32 = 19470;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;
const KILLED_COUNT: &str = "KILLED_COUNT";

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33867-08.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33867-09.htm"),
    (
        Finished(super::q10405_kartias_seed::QUEST_NAME),
        "33867-09.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33867-02.htm", Show),
    ("33867-03.htm", Show),
    ("33867-04.htm", Accept),
    (
        "33867-07.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 13_561_681, 750)],
        ),
    ),
];

pub struct Q10406BeforeDarknessBearsFruit;

impl QuestScript for Q10406BeforeDarknessBearsFruit {
    fn id(&self) -> i32 {
        10406
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10406_BeforeDarknessBearsFruit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KARTIAS_FLOWER]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33867-01.htm", "33867-05.html", "33867-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::count_each(ctx, 1, KILLED_COUNT, 10);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (KARTIAS_FLOWER, false), KILLED_COUNT)
    }
}
