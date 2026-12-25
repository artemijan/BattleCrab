//! Obligations Of The Seeker (10364) — port of
//! `dist/game/data/scripts/quests/Q10364_ObligationsOfTheSeeker/`: Celin sends
//! the player to Walter, who wants five Dirty Paper Pieces from the Kraphers
//! and Avians of exploration area 3; Dep pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10364_ObligationsOfTheSeeker";

// NPCs
const CELIN: i32 = 33451;
const WALTER: i32 = 33452;
const DEP: i32 = 33453;
const KRAPHER: i32 = 22996;
const AVIAN: i32 = 22994;

// Items
const DIRTY_PAPER_PIECES: i32 = 17578;
const LEATHER_SHOES: i32 = 37;

const MIN_LEVEL: i32 = 13;
const MAX_LEVEL: i32 = 25;
const TOP_CENTER: i32 = 2;
const USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_3: i32 = 536341;
const USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_4: i32 = 536442;

pub struct Q10364ObligationsOfTheSeeker;

impl QuestScript for Q10364ObligationsOfTheSeeker {
    fn id(&self) -> i32 {
        10364
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10364_ObligationsOfTheSeeker"
    }
    fn start_npcs(&self) -> &[i32] {
        &[CELIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[CELIN, WALTER, DEP]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KRAPHER, AVIAN]
    }
    fn quest_items(&self) -> &[i32] {
        &[DIRTY_PAPER_PIECES]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33451-04.html") {
            return Some(html);
        }
        if !ctx
            .other_quest_completed(crate::scripts::quests::q10363_request_of_the_seeker::QUEST_NAME)
        {
            return Some("33451-04.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33451-02.htm" | "33452-02.html" | "33452-03.html" | "33453-02.html"
            | "33453-03.html" => Some(event.to_string()),
            "33451-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.send_screen_message_npc_string(
                    USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_3,
                    TOP_CENTER,
                    10000,
                );
                Some(event.to_string())
            }
            "33452-04.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                Some(event.to_string())
            }
            "33453-04.html" if ctx.is_cond(3) => {
                ctx.give_items(LEATHER_SHOES, 1);
                ctx.add_exp_and_sp(114000, 14);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(2)
            && ctx.give_item_randomly(DIRTY_PAPER_PIECES, 1, 5, 0.5, true)
        {
            // Through 0, as Java does: the quest log's step flags
            // (`__compltdStateFlags`) come from that jump.
            ctx.set_cond(0, false);
            ctx.set_cond(3, false);
            ctx.send_screen_message_npc_string(
                USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_4,
                TOP_CENTER,
                4500,
            );
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == CELIN {
                html = "33451-01.htm".to_string();
            }
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (CELIN, 1) => {
                    ctx.send_screen_message_npc_string(
                        USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_3,
                        TOP_CENTER,
                        10000,
                    );
                    html = "33451-05.html".to_string();
                }
                (WALTER, 1) => html = "33452-01.html".to_string(),
                (WALTER, 2) => html = "33452-05.html".to_string(),
                (WALTER, 3) => html = "33452-06.html".to_string(),
                (DEP, 3) => html = "33453-01.html".to_string(),
                _ => {}
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }
}
