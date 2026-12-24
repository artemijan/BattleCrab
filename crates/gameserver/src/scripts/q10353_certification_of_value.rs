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

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10353_CertificationOfValue";

const RIEYI: i32 = 33155;
pub(super) const KYUORI: i32 = 33358;
/// The kill log shows this dummy's name.
pub(super) const DUMMY_MONSTER: i32 = 33349;
pub(super) const TOWER_OF_INSOLENCE_MONSTERS: [i32; 37] = [
    23044, 23045, 23046, 23047, 23048, 23049, 23050, 23051, 23052, 23053, 23054, 23055, 23056,
    23057, 23058, 23059, 23060, 23061, 23062, 23063, 23064, 23065, 23066, 23067, 23068, 23101,
    23102, 23103, 23104, 23105, 23106, 23107, 23108, 23109, 23110, 23111, 23112,
];
pub(super) const TOKEN_OF_INSOLENCE_TOWER: i32 = 17624;

const MIN_LEVEL: i32 = 48;
const KILL_COUNT_VAR: &str = "KillCount";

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33155-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33155-02.htm" | "33155-03.htm" | "33155-04.htm" | "33155-07.html"
            | "33155-08.html" | "33155-09.html" | "33358-02.html" => {}
            "33155-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // J, fixed: Java acts on whichever NPC was last talked to; Kyuori's
            // buttons answer at her only.
            "33358-03.html" if ctx.npc_id == KYUORI && ctx.is_started() && ctx.is_cond(1) => {
                ctx.set_cond(2, true)
            }
            "33358-06.html" if ctx.npc_id == KYUORI && ctx.is_started() && ctx.is_cond(3) => {
                ctx.add_exp_and_sp(3000000, 720);
                ctx.give_items(TOKEN_OF_INSOLENCE_TOWER, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == RIEYI).then_some("33155-01.htm")
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (RIEYI, 1) => Some("33155-06.html"),
                (KYUORI, 1) => Some("33358-01.html"),
                (KYUORI, 2) => Some("33358-04.html"),
                (KYUORI, 3) => Some("33358-05.html"),
                _ => None,
            }
        } else if ctx.npc_id == RIEYI {
            Some("33155-00a.html")
        } else {
            Some("33358-00.html")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, count.to_string());
        if count >= 10 {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return Vec::new();
        }
        let count = ctx.get_int(KILL_COUNT_VAR);
        if count > 0 {
            vec![(DUMMY_MONSTER, false, count)]
        } else {
            Vec::new()
        }
    }
}
