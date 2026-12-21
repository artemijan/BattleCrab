//! Hot Spring Water (485) — port of
//! `dist/game/data/scripts/quests/Q00485_HotSpringWater/`, a daily quest for
//! levels 70–74: forty Hot Springs Water Samples from the Hot Springs
//! monsters for Walderal. F176: the start button checks nothing; the port
//! checks the level band.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00485_HotSpringWater";

const ADVENTURER: i32 = 32327;
const WALDERAL: i32 = 30844;
const MONSTERS: [i32; 10] = [
    21314, // Hot Springs Bandersnatchling
    21315, // Hot Springs Buffalo
    21316, // Hot Springs Flava
    21317, // Hot Springs Atroxspawn
    21318, // Hot Springs Antelope
    21319, // Hot Springs Nepenthes
    21320, // Hot Springs Yeti
    21321, // Hot Springs Atrox
    21322, // Hot Springs Bandersnatch
    21323, // Hot Springs Grendel
];
const WATER: i32 = 19497; // Hot Springs Water Sample
const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 74;

pub struct Q00485HotSpringWater;

impl QuestScript for Q00485HotSpringWater {
    fn id(&self) -> i32 {
        485
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00485_HotSpringWater"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, WALDERAL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[WATER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32327-02.htm" | "32327-03.htm" => {}
            "32327-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let adventurer = ctx.npc_id == ADVENTURER;
        let page = if ctx.is_created() {
            adventurer.then_some("32327-01.html")
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                Some(if adventurer {
                    "32327-05.html"
                } else {
                    "30844-01.html"
                })
            } else if adventurer {
                Some("32327-06.html")
            } else {
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_adena(371_745, true);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(9_483_000, 2_275);
                }
                Some("30844-02.html")
            }
        } else if adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
            Some("32327-01.html")
        } else if !adventurer && !ctx.is_now_available() {
            Some("30844-03.html")
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(WATER, 1, 40, 0.4, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
