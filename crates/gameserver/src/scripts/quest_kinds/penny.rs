use crate::game_loop::quests::QuestCtx;
use crate::game_loop::quests::tables::DONE_FOR_TODAY;

pub(in crate::scripts) const PENNY: i32 = 34413;

/// `None` from any other npc, and once the mission can be taken again.
pub(in crate::scripts) fn done_today(ctx: &mut QuestCtx) -> Option<String> {
    if ctx.npc_id != PENNY {
        return None;
    }
    ctx.done_today(DONE_FOR_TODAY)
}
