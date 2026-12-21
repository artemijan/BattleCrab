//! In Search of the Nest (109) — port of
//! `dist/game/data/scripts/quests/Q00109_InSearchOfTheNest/`. Primeval
//! Isle, level 81+: Pierce → the scout's corpse (note, cond 2) → back to
//! Pierce (cond 3) → Kahman pays out. **One-time** (`exitQuest(false)`).
//!
//! F61: Java's `onEvent` returns a constant `null`, so none of the four
//! steps shows its page (the accept text, the note, Pierce's thanks,
//! Kahman's payout). Each step here shows its page when it applies.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00109_InSearchOfTheNest";

const PIERCE: i32 = 31553;
const SCOUTS_CORPSE: i32 = 32015;
const KAHMAN: i32 = 31554;
const SCOUTS_NOTE: i32 = 14858;
const MIN_LEVEL: i32 = 81;

pub struct Q00109InSearchOfTheNest;

impl QuestScript for Q00109InSearchOfTheNest {
    fn id(&self) -> i32 {
        109
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00109_InSearchOfTheNest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIERCE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIERCE, SCOUTS_CORPSE, KAHMAN]
    }
    fn quest_items(&self) -> &[i32] {
        &[SCOUTS_NOTE]
    }

    /// `addCondMinLevel(81, "31553-04.htm")`.
    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31553-04.htm".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == PIERCE).then_some("31553-01.htm")
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (PIERCE, 1) => Some("31553-03.html"),
                (PIERCE, 2) => Some("31553-05.html"),
                (PIERCE, 3) => Some("31553-07.html"),
                (SCOUTS_CORPSE, 1) => Some("32015-01.html"),
                (SCOUTS_CORPSE, 2) => Some("32015-03.html"),
                (KAHMAN, 3) => Some("31554-01.html"),
                _ => None,
            }
        } else if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "31553-02.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "32015-02.html" if ctx.is_cond(1) => {
                ctx.give_items(SCOUTS_NOTE, 1);
                ctx.set_cond(2, true);
            }
            "31553-06.html" if ctx.is_cond(2) => {
                ctx.take_items(SCOUTS_NOTE, -1);
                ctx.set_cond(3, true);
            }
            "31554-02.html" if ctx.is_cond(3) => {
                ctx.give_adena(900990, true);
                ctx.add_exp_and_sp(8550000, 2052);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }
}
