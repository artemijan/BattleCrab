//! Save the Souls (10793) — port of
//! `dist/game/data/scripts/quests/Q10793_SaveTheSouls/`: after 10792, Hatuba
//! has an Ertheia mage kill two hundred undead in the Forest of the Dead.
//! F176: the start button checks nothing; the port checks race, level and
//! class.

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
    18119, // Corpse of Deadman
    21547, // Corrupted Knight
    21548, // Resurrected Knight
    21549, // Corrupted Royal Guard
    21551, // Resurrected Royal Guard
    21553, // Trampled Man
    21555, // Slaughter Executioner
    21557, // Bone Snatcher
    21559, // Bone Maker
    21560, // Bone Shaper
    21561, // Sacrificed Man
];
pub(in crate::scripts) const MIN_LEVEL: i32 = 65;
pub(in crate::scripts) const MAX_LEVEL: i32 = 70;
pub(in crate::scripts) const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const KILL_THE_UNDEAD: (i32, bool) = (579_311, true);

/// The buttons on its pages.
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

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33849-02.htm"),
    (ANY, At(1), "33849-06.html"),
    (ANY, Started, "33849-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// Who may take the quest.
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
