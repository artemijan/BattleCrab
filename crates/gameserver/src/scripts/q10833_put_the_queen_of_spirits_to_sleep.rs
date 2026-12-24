//! Put The Queen Of Spirits To Sleep (10833) — port of
//! `dist/game/data/scripts/quests/Q10833_PutTheQueenOfSpiritsToSleep/`:
//! Isabella, the queen of the spirits, put to sleep for Ferin, once, from 102
//! after "Energy of Sadness and Anger", for those the Unworldly Visitors
//! trust. F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const FERIN: i32 = 34054;
const ISABELLA: i32 = 26131;
const ISABELLAS_EVIL_THOUGHTS: i32 = 45839;
const SOE: i32 = 46158;
const ELCYUM_CRYSTAL: i32 = 36514;
const GIANTS_CODEX: i32 = 46152;
const MIN_LEVEL: i32 = 102;

pub struct Q10833PutTheQueenOfSpiritsToSleep;

impl QuestScript for Q10833PutTheQueenOfSpiritsToSleep {
    fn id(&self) -> i32 {
        10833
    }

    fn name(&self) -> &'static str {
        "Q10833_PutTheQueenOfSpiritsToSleep"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10833_PutTheQueenOfSpiritsToSleep"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FERIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ISABELLA]
    }

    fn quest_items(&self) -> &[i32] {
        &[ISABELLAS_EVIL_THOUGHTS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10832_EnergyOfSadnessAndAnger")
            || ctx.faction_level(Faction::UnworldlyVisitors) < 6)
            .then(|| "34054-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34054-02.htm" | "34054-03.htm" => {}
            "34054-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34054-07.html" if ctx.is_cond(2) => {
                ctx.give_items(GIANTS_CODEX, 1);
                ctx.give_items(ELCYUM_CRYSTAL, 1);
                ctx.give_items(SOE, 1);
                ctx.add_exp_and_sp(22_221_427_950, 22_221_360);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34054-01.htm",
            (_, 1) if ctx.is_started() => "34054-05.html",
            (_, 2) if ctx.is_started() => "34054-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) {
            ctx.give_items(ISABELLAS_EVIL_THOUGHTS, 1);
            ctx.set_cond(2, true);
        }
    }
}
