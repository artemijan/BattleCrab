//! Fire Dragon Destroyer (10291) — port of
//! `dist/game/data/scripts/quests/Q10291_FireDragonDestroyer/`: Valakas' death
//! for Klein, whose poor necklace remembers it, for the party or the command
//! channel at the kill, once, from 85 with a floating stone. F176 on the start
//! button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KLEIN: i32 = 31540;
const VALAKAS: i32 = 29028;
const FLOATING_STONE: i32 = 7267;
const POOR_NECKLACE: i32 = 15524;
const VALOR_NECKLACE: i32 = 15525;
const VALAKAS_SLAYER_CIRCLET: i32 = 8567;

pub struct Q10291FireDragonDestroyer;

impl QuestScript for Q10291FireDragonDestroyer {
    fn id(&self) -> i32 {
        10291
    }

    fn name(&self) -> &'static str {
        "Q10291_FireDragonDestroyer"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10291_FireDragonDestroyer"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[VALAKAS]
    }

    fn quest_items(&self) -> &[i32] {
        &[POOR_NECKLACE, VALOR_NECKLACE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < 85 {
            Some("31540-00.htm".to_string())
        } else if !(ctx.quest_items_count(FLOATING_STONE) > 0) {
            Some("31540-01.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31540-03.html" | "31540-04.htm" => {}
            "31540-05.htm" => {
                // J, fixed: Java's re-press gives another necklace.
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(POOR_NECKLACE, 1);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("31540-09.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "31540-02.htm",
            (_, 1) if ctx.is_started() => {
                if ctx.quest_items_count(POOR_NECKLACE) > 0 {
                    "31540-06.html"
                } else {
                    ctx.give_items(POOR_NECKLACE, 1);
                    "31540-07.html"
                }
            }
            (_, 2) if ctx.is_started() && (ctx.quest_items_count(VALOR_NECKLACE) > 0) => {
                ctx.give_adena(126_549, true);
                ctx.add_exp_and_sp(717_291, 172);
                ctx.give_items(VALAKAS_SLAYER_CIRCLET, 1);
                ctx.exit_quest(false, true);
                "31540-08.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, true) {
            ctx.retarget(player);
            if ctx.players_for_each(true, true).len() < 2
                || !ctx.is_cond(1)
                || !(ctx.quest_items_count(POOR_NECKLACE) > 0)
                || !ctx.check_if_in_range(player, 8000, false)
            {
                continue;
            }
            ctx.take_items(POOR_NECKLACE, -1);
            ctx.give_items(VALOR_NECKLACE, 1);
            ctx.set_cond(2, true);
        }
    }
}
