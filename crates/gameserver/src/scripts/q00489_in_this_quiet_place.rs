//! In This Quiet Place (489) — port of
//! `dist/game/data/scripts/quests/Q00489_InThisQuietPlace/`, a daily quest for
//! levels 75–79: seventy-seven Traces of Evil Spirit from the scarabs, ants
//! and shrine guards for Bestian. F176: the start button checks nothing; the
//! port checks the level band.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00489_InThisQuietPlace";

const ADVENTURER: i32 = 32327;
const BESTIAN: i32 = 31280;
const MONSTERS: [i32; 6] = [
    21646, // Grave Scarab
    21647, // Scavenger Scarab
    21648, // Grave Ant
    21649, // Scavenger Ant
    21650, // Shrine Knight
    21651, // Shrine Guard
];
const EVIL_SPIRIT: i32 = 19501; // Trace of Evil Spirit
const MIN_LEVEL: i32 = 75;
const MAX_LEVEL: i32 = 79;

pub struct Q00489InThisQuietPlace;

impl QuestScript for Q00489InThisQuietPlace {
    fn id(&self) -> i32 {
        489
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00489_InThisQuietPlace"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, BESTIAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[EVIL_SPIRIT]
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
                    "31280-01.html"
                })
            } else if adventurer {
                Some("32327-06.html")
            } else {
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_adena(426_045, true);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(19_890_000, 4_773);
                }
                Some("32180-02.html")
            }
        } else if adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
            Some("32327-01.htm")
        } else if !adventurer && !ctx.is_now_available() {
            Some("32180-03.html")
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(EVIL_SPIRIT, 1, 77, 0.4, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
