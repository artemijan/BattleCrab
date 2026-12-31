use crate::game_loop::quests::{QuestCtx, QuestScript};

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
