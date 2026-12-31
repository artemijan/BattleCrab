use crate::game_loop::quests::QuestCtx;

pub(in crate::scripts) const RUMIESE: i32 = 33293;
pub(in crate::scripts) const SHILENS_MARK: i32 = 17589;

pub(in crate::scripts) fn talk(ctx: &mut QuestCtx) -> String {
    ctx.ensure_qs();
    let page = match ctx.cond() {
        _ if ctx.is_created() => "33293-01.htm",
        _ if ctx.is_completed() => "Complete.html",
        2 => "33293-06.html",
        _ => "33293-05.html",
    };
    page.to_string()
}

pub(in crate::scripts) fn on_kill(ctx: &mut QuestCtx) {
    let range = ctx.world.cfg.character.alt_party_range;
    for member in ctx.players_for_each(true, true) {
        ctx.retarget(member);
        if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
            ctx.give_items(SHILENS_MARK, 1);
            ctx.set_cond(2, true);
        }
    }
}
