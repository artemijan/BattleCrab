//! In Search of the Eye of Argos (10416) — port of
//! `dist/game/data/scripts/quests/Q10416_InSearchOfTheEyeOfArgos/`: Janitt
//! (whom 10414 and 10415 lead to, though no finished quest is required) has
//! a non-Ertheia player kill two hundred beasts of
//! the valley at the Wall of Argos, then seek out the Eye of Argos. F176:
//! the start button checks nothing; the port checks race and level.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, NeedLevel, StoryReward},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10416_InSearchOfTheEyeOfArgos";

// NPCs
const JANITT: i32 = 33851;
const EYE_OF_ARGOS: i32 = 31683;
/// The beasts of the valley, hunted by 10416, 10796 and 10797.
pub(in crate::scripts) const MONSTERS: [i32; 8] = [
    21294, // Canyon Antelope
    21296, // Canyon Bandersnatch
    23311, // Valley Buffalo
    23312, // Valley Grendel
    21295, // Canyon Antelope Slave
    21297, // Canyon Bandersnatch Slave
    21299, // Valley Buffalo Slave
    21304, // Valley Grendel Slave
];
const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 75;
const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const DEFEAT_THE_BEASTS_OF_THE_VALLEY: (i32, bool) = (541_611, true);

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33851-06.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33851-07.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33851-02.htm", Show),
    ("33851-03.htm", Show),
    ("33851-04.htm", Accept),
    (
        "31683-02.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                ExpSp(178_732_196, 261),
                StoryReward,
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (JANITT, Created, "33851-01.htm"),
    (JANITT, At(1), "33851-05.html"),
    (JANITT, Completed, ALREADY_COMPLETED),
    (EYE_OF_ARGOS, At(2), "31683-01.html"),
];

pub struct Q10416InSearchOfTheEyeOfArgos;

impl QuestScript for Q10416InSearchOfTheEyeOfArgos {
    fn id(&self) -> i32 {
        10416
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10416_InSearchOfTheEyeOfArgos"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JANITT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JANITT, EYE_OF_ARGOS]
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
        kills::log_begun(ctx, 1, DEFEAT_THE_BEASTS_OF_THE_VALLEY, KILL_COUNT)
    }
}
