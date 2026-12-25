//! Request Of The Seeker (10363) — port of
//! `dist/game/data/scripts/quests/Q10363_RequestOfTheSeeker/`: Nagel wants 15
//! Husk Distribution Reports from the Crawlers and Kraphers of exploration
//! area 2; Celin pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10363_RequestOfTheSeeker";

// NPCs
const NAGEL: i32 = 33450;
const CELIN: i32 = 33451;
/// Crawler, Krapher.
const MONSTERS: [i32; 2] = [22991, 22996];

// Items
const WOODEN_HELMET: i32 = 43;
const HUSK_DISTRIBUTION_REPORT: i32 = 47606;

const MIN_LEVEL: i32 = 11;
const MAX_LEVEL: i32 = 20;
const TOP_CENTER: i32 = 2;
const USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_2: i32 = 536233;

pub struct Q10363RequestOfTheSeeker;

impl QuestScript for Q10363RequestOfTheSeeker {
    fn id(&self) -> i32 {
        10363
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10363_RequestOfTheSeeker"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAGEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAGEL, CELIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[HUSK_DISTRIBUTION_REPORT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33450-07.html") {
            return Some(html);
        }
        if !ctx.other_quest_completed(
            crate::scripts::quests::q10362_certification_of_the_seeker::QUEST_NAME,
        ) {
            return Some("33450-07.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33450-02.htm" | "33450-02a.htm" => Some(event.to_string()),
            "33450-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.send_screen_message_npc_string(
                    USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_2,
                    TOP_CENTER,
                    10000,
                );
                Some(event.to_string())
            }
            "33451-02.html" if ctx.is_cond(2) => {
                ctx.give_items(WOODEN_HELMET, 1);
                ctx.add_exp_and_sp(70000, 13);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == NAGEL {
                html = "33450-01.htm".to_string();
            }
        } else if ctx.is_started() {
            if ctx.npc_id == NAGEL {
                html = "33450-04.html".to_string();
            } else if ctx.npc_id == CELIN && ctx.is_cond(2) {
                html = "33451-01.html".to_string();
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(HUSK_DISTRIBUTION_REPORT, 1, 15, 0.8, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
