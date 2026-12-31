use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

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

pub(in crate::scripts) fn talk(ctx: &mut QuestCtx, passed: fn(&QuestCtx) -> bool) -> String {
    ctx.ensure_qs();
    if ctx.is_completed() {
        return ctx.already_completed_html();
    }
    let page = if ctx.is_created() {
        "33907-01.htm"
    } else if ctx.is_started() && passed(ctx) {
        "33907-08.html"
    } else if ctx.is_started() {
        "33907-06.html"
    } else {
        return ctx.no_quest_html();
    };
    page.to_string()
}

pub(in crate::scripts) const PROOF_OF_BATTLE: i32 = 45872;

pub(in crate::scripts) fn olympiad_proof(ctx: &mut QuestCtx, won: Option<bool>, needed: i64) {
    // A tie earns no proof.
    if won.is_none() || !ctx.has_qs() || !ctx.is_cond(1) {
        return;
    }
    ctx.give_items(PROOF_OF_BATTLE, 1);
    ctx.play_sound(quest_sounds::ITEMGET);
    if ctx.quest_items_count(PROOF_OF_BATTLE) >= needed {
        ctx.set_cond(2, true);
    }
}
