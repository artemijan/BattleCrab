//! Blackbirds Name Value (10839) — port of
//! `dist/game/data/scripts/quests/Q10839_BlackbirdsNameValue/`: two hundred of
//! the Embryo, for Laffian's report, once, from 101 with the Blackbird seal in
//! the bag. F176 on the start button. F237: the last button paid at any step.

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

const LAFFIAN: i32 = 34065;
const MONSTERS: [i32; 4] = [23512, 23509, 23507, 23508];
const BLACKBIRD_REPORT_LAFFIAN: i32 = 46136;
const BLACKBIRD_SEAL: i32 = 46132;
const MIN_LEVEL: i32 = 101;
pub(in crate::scripts) const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_THE_EMBRYO_2: (i32, bool) = (583_911, true);

const NEEDED: i32 = 200;
/// `onKill` here and in Time to Recover (10840): one more embryo at cond 1,
/// and the step at `needed`.
pub(in crate::scripts) fn count_embryo_kill(ctx: &mut QuestCtx, needed: i32) {
    if !ctx.has_qs() {
        return;
    }
    if !ctx.is_cond(1) {
        return;
    }
    kills::count_kill(ctx, KILL_COUNT_VAR, needed, 2);
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34065-00.htm"),
    (Holds(BLACKBIRD_SEAL, 1), "34065-03.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34065-02.htm", Show),
    ("34065-04.htm", Show),
    ("34065-05.htm", Show),
    ("34065-06.htm", Accept),
    (
        "34065-09.html",
        Do(
            2,
            &[
                Give(BLACKBIRD_REPORT_LAFFIAN, 1),
                ExpSp(12_103_836_150, 2_904_900),
                Finish,
                Tell("Q10836_DisappearedClanMember", "REPORT"),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34065-01.htm"),
    (ANY, At(1), "34065-07.html"),
    (ANY, Started, "34065-08.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10839BlackbirdsNameValue;

impl QuestScript for Q10839BlackbirdsNameValue {
    fn id(&self) -> i32 {
        10839
    }

    fn name(&self) -> &'static str {
        "Q10839_BlackbirdsNameValue"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10839_BlackbirdsNameValue"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LAFFIAN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LAFFIAN]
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
        kills::log_begun(ctx, 1, DEFEAT_THE_EMBRYO_2, KILL_COUNT_VAR)
    }
}
