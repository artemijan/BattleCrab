//! Divinity Protector (470) — port of
//! `dist/game/data/scripts/quests/Q00470_DivinityProtector/`, a daily quest
//! for levels 60–64: the Adventurers' Guide sends the player to cleanse the
//! Valley of Saints for Agripel, twenty Remnant Ashes. F176: the start
//! button checks nothing; the port checks the level band.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const ADVENTURER: i32 = 32327;
const AGRIPEL: i32 = 31348;
const MONSTERS: [i32; 20] = [
    21520, // Eye of Splendor
    21521, // Claws of Splendor
    21523, // Flash of Splendor
    21524, // Blade of Splendor
    21526, // Wisdom of Splendor
    21542, // Pilgrim's Disciple
    21543, // Page of Pilgrim
    21527, // Fury of Splendor
    21529, // Soul of Splendor
    21541, // Pilgrim of Splendor
    21530, // Victory of Splendor
    21532, // Shout of Splendor
    21533, // Alliance of Splendor
    21535, // Signet of Splendor
    21536, // Crown of Splendor
    21545, // Judge of Fire
    21546, // Judge of Light
    21537, // Fang of Splendor
    21539, // Wailing of Splendor
    21544, // Judge of Splendor
];
const ASH: i32 = 19489;
const MIN_LEVEL: i32 = 60;
const MAX_LEVEL: i32 = 64;

pub struct Q00470DivinityProtector;

impl QuestScript for Q00470DivinityProtector {
    fn id(&self) -> i32 {
        470
    }
    fn name(&self) -> &'static str {
        "Q00470_DivinityProtector"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00470_DivinityProtector"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, AGRIPEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[ASH]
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
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let adventurer = ctx.npc_id == ADVENTURER;
        if ctx.is_completed() && adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            adventurer.then_some("32327-01.htm")
        } else if !ctx.is_started() {
            None
        } else if ctx.is_cond(1) {
            Some(if adventurer {
                "32327-05.html"
            } else {
                "31348-01.html"
            })
        } else if !ctx.is_cond(2) {
            None
        } else if adventurer {
            Some("32327-06.html")
        } else {
            ctx.exit_quest_type(QuestType::Daily, true);
            ctx.give_adena(194_000, true);
            if ctx.player_level() >= MIN_LEVEL {
                ctx.add_exp_and_sp(1_879_400, 451);
            }
            Some("31348-02.html")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly_without_npc(ASH, 1, 20, 0.20, true)
        {
            ctx.set_cond(2, false);
        }
    }
}
