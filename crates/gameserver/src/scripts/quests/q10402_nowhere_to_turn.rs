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
pub(in crate::scripts) const FORSAKEN_PLAINS_MONSTERS: [i32; 8] =
    [20679, 20680, 21017, 21018, 21019, 21020, 21021, 21022];

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;
const KILLED_COUNT: &str = "KILLED_COUNT";
const LOG: (i32, bool) = (540_211, true);

const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33865-08.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33865-09.htm"),
];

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
