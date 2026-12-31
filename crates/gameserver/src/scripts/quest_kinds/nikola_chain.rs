//! What the quests around Nikola's relics share: Relic Exploration (183) and
//! Contract Execution to Vain Conclusion (186 to 191), which pay alike.

use crate::game_loop::quests::QuestCtx;

/// Pays `adena`, and the experience and skill points to a player still below
/// `max_level`, then finishes the quest.
pub(in crate::scripts) fn finish(
    ctx: &mut QuestCtx,
    adena: i64,
    max_level: i32,
    (exp, skill_points): (i64, i64),
) {
    ctx.give_adena(adena, true);
    if ctx.player_level() < max_level {
        ctx.add_exp_and_sp(exp, skill_points);
    }
    ctx.exit_quest(false, true);
}
