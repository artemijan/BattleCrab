//! Stig Mach's two Balthus Knight awakenings, Forgotten Power Start Of Fate
//! (10556) and New Power Winds Of Fate (10557): each quest's pages carry a
//! letter for the player's place or class, from the quest's own `page`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `onEvent`: `quest_accept` starts the quest (refused by
/// `start_condition_html`) and shows the quest's page `04`.
pub(in crate::scripts) fn on_event<Q: QuestScript + ?Sized>(
    quest: &Q,
    ctx: &mut QuestCtx,
    event: &str,
    page: fn(&QuestCtx, &str) -> Option<String>,
) -> Option<String> {
    if !ctx.has_qs() {
        return None;
    }
    match event {
        "quest_accept" => {
            if ctx.is_created() {
                if quest.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            page(ctx, "04")
        }
        _ => None,
    }
}
