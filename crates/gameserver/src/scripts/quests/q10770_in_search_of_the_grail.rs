//! In Search of the Grail (10770) — port of
//! `dist/game/data/scripts/quests/Q10770_InSearchOfTheGrail/`: Lorain sends
//! an Ertheia after twenty Mysterious Fragments in Cruma Marshlands, for
//! Janssen in Dion.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, Button,
    Cond::{MinLevel, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, SetCond, StoryReward, Take},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10770_InSearchOfTheGrail";

// NPCs
const LORAIN: i32 = 30673;
const JANSSEN: i32 = 30484;
const MONSTERS: [i32; 5] = [
    20213, // Porta
    20214, // Excuro
    20216, // Ricenseo
    20217, // Krator
    21036, // Shindebarn
];
const MYSTERIOUS_FRAGMENT: i32 = 39711;

const MIN_LEVEL: i32 = 40;
const DROP_RATE: f64 = 0.4;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "30673-00.htm"),
    (MinLevel(MIN_LEVEL), "30673-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30673-02.htm", Show),
    ("30673-03.htm", Show),
    ("30673-04.htm", Show),
    ("30673-05.htm", Accept),
    (
        "30484-02.html",
        ShowAndDo(2, &[Take(MYSTERIOUS_FRAGMENT, -1), SetCond(3)]),
    ),
    (
        "30484-04.html",
        ShowAndDo(3, &[StoryReward, ExpSp(4_175_045, 562), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (LORAIN, Created, "30673-01.htm"),
    (LORAIN, At(1), "30673-06.html"),
    (LORAIN, At(2), "30673-07.html"),
    (LORAIN, Completed, ALREADY_COMPLETED),
    (JANSSEN, At(2), "30484-01.html"),
    (JANSSEN, At(3), "30484-03.html"),
];

pub struct Q10770InSearchOfTheGrail;

impl QuestScript for Q10770InSearchOfTheGrail {
    fn id(&self) -> i32 {
        10770
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10770_InSearchOfTheGrail"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LORAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LORAIN, JANSSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[MYSTERIOUS_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_without_npc(ctx, 1, (MYSTERIOUS_FRAGMENT, 20, DROP_RATE), true);
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
