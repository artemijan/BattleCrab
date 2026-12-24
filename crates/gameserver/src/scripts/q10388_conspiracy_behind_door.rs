//! Conspiracy Behind Door (10388) — port of
//! `dist/game/data/scripts/quests/Q10388_ConspiracyBehindDoor/`: the whisper
//! passed from Elia to Kargos, Hichen and Razden of the Pagans, once, from 97.
//! F176 on the start button. F237: any of the buttons paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ELIA: i32 = 31329;
const KARGOS: i32 = 33821;
const HICHEN: i32 = 33820;
const RAZDEN: i32 = 33803;
const VISITORS_BADGE: i32 = 8064;
const MIN_LEVEL: i32 = 97;

pub struct Q10388ConspiracyBehindDoor;

impl QuestScript for Q10388ConspiracyBehindDoor {
    fn id(&self) -> i32 {
        10388
    }

    fn name(&self) -> &'static str {
        "Q10388_ConspiracyBehindDoor"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10388_ConspiracyBehindDoor"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIA, KARGOS, HICHEN, RAZDEN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        // `addCondMinLevel(MIN_LEVEL, getNoQuestMsg(null))`: the no-quest page
        // answers first, so the talk's own `nolvl.html` never shows.
        (ctx.player_level() < MIN_LEVEL).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "go.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "toCond2.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "toCond3.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(VISITORS_BADGE, 1);
            }
            "final.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(29_638_350, 2_963_835);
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
            (ELIA, _) if ctx.is_created() => "start.htm",
            (ELIA, 1) if ctx.is_started() => "go.html",
            (KARGOS, 1) if ctx.is_started() => "cond1.html",
            (HICHEN, 2) if ctx.is_started() => "cond2.html",
            (RAZDEN, 3) if ctx.is_started() => "cond3.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
