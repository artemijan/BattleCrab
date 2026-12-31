use crate::game_loop::quests::QuestCtx;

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

/// `None` once the quest is started.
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
