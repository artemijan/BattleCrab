//! Jewel Of Valakas (10505) — port of
//! `dist/game/data/scripts/quests/Q10505_JewelOfValakas/`: Valakas' energy
//! caught in a crystal at its death, by every one of the party near it, for
//! its jewel, once, from 85 with a floating stone. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KLEIN: i32 = 31540;
const VALAKAS: i32 = 29028;
const EMPTY_CRYSTAL: i32 = 21906;
const FILLED_CRYSTAL_VALAKAS_ENERGY: i32 = 21908;
const JEWEL_OF_VALAKAS: i32 = 21896;
const VACUALITE_FLOATING_STONE: i32 = 7267;
const MIN_LEVEL: i32 = 85;

pub struct Q10505JewelOfValakas;

impl QuestScript for Q10505JewelOfValakas {
    fn id(&self) -> i32 {
        10505
    }

    fn name(&self) -> &'static str {
        "Q10505_JewelOfValakas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10505_JewelOfValakas"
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
        &[EMPTY_CRYSTAL, FILLED_CRYSTAL_VALAKAS_ENERGY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31540-02.html".to_string())
        } else if !(ctx.quest_items_count(VACUALITE_FLOATING_STONE) > 0) {
            Some("31540-04.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31540-05.htm" | "31540-06.htm" => {}
            "31540-07.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                ctx.give_items(EMPTY_CRYSTAL, 1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("31540-03.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "31540-01.htm",
            (_, 1) if ctx.is_started() => {
                if ctx.quest_items_count(EMPTY_CRYSTAL) > 0 {
                    "31540-08.html"
                } else {
                    ctx.give_items(EMPTY_CRYSTAL, 1);
                    "31540-09.html"
                }
            }
            (_, 2) if ctx.is_started() => {
                ctx.give_items(JEWEL_OF_VALAKAS, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest(false, true);
                "31540-10.html"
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
                ctx.take_items(EMPTY_CRYSTAL, -1);
                ctx.give_items(FILLED_CRYSTAL_VALAKAS_ENERGY, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
