//! Jewel Of Antharas (10504) — port of
//! `dist/game/data/scripts/quests/Q10504_JewelOfAntharas/`: Antharas' energy
//! caught in a crystal at its death, by every one of the party near it, for
//! its jewel, once, from 85 with a portal stone. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const THEODRIC: i32 = 30755;
const ANTHARAS: i32 = 29068;
const CLEAR_CRYSTAL: i32 = 21905;
const FILLED_CRYSTAL_ANTHARAS_ENERGY: i32 = 21907;
const JEWEL_OF_ANTHARAS: i32 = 21898;
const PORTAL_STONE: i32 = 3865;
const MIN_LEVEL: i32 = 85;

pub struct Q10504JewelOfAntharas;

impl QuestScript for Q10504JewelOfAntharas {
    fn id(&self) -> i32 {
        10504
    }

    fn name(&self) -> &'static str {
        "Q10504_JewelOfAntharas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10504_JewelOfAntharas"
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
        &[CLEAR_CRYSTAL, FILLED_CRYSTAL_ANTHARAS_ENERGY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30755-02.html".to_string())
        } else if !(ctx.quest_items_count(PORTAL_STONE) > 0) {
            Some("30755-04.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30755-05.htm" | "30755-06.htm" => {}
            "30755-07.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                ctx.give_items(CLEAR_CRYSTAL, 1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("30755-03.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30755-01.htm",
            (_, 1) if ctx.is_started() => {
                if ctx.quest_items_count(CLEAR_CRYSTAL) > 0 {
                    "30755-08.html"
                } else {
                    ctx.give_items(CLEAR_CRYSTAL, 1);
                    "30755-09.html"
                }
            }
            (_, 2) if ctx.is_started() => {
                ctx.give_items(JEWEL_OF_ANTHARAS, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest(false, true);
                "30755-10.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, true) {
            if !ctx.in_range_of_npc(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.take_items(CLEAR_CRYSTAL, -1);
                ctx.give_items(FILLED_CRYSTAL_ANTHARAS_ENERGY, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
