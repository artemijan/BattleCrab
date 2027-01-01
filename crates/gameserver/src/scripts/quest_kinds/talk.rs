use crate::game_loop::quests::QuestCtx;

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

pub(in crate::scripts) fn offer_or_completed(ctx: &mut QuestCtx, offer: &str) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_completed() {
        return Some(ctx.already_completed_html());
    }
    ctx.is_created().then(|| offer.to_string())
}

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

pub(in crate::scripts) fn offer_from(
    ctx: &QuestCtx,
    min_level: i32,
    offer: &str,
    too_low: &str,
) -> String {
    let old_enough = ctx.player_level() >= min_level;
    if old_enough { offer } else { too_low }.to_string()
}

/// `None` once the quest is under way.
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

/// The stone named after `prefix`. Only the six offered attribute stones are
/// accepted: the client names the item in the event.
pub(in crate::scripts) fn chosen_stone(event: &str, prefix: &str) -> Option<i32> {
    let stone = event.strip_prefix(prefix)?.parse().ok()?;
    (9546..=9551).contains(&stone).then_some(stone)
}
