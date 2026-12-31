//! Penny, who hands out the guild's missions.
//!
//! Callers: the altar and fairy, Kartia, Isle of Souls, Seal of Shilen and
//! special boss missions, and the Harnak Underground Ruins (561) and Bloody
//! Swampland (563) ones.

use crate::game_loop::quests::QuestCtx;
use crate::game_loop::quests::tables::DONE_FOR_TODAY;

pub(in crate::scripts) const PENNY: i32 = 34413;

/// Penny's answer about a mission done today; `None` from any other npc, and
/// once the mission can be taken again ([`QuestCtx::done_today`]).
pub(in crate::scripts) fn done_today(ctx: &mut QuestCtx) -> Option<String> {
    if ctx.npc_id != PENNY {
        return None;
    }
    ctx.done_today(DONE_FOR_TODAY)
}
