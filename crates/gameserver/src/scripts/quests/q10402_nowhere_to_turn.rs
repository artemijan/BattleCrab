//! Nowhere to Turn (10402) — port of
//! `dist/game/data/scripts/quests/Q10402_NowhereToTurn/`: Eblune's hundred
//! Forsaken Plains kills.
//!
//! F176: Eblune's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10402_NowhereToTurn";

const EBLUNE: i32 = 33865;
pub(in crate::scripts) const FORSAKEN_PLAINS_MONSTERS: [i32; 8] = [
    20679, // Marsh Stalker
    20680, // Marsh Drake
    21017, // Fallen Orc
    21018, // Ancient Gargoyle
    21019, // Fallen Orc Archer
    21020, // Fallen Orc Shaman
    21021, // Sharp Talon Tiger
    21022, // Fallen Orc Captain
];

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;
const KILLED_COUNT: &str = "KILLED_COUNT";
/// The `NpcString` of the counter in the quest log.
const LOG: (i32, bool) = (540_211, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33865-08.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33865-09.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33865-02.htm", Show),
    ("33865-03.htm", Show),
    ("33865-04.htm", Accept),
    (
        "33865-07.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 9_115_741, 1315)],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33865-01.htm"),
    (ANY, At(1), "33865-05.html"),
    (ANY, Started, "33865-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10402NowhereToTurn;

impl QuestScript for Q10402NowhereToTurn {
    fn id(&self) -> i32 {
        10402
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10402_NowhereToTurn"
    }
    fn start_npcs(&self) -> &[i32] {
        &[EBLUNE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[EBLUNE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FORSAKEN_PLAINS_MONSTERS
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
        kills::count_each(ctx, 1, KILLED_COUNT, 100);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, LOG, KILLED_COUNT)
    }
}
