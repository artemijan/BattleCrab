//! Thwarting Mimir's Plan (10540) — port of
//! `dist/game/data/scripts/quests/Q10540_ThwartingMimirsPlan/`: Mimir's death
//! for Krenaht, for every one of the party near it, once, from 100. F176 on
//! the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KRENAHT: i32 = 34237;
const MIMIR: i32 = 26137;
const MIN_LEVEL: i32 = 100;
const GIANTS_SCROLL_R_GRADE_WEAPON: i32 = 36386;

pub struct Q10540ThwartingMimirsPlan;

impl QuestScript for Q10540ThwartingMimirsPlan {
    fn id(&self) -> i32 {
        10540
    }

    fn name(&self) -> &'static str {
        "Q10540_ThwartingMimirsPlan"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10540_ThwartingMimirsPlan"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[MIMIR]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34237-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34237-02.htm" | "34237-03.htm" => {}
            "34237-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34237-06.html" if ctx.is_cond(2) => {
                ctx.give_items(GIANTS_SCROLL_R_GRADE_WEAPON, 1);
                ctx.add_exp_and_sp(3_954_960_000, 9_491_880);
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
            (_, _) if ctx.is_created() => "34237-01.htm",
            (_, 1) if ctx.is_started() => "34237-04.htm",
            (_, _) if ctx.is_started() => "34237-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
