//! Lionel's Exalted quests: four certificates from four masters, and a level,
//! before Lionel grants the next Exalted step.

use crate::game_loop::quests::QuestCtx;
use crate::network::server_packets::quest_sounds;

/// Every test is passed (all four certificates held), and the level is
/// there.
///
/// Callers: Exalted, One Who Overcomes the Limit (10817), Exalted, Reaching
/// Another Level (10873), Exalted, Guide to Power (10879).
pub(in crate::scripts) fn passed(
    ctx: &QuestCtx,
    min_complete_level: i32,
    certificates: &[i32],
) -> bool {
    ctx.player_level() >= min_complete_level
        && certificates
            .iter()
            .all(|&item| ctx.quest_items_count(item) > 0)
}

/// Lionel's `onTalk`: the offer, then `33907-08.html` once `passed`, else
/// `33907-06.html` while the tests go on.
///
/// Callers: Exalted, One Who Overcomes the Limit (10817), Exalted, One Who
/// Shatters the Limit (10823).
pub(in crate::scripts) fn talk(
    ctx: &mut QuestCtx,
    passed: fn(&QuestCtx) -> bool,
) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_completed() {
        return Some(ctx.already_completed_html());
    }
    let page = if ctx.is_created() {
        "33907-01.htm"
    } else if ctx.is_started() && passed(ctx) {
        "33907-08.html"
    } else if ctx.is_started() {
        "33907-06.html"
    } else {
        return Some(ctx.no_quest_html());
    };
    Some(page.to_string())
}

/// The Olympiad proof that For Glory (10813) and For Honor (10819), the
/// Olympiad errands of the Exalted quests, count.
pub(in crate::scripts) const PROOF_OF_BATTLE: i32 = 45872;

/// `onOlympiadMatchResult` of For Glory (10813) and For Honor (10819): a
/// proof per match won or lost, and the step once `needed` are in hand.
pub(in crate::scripts) fn olympiad_proof(ctx: &mut QuestCtx, won: Option<bool>, needed: i64) {
    // A tie earns no proof (`rewardQuests`).
    if won.is_none() || !ctx.has_qs() || !ctx.is_cond(1) {
        return;
    }
    ctx.give_items(PROOF_OF_BATTLE, 1);
    // Java plays the item sound for every one, and the step's on top
    // at the last.
    ctx.play_sound(quest_sounds::ITEMGET);
    if ctx.quest_items_count(PROOF_OF_BATTLE) >= needed {
        ctx.set_cond(2, true);
    }
}
