//! Wonders of Caring (488) — port of
//! `dist/game/data/scripts/quests/Q00488_WondersOfCaring/`, a daily quest for
//! levels 75–79: fifty Relic Boxes from the ancient monsters for Recipe
//! Merchant Dolphren. F176: the start button checks nothing; the port checks
//! the level band. F197: with the boxes gathered, the Adventurer repeated
//! the hunting reminder; the port shows the "take them to Dolphren" page.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00488_WondersOfCaring";

const ADVENTURER: i32 = 32327;
const DOLPHREN: i32 = 32880;
const MONSTERS: [i32; 9] = [
    20965, // Chimera Piece
    20970, // Soldier of Ancient Times
    20966, // Mutated Creation
    20971, // Warrior of Ancient Times
    20972, // Shaman of Ancient Times
    20967, // Creature of the Past
    20973, // Forgotten Ancient People
    20968, // Forgotten Face
    20969, // Giant's Shadow
];
const BOX: i32 = 19500; // Relic Box
const MIN_LEVEL: i32 = 75;
const MAX_LEVEL: i32 = 79;

pub struct Q00488WondersOfCaring;

impl QuestScript for Q00488WondersOfCaring {
    fn id(&self) -> i32 {
        488
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00488_WondersOfCaring"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, DOLPHREN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BOX]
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
            adventurer.then_some("32327-01.htm")
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                Some(if adventurer {
                    "32327-05.html"
                } else {
                    "32880-01.html"
                })
            } else if adventurer {
                Some("32327-06.html")
            } else {
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_adena(490_545, true);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(22_901_550, 5_496);
                }
                Some("32880-02.html")
            }
        } else if adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
            Some("32327-01.htm")
        } else if !adventurer && !ctx.is_now_available() {
            Some("32880-03.html")
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(BOX, 1, 50, 0.4, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
