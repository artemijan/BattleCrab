//! What the Grand Olympiad Manager says and does in his two dailies, Olympiad
//! Starter (551) and Olympiad Undefeated (553): three certificates to win, two
//! of them already worth something, and all three paid as he is spoken to.

use crate::game_loop::quests::{QuestCtx, QuestType};
use data::model::quest::state;

const OLY_CHEST: i32 = 17169;
const MEDAL_OF_GLORY: i32 = 21874;

const MIN_LEVEL: i32 = 75;

/// Level 75 and noble: the manager's entry check.
fn qualifies(ctx: &QuestCtx) -> bool {
    ctx.player_level() >= MIN_LEVEL && ctx.is_noble()
}

fn certificates(ctx: &QuestCtx, items: &[i32]) -> i64 {
    items.iter().map(|&item| ctx.quest_items_count(item)).sum()
}

/// `onAdvEvent`: `early` are the first two certificates, which he also takes
/// without the third.
pub(in crate::scripts) fn press(ctx: &mut QuestCtx, early: &[i32], event: &str) -> Option<String> {
    if !ctx.has_qs() {
        return Some(ctx.no_quest_html());
    }
    match event {
        "31688-03.html" => {
            // Java's `startQuest` does nothing past CREATED and the page
            // still shows; a failed offer is refused (J, fixed: Java starts).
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

/// `onTalk`: `31688-{letter}N.html` with N certificates in hand; three are
/// paid once `done`.
pub(in crate::scripts) fn talk(
    ctx: &mut QuestCtx,
    all: &[i32],
    letter: char,
    done: fn(&QuestCtx) -> bool,
) -> Option<String> {
    ctx.ensure_qs();
    if !qualifies(ctx) {
        return Some("31688-00.htm".to_string());
    }
    if ctx.is_completed() {
        if !ctx.is_now_available() {
            return Some("31688-05.html".to_string());
        }
        ctx.set_state(state::CREATED);
    }
    if ctx.is_created() {
        return Some("31688-01.htm".to_string());
    }
    let count = certificates(ctx, all);
    if count == 3 && done(ctx) {
        ctx.give_items(OLY_CHEST, 4);
        ctx.give_items(MEDAL_OF_GLORY, 5);
        ctx.exit_quest_type(QuestType::Daily, true);
        return Some("31688-04.html".to_string());
    }
    Some(format!("31688-{letter}{count}.html"))
}
