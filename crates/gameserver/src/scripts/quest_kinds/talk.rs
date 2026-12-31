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
