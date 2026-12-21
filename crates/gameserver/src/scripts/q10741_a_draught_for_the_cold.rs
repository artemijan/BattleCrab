//! A Draught For The Cold (10741) — port of
//! `dist/game/data/scripts/quests/Q10741_ADraughtForTheCold/`: ten jars of
//! honey from the Honey Bees (each fills an empty jar) and ten cuts of meat
//! from the Kikus, for Leira.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10741_ADraughtForTheCold";

const SIVANTHE: i32 = 33951;
const LEIRA: i32 = 33952;
const EMPTY_HONEY_JAR: i32 = 39527;
const SWEET_HONEY: i32 = 39528;
const NUTRITIOUS_MEAT: i32 = 39529;
const HONEY_BEE: i32 = 23452;
const KIKU: i32 = 23453;
const ROBUST_HONEY_BEE: i32 = 23484;

const MIN_LEVEL: i32 = 10;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

pub struct Q10741ADraughtForTheCold;

impl QuestScript for Q10741ADraughtForTheCold {
    fn id(&self) -> i32 {
        10741
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10741_ADraughtForTheCold"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIVANTHE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIVANTHE, LEIRA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[HONEY_BEE, KIKU, ROBUST_HONEY_BEE]
    }
    fn quest_items(&self) -> &[i32] {
        &[EMPTY_HONEY_JAR, SWEET_HONEY, NUTRITIOUS_MEAT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33951-00.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33951-02.htm" => {}
            // F85: Java hands out ten more jars on every press.
            "33951-03.htm" => {
                if ctx.is_created() && self.start_condition_html(ctx).is_none() {
                    ctx.start_quest();
                    ctx.give_items(EMPTY_HONEY_JAR, 10);
                }
            }
            "33952-02.html" => {
                if ctx.is_cond(2) {
                    ctx.add_exp_and_sp(22973, 2);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = match ctx.npc_id {
            SIVANTHE if ctx.is_created() => "33951-01.htm".to_string(),
            SIVANTHE if ctx.is_started() && ctx.is_cond(1) => "33951-04.html".to_string(),
            SIVANTHE if ctx.is_completed() => ctx.already_completed_html(),
            LEIRA if ctx.is_cond(2) => "33952-01.html".to_string(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        match ctx.npc_id {
            HONEY_BEE | ROBUST_HONEY_BEE => {
                if ctx.quest_items_count(EMPTY_HONEY_JAR) > 0 {
                    ctx.take_items(EMPTY_HONEY_JAR, 1);
                    ctx.give_items(SWEET_HONEY, 1);
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
            KIKU => {
                ctx.give_item_randomly(NUTRITIOUS_MEAT, 1, 10, 1.0, true);
            }
            _ => {}
        }
        if ctx.quest_items_count(SWEET_HONEY) >= 10 && ctx.quest_items_count(NUTRITIOUS_MEAT) >= 10
        {
            ctx.set_cond(2, true);
        }
    }
}
