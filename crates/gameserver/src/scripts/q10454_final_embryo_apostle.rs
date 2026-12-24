//! Final Embryo Apostle (10454) — port of
//! `dist/game/data/scripts/quests/Q10454_FinalEmbryoApostle/`: Camille's death
//! for Erda, for the whole party, once, from 102. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ERDA: i32 = 34319;
const CAMILLE: i32 = 26236;
const SCROLL_ENCHANT_R_GRADE_WEAPON: i32 = 19447;
const SCROLL_ENCHANT_R_GRADE_ARMOR: i32 = 19448;
const MIN_LEVEL: i32 = 102;

pub struct Q10454FinalEmbryoApostle;

impl QuestScript for Q10454FinalEmbryoApostle {
    fn id(&self) -> i32 {
        10454
    }

    fn name(&self) -> &'static str {
        "Q10454_FinalEmbryoApostle"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10454_FinalEmbryoApostle"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[CAMILLE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34319-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34319-02.htm" | "34319-03.htm" | "34319-07.html" => {}
            "34319-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34319-08.html" if ctx.is_cond(2) => {
                ctx.give_items(SCROLL_ENCHANT_R_GRADE_WEAPON, 1);
                ctx.give_items(SCROLL_ENCHANT_R_GRADE_ARMOR, 1);
                ctx.add_exp_and_sp(36_255_499_714, 87_013_199);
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
            (_, _) if ctx.is_created() => "34319-01.htm",
            (_, 1) if ctx.is_started() => "34319-05.html",
            (_, _) if ctx.is_started() => "34319-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
