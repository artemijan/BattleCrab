//! How the two parts of The Name of Evil (125 and 126) begin: from a level on,
//! once the quest before is done.

use crate::game_loop::quests::QuestCtx;

/// The accept button: starts a quest not yet taken, for a player of
/// `min_level` who has finished `before`; `None` for anyone else.
pub(in crate::scripts) fn start_after(
    ctx: &mut QuestCtx,
    min_level: i32,
    before: &str,
) -> Option<()> {
    if !ctx.is_created() || ctx.player_level() < min_level || !ctx.other_quest_completed(before) {
        return None;
    }
    ctx.start_quest();
    Some(())
}

/// What the giver says while the quest is not under way: the page for a player
/// below `min_level`, the offer, and the page for one who has not finished
/// `before`; or that it is already completed. `None` once it is started.
pub(in crate::scripts) fn offer_after(
    ctx: &QuestCtx,
    min_level: i32,
    before: &str,
    [too_low, offer, not_yet]: [&str; 3],
) -> Option<String> {
    if ctx.is_completed() {
        return Some(ctx.already_completed_html());
    }
    if !ctx.is_created() {
        return None;
    }
    let page = if ctx.player_level() < min_level {
        too_low
    } else if ctx.other_quest_completed(before) {
        offer
    } else {
        not_yet
    };
    Some(page.to_string())
}
