//! Time To Recover (10840) — port of
//! `dist/game/data/scripts/quests/Q10840_TimeToRecover/`: two hundred and
//! fifty of the Embryo, for Sherry's report, once, from 101 with the Blackbird
//! seal in the bag. F176 on the start button. F237: the last button paid at
//! any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Holds, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, Tell},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10839_blackbirds_name_value::{KILL_COUNT_VAR, count_embryo_kill};

const SHERRY: i32 = 34066;
const MONSTERS: [i32; 6] = [23512, 23509, 23507, 23508, 23510, 23511];
const BLACKBIRD_REPORT_SHERRY: i32 = 46137;
const BLACKBIRD_SEAL: i32 = 46132;
const MIN_LEVEL: i32 = 101;
const DEFEAT_THE_EMBRYO_3: (i32, bool) = (584_011, true);

const NEEDED: i32 = 250;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34066-00.htm"),
    (Holds(BLACKBIRD_SEAL, 1), "34066-03.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34066-02.htm", Show),
    ("34066-04.htm", Show),
    ("34066-05.htm", Accept),
    (
        "34066-08.html",
        Do(
            2,
            &[
                Give(BLACKBIRD_REPORT_SHERRY, 1),
                ExpSp(14_524_603_380, 34_858_800),
                Finish,
                Tell("Q10836_DisappearedClanMember", "REPORT"),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34066-01.htm"),
    (ANY, At(1), "34066-06.html"),
    (ANY, Started, "34066-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10840TimeToRecover;

impl QuestScript for Q10840TimeToRecover {
    fn id(&self) -> i32 {
        10840
    }

    fn name(&self) -> &'static str {
        "Q10840_TimeToRecover"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10840_TimeToRecover"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SHERRY]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SHERRY]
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
        count_embryo_kill(ctx, NEEDED);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, DEFEAT_THE_EMBRYO_3, KILL_COUNT_VAR)
    }
}
