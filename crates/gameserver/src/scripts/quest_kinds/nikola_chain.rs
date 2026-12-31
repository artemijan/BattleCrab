use crate::game_loop::quests::QuestCtx;

/// The experience and SP go only to a player still below `max_level`.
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
