//! Waiting for the Summer (474) — port of
//! `dist/game/data/scripts/quests/Q00474_WaitingForTheSummer/`, a daily
//! quest for levels 60–64: thirty each of buffalo, ursus and yeti meat from
//! the Frozen Labyrinth for Vishotsky. F176: the start button checks
//! nothing; the port checks the level band.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const ADVENTURER: i32 = 32327;
const VISHOTSKY: i32 = 31981;
const LOST_BUFFALO: i32 = 22093;
const FROST_BUFFALO: i32 = 22094;
const URSUS_CUB: i32 = 22095;
const URSUS: i32 = 22096;
const LOST_YETI: i32 = 22097;
const FROST_YETI: i32 = 22098;
const BUFFALO_MEAT: i32 = 19490;
const URSUS_MEAT: i32 = 19491;
const YETI_MEAT: i32 = 19492;
const MIN_LEVEL: i32 = 60;
const MAX_LEVEL: i32 = 64;
const DROP_CHANCE: f64 = 0.16;

pub struct Q00474WaitingForTheSummer;

impl QuestScript for Q00474WaitingForTheSummer {
    fn id(&self) -> i32 {
        474
    }
    fn name(&self) -> &'static str {
        "Q00474_WaitingForTheSummer"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00474_WaitingForTheSummer"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, VISHOTSKY]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            LOST_BUFFALO,
            FROST_BUFFALO,
            URSUS_CUB,
            URSUS,
            LOST_YETI,
            FROST_YETI,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[BUFFALO_MEAT, URSUS_MEAT, YETI_MEAT]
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
        let page = if ctx.npc_id == ADVENTURER {
            if ctx.is_completed() && ctx.is_now_available() {
                ctx.set_state(state::CREATED);
            }
            if ctx.is_created() {
                Some("32327-01.htm")
            } else if ctx.is_started() {
                Some(if ctx.is_cond(1) {
                    "32327-05.html"
                } else {
                    "32327-06.html"
                })
            } else {
                None
            }
        } else if ctx.is_started() && ctx.is_cond(2) {
            ctx.give_adena(194_000, true);
            if ctx.player_level() >= MIN_LEVEL {
                ctx.add_exp_and_sp(1_879_400, 451);
            }
            ctx.exit_quest_type(QuestType::Daily, true);
            Some("31981-01.html")
        } else if ctx.is_completed() && !ctx.is_now_available() {
            Some("31981-02.html")
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let item = match ctx.npc_id {
            LOST_BUFFALO | FROST_BUFFALO => BUFFALO_MEAT,
            URSUS | URSUS_CUB => URSUS_MEAT,
            LOST_YETI | FROST_YETI => YETI_MEAT,
            _ => return,
        };
        ctx.give_item_randomly(item, 1, 30, DROP_CHANCE, true);
        if [BUFFALO_MEAT, URSUS_MEAT, YETI_MEAT]
            .iter()
            .all(|&m| ctx.quest_items_count(m) >= 30)
        {
            ctx.set_cond(2, false);
        }
    }
}
