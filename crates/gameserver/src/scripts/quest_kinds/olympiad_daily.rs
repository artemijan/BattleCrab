use crate::game_loop::quests::{QuestCtx, QuestType};

const OLY_CHEST: i32 = 17169;
const MEDAL_OF_GLORY: i32 = 21874;

const MIN_LEVEL: i32 = 75;

fn qualifies(ctx: &QuestCtx) -> bool {
    ctx.player_level() >= MIN_LEVEL && ctx.is_noble()
}

fn certificates(ctx: &QuestCtx, items: &[i32]) -> i64 {
    items.iter().map(|&item| ctx.quest_items_count(item)).sum()
}

/// `early` are the first two certificates, which he also takes without the
/// third.
pub(in crate::scripts) fn press(ctx: &mut QuestCtx, early: &[i32], event: &str) -> Option<String> {
    if !ctx.has_qs() {
        return Some(ctx.no_quest_html());
    }
    match event {
        "31688-03.html" => {
            if ctx.is_created() {
                if !qualifies(ctx) {
                    return None;
                }
                ctx.start_quest();
            }
        }
        "31688-04.html" => {
            let count = certificates(ctx, early);
            if count == 0 {
                return Some(ctx.no_quest_html());
            }
            ctx.give_items(OLY_CHEST, count);
            if count == 2 {
                ctx.give_items(MEDAL_OF_GLORY, 3);
            }
            ctx.exit_quest_type(QuestType::Daily, true);
        }
        _ => {}
    }
    Some(event.to_string())
}

pub(in crate::scripts) fn talk(
    ctx: &mut QuestCtx,
    all: &[i32],
    letter: char,
    done: fn(&QuestCtx) -> bool,
) -> String {
    ctx.ensure_qs();
    if !qualifies(ctx) {
        return "31688-00.htm".to_string();
    }
    if ctx.waits_for_reset() {
        return "31688-05.html".to_string();
    }
    if ctx.is_created() {
        return "31688-01.htm".to_string();
    }
    let count = certificates(ctx, all);
    if count == 3 && done(ctx) {
        ctx.give_items(OLY_CHEST, 4);
        ctx.give_items(MEDAL_OF_GLORY, 5);
        ctx.exit_quest_type(QuestType::Daily, true);
        return "31688-04.html".to_string();
    }
    format!("31688-{letter}{count}.html")
}
