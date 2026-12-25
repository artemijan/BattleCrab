//! Superion Appears (10856) — port of
//! `dist/game/data/scripts/quests/Q10856_SuperionAppears/`: Kekropus' alarm
//! about the Superion, carried to Meldina and back, then to Histy on board,
//! once, from 102. F176 on the start button. F237: a finished quest was wiped
//! at the next visit, and with it the way to 10857, 10858 and 10859; one link
//! misspells its page; the steps were passed by their links alone.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEKROPUS: i32 = 34222;
const MELDINA: i32 = 32214;
const HISTY: i32 = 34243;
const MIN_LEVEL: i32 = 102;

pub struct Q10856SuperionAppears;

impl QuestScript for Q10856SuperionAppears {
    fn id(&self) -> i32 {
        10856
    }

    fn name(&self) -> &'static str {
        "Q10856_SuperionAppears"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10856_SuperionAppears"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS, MELDINA, HISTY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "level_check.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34222-02.htm" | "34222-05.htm" | "34222-06.htm" | "34214-02.htm" => {}
            "34222-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34222_06.htm" => {
                return Some("34222-06.htm".to_string());
            }
            "34214-03.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34222-04.htm" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            "teleport" if ctx.is_cond(3) => {
                ctx.teleport_to(79827, 152588, 2309);
                return None;
            }
            "finish" if ctx.is_cond(3) => {
                ctx.give_adena(164_122, true);
                ctx.add_exp_and_sp(592_571_412, 1_422_162);
                ctx.exit_quest(false, true);
                return Some("34243-02.htm".to_string());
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
            (KEKROPUS, _) if ctx.is_created() => "34222-01.htm",
            (KEKROPUS, 1) if ctx.is_started() => "34222-09.htm",
            (KEKROPUS, 2) if ctx.is_started() => "34222-07.htm",
            (KEKROPUS, 3) if ctx.is_started() => "34222-08.htm",
            (MELDINA, 1) if ctx.is_started() => "34214-01.htm",
            (MELDINA, 2) if ctx.is_started() => "34214-04.htm",
            (HISTY, 3) if ctx.is_started() => "34243-01.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
