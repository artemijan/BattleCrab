use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Levels, Mage, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10793_SaveTheSouls";

const HATUBA: i32 = 33849;
const MONSTERS: [i32; 11] = [
    18119, 21547, 21548, 21549, 21551, 21553, 21555, 21557, 21559, 21560, 21561,
];
pub(in crate::scripts) const MIN_LEVEL: i32 = 65;
pub(in crate::scripts) const MAX_LEVEL: i32 = 70;
pub(in crate::scripts) const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const KILL_THE_UNDEAD: (i32, bool) = (579_311, true);

const BUTTONS: &[Button] = &[
    ("33849-03.htm", Show),
    ("33849-04.htm", Show),
    ("33849-05.htm", Accept),
    (
        "33849-08.html",
        ShowAndDo(
            2,
            &[StoryReward, ExpSpFrom(MIN_LEVEL, 86_636_593, 226), Finish],
        ),
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "33849-02.htm"),
    (ANY, At(1), "33849-06.html"),
    (ANY, Started, "33849-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const START: &[StartRule] = &[
    (Race(ERTHEIA), "33849-00.htm"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33849-01.htm"),
    (Mage, "33849-01.htm"),
];

pub struct Q10793SaveTheSouls;

impl QuestScript for Q10793SaveTheSouls {
    fn id(&self) -> i32 {
        10793
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10793_SaveTheSouls"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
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
        kills::count_kill_at(ctx, 1, KILL_COUNT, 200);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, KILL_THE_UNDEAD, KILL_COUNT)
    }
}
