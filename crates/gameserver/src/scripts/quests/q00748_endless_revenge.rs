//! Endless Revenge (748) — port of
//! `dist/game/data/scripts/quests/Q00748_EndlessRevenge/`, a repeatable
//! quest for 61–64 on the main class: Paterson sends the player to Shuvann,
//! who wants two hundred Slaughterer's Marks from the Fields of Massacre;
//! Captain Mathias pays.
//!
//! F193: Paterson's accept button and Shuvann's go-ahead button do their
//! work but show no page (Java returns nothing for them), so the dialog
//! just closed. The port shows the pages the buttons name. F176: the start
//! button checks nothing; the port checks the level band and the subclass.
//! Round 22: Shuvann's and Mathias's buttons answer at their own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10405_kartias_seed::FIELDS_OF_MASSACRE_MONSTERS;
use data::model::quest::state;

const PATERSON: i32 = 33864;
const SHUVANN: i32 = 33867;
const MATHIAS: i32 = 31340;
const SLAUGHTERER_MARK: i32 = 47053;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 64;

pub struct Q00748EndlessRevenge;

impl QuestScript for Q00748EndlessRevenge {
    fn id(&self) -> i32 {
        748
    }
    fn name(&self) -> &'static str {
        "Q00748_EndlessRevenge"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00748_EndlessRevenge"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PATERSON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PATERSON, SHUVANN, MATHIAS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FIELDS_OF_MASSACRE_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[SLAUGHTERER_MARK]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "petterzan_q0748_02.htm") {
            return Some(html);
        }
        ctx.is_subclass_active()
            .then(|| "petterzan_q0748_03.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "petterzan_q0748_04.htm" | "petterzan_q0748_05.htm" | "schwann_q0748_02.htm" => {}
            "petterzan_q0748_06.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            // J, fixed: Java acts on whichever NPC was last talked to; this button
            // answers at its own NPC only.
            "schwann_q0748_03.htm"
                if ctx.npc_id == SHUVANN && ctx.is_started() && ctx.is_cond(1) =>
            {
                ctx.set_cond(2, false);
            }
            "captain_mathias_q0748_03.htm"
                if ctx.npc_id == MATHIAS && ctx.is_started() && ctx.is_cond(3) =>
            {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest_type(QuestType::Repeatable, true);
                ctx.add_exp_and_sp(49177227, 3193);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            ctx.set_state(state::CREATED);
            return Some(ctx.no_quest_html());
        }
        let npc = ctx.npc_id;
        let page = if ctx.is_created() {
            (npc == PATERSON).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "petterzan_q0748_01.htm"
                } else {
                    "petterzan_q0748_02.htm"
                }
            })
        } else {
            match (npc, ctx.cond()) {
                (PATERSON, _) => Some("petterzan_q0748_07.htm"),
                (SHUVANN, 1) => Some("schwann_q0748_01.htm"),
                (SHUVANN, 2) => Some("schwann_q0748_04.htm"),
                (SHUVANN, 3) => Some("schwann_q0748_05.htm"),
                (MATHIAS, 1 | 2) => Some("captain_mathias_q0748_01.htm"),
                (MATHIAS, 3) => Some("captain_mathias_q0748_02.htm"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(2)
            && ctx.give_item_randomly(SLAUGHTERER_MARK, 1, 200, 1.0, true)
        {
            ctx.set_cond(3, true);
        }
    }
}
