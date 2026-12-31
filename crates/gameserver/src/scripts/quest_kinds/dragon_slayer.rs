//! The death of a dragon, remembered by a necklace: Land Dragon Conqueror
//! (10290) and Fire Dragon Destroyer (10291).

use crate::game_loop::quests::QuestCtx;

/// `onKill`: everyone of the party or command channel at the kill has their
/// `plain` necklace turned into the one that `remembers`. A lone player gets
/// nothing.
pub(in crate::scripts) fn prove(ctx: &mut QuestCtx, plain: i32, remembers: i32) {
    for player in ctx.players_for_each(true, true) {
        ctx.retarget(player);
        if ctx.players_for_each(true, true).len() < 2
            || !ctx.is_cond(1)
            || ctx.quest_items_count(plain) == 0
            || !ctx.check_if_in_range(player, 8000, false)
        {
            continue;
        }
        ctx.take_items(plain, -1);
        ctx.give_items(remembers, 1);
        ctx.set_cond(2, true);
    }
}
