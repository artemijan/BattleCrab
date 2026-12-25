//! A Special Order (40) — port of
//! `dist/game/data/scripts/quests/Q00040_ASpecialOrder/`: Helvetia's order:
//! O'Fulle's fish chest and Gesto's seed jar, then an Elcyum Crystal for a
//! Wondrous Cubic, from 85. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const HELVETIA: i32 = 30081;
const O_FULLE: i32 = 31572;
const GESTO: i32 = 30511;
const FISH_CHEST: i32 = 12764;
const SEED_JAR: i32 = 12765;
const ELCYUM_CRYSTAL: i32 = 36514;
const WONDEROUS_CUBIC: i32 = 10632;
const MIN_LEVEL: i32 = 85;

pub struct Q00040ASpecialOrder;

impl QuestScript for Q00040ASpecialOrder {
    fn id(&self) -> i32 {
        40
    }

    fn name(&self) -> &'static str {
        "Q00040_ASpecialOrder"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00040_ASpecialOrder"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HELVETIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HELVETIA, O_FULLE, GESTO]
    }

    fn quest_items(&self) -> &[i32] {
        &[FISH_CHEST, SEED_JAR]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30081-10.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30081-05.html" => {}
            "30081-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31572-02.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(FISH_CHEST, 1);
            }
            "30511-02.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SEED_JAR, 1);
            }
            "30081-06.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
                ctx.take_items(FISH_CHEST, -1);
                ctx.take_items(SEED_JAR, -1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == HELVETIA {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (HELVETIA, _) if ctx.is_created() => "30081-01.htm",
            (HELVETIA, 1) if ctx.is_started() => "30081-03.html",
            (O_FULLE, 1) if ctx.is_started() => "31572-01.html",
            (HELVETIA, 2) if ctx.is_started() => "30081-03.html",
            (O_FULLE, 2) if ctx.is_started() => "31572-03.html",
            (GESTO, 2) if ctx.is_started() => "30511-01.html",
            (HELVETIA, 3) if ctx.is_started() => "30081-04.html",
            (GESTO, 3) if ctx.is_started() => "30511-03.html",
            (HELVETIA, 4) if ctx.is_started() && (ctx.quest_items_count(ELCYUM_CRYSTAL) > 0) => {
                ctx.take_items(ELCYUM_CRYSTAL, 1);
                ctx.give_items(WONDEROUS_CUBIC, 1);
                ctx.exit_quest(false, true);
                "30081-08.html"
            }
            (HELVETIA, 4) if ctx.is_started() => "30081-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
