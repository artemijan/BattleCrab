//! Rumiese's two Istina quests, Primal Mother Istina (149) and Extreme
//! Challenge: Primal Mother Resurrected (150): kill Istina (the normal or the
//! extreme one) for Shilen's mark, and trade it in with Rumiese.

use crate::game_loop::quests::QuestCtx;

pub(in crate::scripts) const RUMIESE: i32 = 33293;
pub(in crate::scripts) const SHILENS_MARK: i32 = 17589;

/// Rumiese's pages: the offer, the hunt (cond 1), the mark in hand (cond 2),
/// and the shared "complete" page.
pub(in crate::scripts) fn talk(ctx: &mut QuestCtx) -> Option<String> {
    ctx.ensure_qs();
    let page = match ctx.cond() {
        _ if ctx.is_created() => "33293-01.htm",
        _ if ctx.is_completed() => "Complete.html",
        2 => "33293-06.html",
        _ => "33293-05.html",
    };
    Some(page.to_string())
}

/// Istina down: every member of the killer's party (F229: and command
/// channel) on the hunt and within `AltPartyRange` gets the mark.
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
