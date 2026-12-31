//! Certification of Value (10353) — port of
//! `dist/game/data/scripts/quests/Q10353_CertificationOfValue/`: Rieyi of
//! the Krasis sends the player to Kyuori in the Tower of Insolence, ten
//! kills there, and a Token of Insolence.
//!
//! Neither Rieyi (33155) nor Kyuori (33358) spawns anywhere in Salvation's
//! data, so the quest runs only where a GM places them. Rieyi's buff and
//! teleport buttons name a `Rieye` script that does not exist, in Java as
//! here.
//!
//! F181: Kyuori's go-ahead and reward buttons check no step: the reward
//! paid right after the start, and the go-ahead sent a finished hunt back.
//! The port takes each at its own step. F176: Rieyi's start button checks
//! nothing; the port checks her offer. Round 22: Kyuori's buttons answer
//! at her only.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10353_CertificationOfValue";

const RIEYI: i32 = 33155;
pub(in crate::scripts) const KYUORI: i32 = 33358;
/// The kill log shows this dummy's name.
pub(in crate::scripts) const DUMMY_MONSTER: (i32, bool) = (33349, false);
pub(in crate::scripts) const TOWER_OF_INSOLENCE_MONSTERS: [i32; 37] = [
    23044, 23045, 23046, 23047, 23048, 23049, 23050, 23051, 23052, 23053, 23054, 23055, 23056,
    23057, 23058, 23059, 23060, 23061, 23062, 23063, 23064, 23065, 23066, 23067, 23068, 23101,
    23102, 23103, 23104, 23105, 23106, 23107, 23108, 23109, 23110, 23111, 23112,
];
pub(in crate::scripts) const TOKEN_OF_INSOLENCE_TOWER: i32 = 17624;

const MIN_LEVEL: i32 = 48;
const KILL_COUNT_VAR: &str = "KillCount";

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "33155-00.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (RIEYI, Created, "33155-01.htm"),
    (RIEYI, At(1), "33155-06.html"),
    (RIEYI, Completed, "33155-00a.html"),
    (KYUORI, At(1), "33358-01.html"),
    (KYUORI, At(2), "33358-04.html"),
    (KYUORI, At(3), "33358-05.html"),
    (ANY, Completed, "33358-00.html"),
];

pub struct Q10353CertificationOfValue;

impl QuestScript for Q10353CertificationOfValue {
    fn id(&self) -> i32 {
        10353
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10353_CertificationOfValue"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RIEYI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RIEYI, KYUORI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &TOWER_OF_INSOLENCE_MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33155-02.htm" | "33155-03.htm" | "33155-04.htm" | "33155-07.html"
            | "33155-08.html" | "33155-09.html" | "33358-02.html" => {}
            "33155-05.html" => {
                ctx.accept_quest()?;
            }
            // J, fixed: Java acts on whichever NPC was last talked to; Kyuori's
            // buttons answer at her only.
            "33358-03.html" if ctx.npc_id == KYUORI && ctx.is_started() && ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "33358-06.html" if ctx.npc_id == KYUORI && ctx.is_started() && ctx.is_cond(3) => {
                ctx.add_exp_and_sp(3_000_000, 720);
                ctx.give_items(TOKEN_OF_INSOLENCE_TOWER, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::count_kill_at(ctx, 2, KILL_COUNT_VAR, 10);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 2, DUMMY_MONSTER, KILL_COUNT_VAR)
    }
}
