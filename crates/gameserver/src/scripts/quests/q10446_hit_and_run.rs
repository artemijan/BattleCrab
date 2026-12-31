//! Hit and Run (10446) — port of
//! `dist/game/data/scripts/quests/Q10446_HitAndRun/`: ten Narva orc prefects
//! for Bruener, with the party, once, from 99 after "An Impending Threat".
//! F176 on the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{AcceptOnce, Do, Show},
    StartRule,
    Step::{Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

const BRUENER: i32 = 33840;
const NARVA_ORC_PREFECT: i32 = 23322;
const ETERNAL_ENHANCEMENT_STONE: i32 = 35569;
const ELMORE_SUPPORT_BOX: i32 = 37020;
const MIN_LEVEL: i32 = 99;
const KILL_COUNT_VAR: &str = "KillCounts";

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33840-00.htm"),
    (Finished("Q10445_AnImpendingThreat"), "33840-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33840-02.htm", Show),
    ("33840-03.htm", Show),
    ("33840-04.htm", AcceptOnce(&[])),
    (
        "33840-07.html",
        Do(
            2,
            &[
                Give(ETERNAL_ENHANCEMENT_STONE, 1),
                Give(ELMORE_SUPPORT_BOX, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33840-01.htm"),
    (ANY, At(1), "33840-05.html"),
    (ANY, At(2), "33840-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10446HitAndRun;

impl QuestScript for Q10446HitAndRun {
    fn id(&self) -> i32 {
        10446
    }

    fn name(&self) -> &'static str {
        "Q10446_HitAndRun"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10446_HitAndRun"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[NARVA_ORC_PREFECT]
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
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= 10 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, (NARVA_ORC_PREFECT, false), KILL_COUNT_VAR)
    }
}
