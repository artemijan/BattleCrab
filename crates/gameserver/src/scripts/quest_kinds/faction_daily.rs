//! The faction dailies with three mission sizes: the npc offers a small,
//! medium or large hunt (the larger ones for those its faction trusts more),
//! and pays out a supply box, exp and faction points once it is done.
//!
//! Callers: Shinedust Extraction (923) and Giant Of The Restoration Room
//! (924), both for Shumadriba; A Sword Hidden In A Smile (737) and The
//! Superion Giants (792), both for Histy; Changes In The Shadow Of The Mother
//! Tree (674) and What The Thread Of The Past Shows (675), both for Ceriel
//! and Nerupa.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

/// `onTalk` of a one-npc daily: `{npc}-01.htm` to offer it, the mission list
/// while none is picked, `{npc}-08[a|b].html` while the small, medium or
/// large hunt runs, `{npc}-09.html` once it is done. A finished daily offers
/// itself again once it is available (after `start_condition_html`).
pub(in crate::scripts) fn talk<Q: QuestScript + ?Sized>(
    quest: &Q,
    ctx: &mut QuestCtx,
    npc: i32,
    missions: fn(&QuestCtx) -> &'static str,
) -> Option<String> {
    if let Some(page) = reopen_if_available(quest, ctx) {
        return Some(page);
    }
    let page = match ctx.cond() {
        _ if ctx.is_created() => format!("{npc}-01.htm"),
        1 if ctx.is_started() => missions(ctx).to_string(),
        2 if ctx.is_started() => format!("{npc}-08.html"),
        3 if ctx.is_started() => format!("{npc}-08a.html"),
        4 if ctx.is_started() => format!("{npc}-08b.html"),
        _ if ctx.is_started() => format!("{npc}-09.html"),
        _ => return Some(ctx.no_quest_html()),
    };
    Some(page)
}

/// Ceriel, who hands out the Mother Tree dailies (674, 675).
pub(in crate::scripts) const CERIEL: i32 = 34415;
/// Nerupa, who pays for them.
pub(in crate::scripts) const NERUPA: i32 = 34412;

/// `onTalk` of Ceriel's dailies: Ceriel offers and runs the hunt, Nerupa
/// takes it in.
pub(in crate::scripts) fn mother_tree_talk<Q: QuestScript + ?Sized>(
    quest: &Q,
    ctx: &mut QuestCtx,
    missions: fn(&QuestCtx) -> &'static str,
) -> Option<String> {
    if let Some(page) = reopen_if_available(quest, ctx) {
        return Some(page);
    }
    let page = match (ctx.npc_id, ctx.cond()) {
        (CERIEL, _) if ctx.is_created() => "34415-01.htm",
        (CERIEL, 1) if ctx.is_started() => missions(ctx),
        (CERIEL, 2) if ctx.is_started() => "34415-08.html",
        (CERIEL, 3) if ctx.is_started() => "34415-08a.html",
        (CERIEL, 4) if ctx.is_started() => "34415-08b.html",
        (NERUPA, 5) if ctx.is_started() => "34412-09.html",
        (NERUPA, 6) if ctx.is_started() => "34412-09.html",
        (NERUPA, 7) if ctx.is_started() => "34412-09.html",
        _ => return Some(ctx.no_quest_html()),
    };
    Some(page.to_string())
}

/// The head of both talks: a finished daily answers "done for today" until
/// it is available again, then goes back to CREATED and is offered anew
/// (or refused by `start_condition_html`).
fn reopen_if_available<Q: QuestScript + ?Sized>(quest: &Q, ctx: &mut QuestCtx) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_completed() {
        if !ctx.is_now_available() {
            return Some(ctx.already_completed_daily_html());
        }
        ctx.set_state(state::CREATED);
        if let Some(refusal) = quest.start_condition_html(ctx) {
            return Some(refusal);
        }
    }
    None
}

/// Shumadriba (923, 924).
pub(in crate::scripts) const SHUMADRIBA: i32 = 34217;
const SHUMADRIBA_MIN_LEVEL: i32 = 100;

/// Shumadriba's two dailies, which differ only in their monsters, what they
/// count and the three supply boxes they pay from.
pub(in crate::scripts) struct ShumadribaDaily {
    pub basic_box: i32,
    pub intermediate_box: i32,
    pub advanced_box: i32,
}

impl ShumadribaDaily {
    fn trust(ctx: &QuestCtx) -> i32 {
        ctx.faction_level(Faction::GiantTrackers)
    }

    fn missions(ctx: &QuestCtx) -> &'static str {
        match Self::trust(ctx) {
            ..1 => "34217-04.htm",
            1..3 => "34217-04a.htm",
            _ => "34217-04b.htm",
        }
    }

    pub(in crate::scripts) fn start_condition_html(&self, ctx: &QuestCtx) -> Option<String> {
        (ctx.player_level() < SHUMADRIBA_MIN_LEVEL).then(|| "34217-00.htm".to_string())
    }

    pub(in crate::scripts) fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34217-02.htm" | "34217-03.htm" | "34217-04.htm" | "34217-04a.htm"
            | "34217-04b.htm" | "34217-06.html" | "34217-06a.html" | "34217-06b.html" => {}
            "select_mission" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(Self::missions(ctx).to_string());
            }
            "return" => {
                return Some(Self::missions(ctx).to_string());
            }
            "34217-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34217-07a.html" if ctx.is_cond(1) && Self::trust(ctx) >= 1 => {
                ctx.set_cond(3, true);
            }
            "34217-07b.html" if ctx.is_cond(1) && Self::trust(ctx) >= 3 => {
                ctx.set_cond(4, true);
            }
            "34217-10.html" if ctx.cond() > 4 => {
                if ctx.player_level() < SHUMADRIBA_MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 4;
                let (rare, some, most) = match size {
                    1 => (self.advanced_box, self.intermediate_box, self.basic_box),
                    2 => (self.advanced_box, self.basic_box, self.intermediate_box),
                    _ => (self.basic_box, self.intermediate_box, self.advanced_box),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    14_831_100_000 * i64::from(size),
                    14_831_100 * i64::from(size),
                );
                ctx.add_faction_points(Faction::GiantTrackers, 100 * size);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    pub(in crate::scripts) fn on_talk<Q: QuestScript + ?Sized>(
        &self,
        quest: &Q,
        ctx: &mut QuestCtx,
    ) -> Option<String> {
        talk(quest, ctx, SHUMADRIBA, Self::missions)
    }
}
