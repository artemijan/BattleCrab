//! Meeting Sirra (10285) — port of
//! `dist/game/data/scripts/quests/Q10285_MeetingSirra/`: after Acquisition
//! of Divine Sword, from 82, Jinia, Kegor and Sirra talk in the hideout
//! ([`crate::scripts::instances::jinia_guild_hideout`], memo state 1, `ex` 0–5), then Freya's
//! Steward sends the player to Jinia at the castle gate (memo state 2) and
//! through the Ice Queen's Castle ([`crate::scripts::ai::bosses::freya::ice_queens_castle`], which makes
//! memo state 3). F176 on the start button; F207 on the steward's teleport,
//! which asked only for the level. F208: Jinia's last page closed the
//! hideout, so its "Leave the Hall" button had no Jinia left to answer it.
//! Round 9: the hideout's step buttons work only at the NPC whose page
//! carries them, and "Leave the Hall" shows Jinia's farewell page.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10285_MeetingSirra";

const RAFFORTY: i32 = 32020;
const FREYAS_STEWARD: i32 = 32029;
const JINIA: i32 = 32760;
const KEGOR: i32 = 32761;
const SIRRA: i32 = 32762;
/// Jinia at the castle gate.
const JINIA2: i32 = 32781;
const EXIT_LOC: (i32, i32, i32) = (113_793, -109_342, -845);
const FREYA_LOC: (i32, i32, i32) = (103_045, -124_361, -2768);
const SIRRA_LOC: (i32, i32, i32, i32) = (-23905, -8790, -5384, 56238);
const MIN_LEVEL: i32 = 82;

/// The step of the hideout talk.
const STEP: &str = "ex";
/// `STEP` while Sirra waits to be spoken to.
pub const SIRRA_WAITS: i32 = 3;

const THERE_S_NOTHING_YOU_CAN_T_SAY_I_CAN_T_LISTEN_TO_YOU_ANYMORE: i32 = 528_551;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32020-04.htm"),
    (
        Finished(super::q10284_acquisition_of_divine_sword::QUEST_NAME),
        "32020-04.htm",
    ),
];

pub struct Q10285MeetingSirra;

/// What Rafforty says while this quest, or one of the two after it (10286 and
/// 10287), is not under way: his offer, or `done` once it is completed. Nobody
/// else has a word then. `None` for a started quest.
pub(in crate::scripts) fn rafforty_opens(ctx: &mut QuestCtx, done: &str) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_started() {
        return None;
    }
    let page = match ctx.npc_id {
        RAFFORTY if ctx.is_completed() => done,
        RAFFORTY => "32020-01.htm",
        _ => return Some(ctx.no_quest_html()),
    };
    Some(page.to_string())
}

/// `STEP`, -1 when the hideout talk is not on.
#[must_use]
pub fn hideout_step(ctx: &QuestCtx) -> i32 {
    if ctx.is_started() && ctx.is_memo_state(1) {
        ctx.get_int(STEP)
    } else {
        -1
    }
}

/// Sirra appears in hideout `world`.
pub fn bring_sirra(ctx: &mut QuestCtx, world: i32) {
    call_sirra(
        ctx,
        world,
        THERE_S_NOTHING_YOU_CAN_T_SAY_I_CAN_T_LISTEN_TO_YOU_ANYMORE,
    );
}

/// Sirra appears in hideout `world` with these words.
pub fn call_sirra(ctx: &mut QuestCtx, world: i32, words: i32) {
    if let Some(sirra) = ctx.add_spawn(SIRRA, SIRRA_LOC, false, 0, world) {
        ctx.npc_say_of(sirra, words);
    }
}

impl QuestScript for Q10285MeetingSirra {
    fn id(&self) -> i32 {
        10285
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10285_MeetingSirra"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY, JINIA, KEGOR, SIRRA, JINIA2, FREYAS_STEWARD]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let step = hideout_step(ctx);
        match event {
            "32020-02.htm" => {}
            "32020-03.htm" => {
                if ctx.accept_quest()? {
                    ctx.set_memo_state(1);
                }
            }
            "32760-02.html" if step == 0 && ctx.npc_id == JINIA => {
                ctx.set_var(STEP, "1");
                ctx.set_cond(3, true);
            }
            "32761-02.html" if step == 1 && ctx.npc_id == KEGOR => {
                ctx.set_var(STEP, "2");
                ctx.set_cond(4, true);
            }
            "32760-05.html" if step == 2 => {}
            "32760-06.html" if step == 2 && ctx.npc_id == JINIA => {
                let world = ctx.npc_instance();
                bring_sirra(ctx, world);
                ctx.set_var(STEP, SIRRA_WAITS.to_string());
                ctx.set_cond(5, true);
            }
            "32762-02.html" | "32762-03.html" | "32762-04.html" | "32762-05.html"
            | "32762-06.html" | "32762-07.html"
                if step == SIRRA_WAITS => {}
            "32762-08.html" if step == SIRRA_WAITS && ctx.npc_id == SIRRA => {
                ctx.set_var(STEP, "4");
                ctx.set_cond(6, true);
                ctx.delete_npc();
            }
            "32760-09.html" | "32760-10.html" | "32760-11.html" if step == 4 => {}
            "32760-12.html" if step == 4 && ctx.npc_id == JINIA => {
                ctx.set_var(STEP, "5");
                ctx.set_cond(7, true);
            }
            "32760-13.html" if step == 5 && ctx.npc_id == JINIA => {
                ctx.unset(STEP);
                ctx.set_memo_state(2);
            }
            "32760-14.html" => {
                if ctx.npc_id != JINIA || !ctx.is_memo_state(2) {
                    return None;
                }
                ctx.leave_instance_to(EXIT_LOC);
            }
            "32781-02.html" | "32781-03.html" if ctx.is_memo_state(2) => {}
            "TELEPORT" => {
                if ctx.npc_id == FREYAS_STEWARD
                    && ctx.is_memo_state(2)
                    && ctx.player_level() >= MIN_LEVEL
                {
                    ctx.teleport_to(FREYA_LOC.0, FREYA_LOC.1, FREYA_LOC.2);
                }
                return None;
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(page) = rafforty_opens(ctx, "32020-05.htm") {
            return Some(page);
        }
        let memo = ctx.memo_state();
        let page = match (ctx.npc_id, memo, hideout_step(ctx)) {
            (RAFFORTY, 1, _) if ctx.player_level() >= MIN_LEVEL => "32020-06.html",
            (RAFFORTY, 1, _) => "32020-09.html",
            (RAFFORTY, 2, _) => "32020-07.html",
            (RAFFORTY, 3, _) => {
                ctx.give_adena(283_425, true);
                ctx.add_exp_and_sp(939_075, 83_855);
                ctx.exit_quest(false, true);
                "32020-08.html"
            }
            (JINIA, 1, 0) => "32760-01.html",
            (JINIA, 1, 1) => "32760-03.html",
            (JINIA, 1, 2) => "32760-04.html",
            (JINIA, 1, 3) => "32760-07.html",
            (JINIA, 1, 4) => "32760-08.html",
            (JINIA, 1, 5) => "32760-15.html",
            (JINIA, 2, _) => "32760-13.html",
            (KEGOR, 1, 1) => "32761-01.html",
            (KEGOR, 1, 2) => "32761-03.html",
            (KEGOR, 1, 3) => "32761-04.html",
            (SIRRA, 1, 3) => "32762-01.html",
            (SIRRA, 1, 4) => "32762-09.html",
            (JINIA2, 2, _) => "32781-01.html",
            (JINIA2, 3, _) => "32781-04.html",
            (FREYAS_STEWARD, 2, _) => {
                ctx.set_cond(8, true);
                "32029-01.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
