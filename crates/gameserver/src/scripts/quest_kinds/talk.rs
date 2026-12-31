//! The three-page `onTalk` many one-npc quests share: an offer page, a page
//! while the hunt runs (cond 1) and a page once it is done (any later cond).
//! Each quest passes its own pages (they resolve in its own `html_dir`).

use crate::game_loop::quests::QuestCtx;

/// CREATED → `first`; STARTED at cond 1 → `ongoing`, at a later cond →
/// `ready`; any other state → "already completed".
///
/// Callers: A Mercenary Helper (10790), Embryo in the Swamp of Screams
/// (10410), Embryo in the Forest of the Dead (10413), Before Darkness Bears
/// Fruit (10406), Kartia's Seed (10405), Traces of an Ambush (10783), The
/// Broken Device (10784), Quieting the Storm (10757), An Interdimensional
/// Draft (10756), and the Embryo supporter and commander assassination
/// quests.
#[expect(
    clippy::unnecessary_wraps,
    reason = "it is the whole `on_talk` of its callers"
)]
pub(in crate::scripts) fn by_cond(
    ctx: &mut QuestCtx,
    first: &str,
    ongoing: &str,
    ready: &str,
) -> Option<String> {
    ctx.ensure_qs();
    Some(if ctx.is_created() {
        first.to_string()
    } else if ctx.is_started() {
        if ctx.is_cond(1) { ongoing } else { ready }.to_string()
    } else {
        ctx.already_completed_html()
    })
}

/// COMPLETED → "already completed"; CREATED → `first`; STARTED at cond 1 →
/// `ongoing`, at a later cond → `ready`; any other state → the no-quest
/// page.
///
/// Callers: Unbelievable Sight (10831), Energy of Sadness and Anger (10832),
/// To Revive the Fishing Guild (937), The Fisherman's Other Hobby (938),
/// Final Embryo Apostle (10454), Embryo Stronghold Raid (10423).
#[expect(
    clippy::unnecessary_wraps,
    reason = "it is the whole `on_talk` of its callers"
)]
pub(in crate::scripts) fn by_cond_else_no_quest(
    ctx: &mut QuestCtx,
    first: &str,
    ongoing: &str,
    ready: &str,
) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_completed() {
        return Some(ctx.already_completed_html());
    }
    let page = match ctx.cond() {
        _ if ctx.is_created() => first,
        1 if ctx.is_started() => ongoing,
        _ if ctx.is_started() => ready,
        _ => return Some(ctx.no_quest_html()),
    };
    Some(page.to_string())
}

/// The page of a one-time quest that is not under way: `offer` before it,
/// "already completed" after it.
///
/// Callers: Best Choice (10566), Facing Sadness (10812).
pub(in crate::scripts) fn offer_or_completed(ctx: &mut QuestCtx, offer: &str) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_completed() {
        return Some(ctx.already_completed_html());
    }
    ctx.is_created().then(|| offer.to_string())
}

/// [`offer_or_completed`] of a quest with several npcs: only `giver` offers it,
/// the others answer the no-quest page.
///
/// Callers: the Hierarch's altar rounds, Seven Signs 194 to 197.
pub(in crate::scripts) fn givers_offer_or_completed(
    ctx: &mut QuestCtx,
    giver: i32,
    offer: &str,
) -> Option<String> {
    let answer = offer_or_completed(ctx, offer)?;
    if ctx.is_created() && ctx.npc_id != giver {
        return Some(ctx.no_quest_html());
    }
    Some(answer)
}

/// The offer, for a player of `min_level`, else the page that tells them to
/// grow.
///
/// Callers: Grave Robber Rescue (450), How Lavasauruses Are Made (901).
pub(in crate::scripts) fn offer_from(
    ctx: &QuestCtx,
    min_level: i32,
    offer: &str,
    too_low: &str,
) -> String {
    let old_enough = ctx.player_level() >= min_level;
    if old_enough { offer } else { too_low }.to_string()
}

/// The giver of a daily quest: `done` until the reset, and then the
/// [`offer_from`]. `None` once the quest is under way.
///
/// Callers: Lucien's Altar (451), Reclaim Our Era (902).
pub(in crate::scripts) fn daily_offer_from(
    ctx: &mut QuestCtx,
    min_level: i32,
    [done, offer, too_low]: [&str; 3],
) -> Option<String> {
    if ctx.waits_for_reset() {
        return Some(done.to_string());
    }
    let anew = ctx.is_created();
    anew.then(|| offer_from(ctx, min_level, offer, too_low))
}

/// `onTalk` of a daily quest with one npc: `done` until the reset (see
/// [`QuestCtx::done_today`]); CREATED → `first`; cond 1 → `ongoing`, cond 2 →
/// `ready`; anything else → the no-quest page.
///
/// Callers: Intended Tactic (483) and the Weakening the Forces quests.
pub(in crate::scripts) fn daily_by_cond(
    ctx: &mut QuestCtx,
    done: &str,
    [first, ongoing, ready]: [&str; 3],
) -> String {
    ctx.ensure_qs();
    if let Some(answer) = ctx.done_today(done) {
        return answer;
    }
    let page = match ctx.cond() {
        _ if ctx.is_created() => first,
        1 => ongoing,
        2 => ready,
        _ => return ctx.no_quest_html(),
    };
    page.to_string()
}

/// The giver of a quest that goes on elsewhere: `offer`, then `ongoing` while
/// the quest stands at cond 1 and the no-quest page after it; "already
/// completed" at the end.
///
/// Callers: An Obvious Lie (32), Make Formal Wear (37), In Search of an Ancient
/// Giant (10775), A Weakened Barrier (10780).
pub(in crate::scripts) fn giver(ctx: &QuestCtx, offer: &str, ongoing: &str) -> String {
    if ctx.is_created() {
        offer.to_string()
    } else if ctx.is_completed() {
        ctx.already_completed_html()
    } else if ctx.is_cond(1) {
        ongoing.to_string()
    } else {
        ctx.no_quest_html()
    }
}

/// `onAdvEvent` of a quest whose npc's pages are `{npc}-NN`: two pages of the
/// story, `04.htm` to accept it, and `07.html`, which pays a story reward and
/// `exp` and sp where there are any.
///
/// Callers: the suspicious vagabond and the Embryo supporter quests.
pub(in crate::scripts) fn press_story(
    ctx: &mut QuestCtx,
    npc: i32,
    event: &str,
    exp: Option<(i64, i64)>,
) -> Option<String> {
    if !ctx.has_qs() {
        return None;
    }
    match event.strip_prefix(&format!("{npc}-"))? {
        "02.htm" | "03.htm" => {}
        "04.htm" => {
            ctx.accept_quest()?;
        }
        "07.html" if ctx.is_started() && ctx.is_cond(2) => {
            ctx.exit_quest(false, true);
            ctx.give_story_quest_reward();
            if let Some((exp, sp)) = exp {
                ctx.add_exp_and_sp(exp, sp);
            }
        }
        _ => return None,
    }
    Some(event.to_string())
}
