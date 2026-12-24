//! Land Dragon Conqueror (10290) — port of
//! `dist/game/data/scripts/quests/Q10290_LandDragonConqueror/`: Antharas'
//! death for Theodric, whose shabby necklace remembers it, for the party or
//! the command channel at the kill, once, from 85 with a portal stone. F176 on
//! the start button. F237: only the necklace of the one who struck last was
//! looked at and changed, as often as the party had members.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const THEODRIC: i32 = 30755;
const ANTHARAS: i32 = 29068;
const PORTAL_STONE: i32 = 3865;
const SHABBY_NECKLACE: i32 = 15522;
const MIRACLE_NECKLACE: i32 = 15523;
const ANTHARAS_SLAYER_CIRCLET: i32 = 8568;
const MIN_LEVEL: i32 = 85;

pub struct Q10290LandDragonConqueror;

impl QuestScript for Q10290LandDragonConqueror {
    fn id(&self) -> i32 {
        10290
    }

    fn name(&self) -> &'static str {
        "Q10290_LandDragonConqueror"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10290_LandDragonConqueror"
    }

    fn start_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ANTHARAS]
    }

    fn quest_items(&self) -> &[i32] {
        &[MIRACLE_NECKLACE, SHABBY_NECKLACE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30755-00.htm".to_string())
        } else if !(ctx.quest_items_count(PORTAL_STONE) > 0) {
            Some("30755-01.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30755-03.html" | "30755-04.htm" => {}
            "30755-05.htm" => {
                // J, fixed: Java's re-press gives another necklace.
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(SHABBY_NECKLACE, 1);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("30755-09.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30755-02.htm",
            (_, 1) if ctx.is_started() => {
                if ctx.quest_items_count(SHABBY_NECKLACE) > 0 {
                    "30755-06.html"
                } else {
                    ctx.give_items(SHABBY_NECKLACE, 1);
                    "30755-07.html"
                }
            }
            (_, 2) if ctx.is_started() && (ctx.quest_items_count(MIRACLE_NECKLACE) > 0) => {
                ctx.give_adena(131_236, true);
                ctx.add_exp_and_sp(702_557, 168);
                ctx.give_items(ANTHARAS_SLAYER_CIRCLET, 1);
                ctx.exit_quest(false, true);
                "30755-08.html"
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
                || !(ctx.quest_items_count(SHABBY_NECKLACE) > 0)
                || !ctx.check_if_in_range(player, 8000, false)
            {
                continue;
            }
            ctx.take_items(SHABBY_NECKLACE, -1);
            ctx.give_items(MIRACLE_NECKLACE, 1);
            ctx.set_cond(2, true);
        }
    }
}
