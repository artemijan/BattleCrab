//! For The Searchdog King (10365) — port of
//! `dist/game/data/scripts/quests/Q10365_ForTheSearchdogKing/`: Dep wants 20
//! King's Tonics from the husks of exploration area 4; Sebion pays.
//!
//! Java's Ye Sagira teleport device sends this quest a
//! `TELEPORT_TO_NEXT_STAGE` event that it has no case for; it is dropped
//! here too.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10365_ForTheSearchdogKing";

// NPCs
const DEP: i32 = 33453;
const SEBION: i32 = 32978;
// Monsters
const EYESAROCH: i32 = 23122;
const CRITTER: i32 = 22993;
const RIDER: i32 = 22995;

const KINGS_TONIC: i32 = 47607;
const MIN_LEVEL: i32 = 15;
const MAX_LEVEL: i32 = 25;
const TOP_CENTER: i32 = 2;
const USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_5: i32 = 536505;

pub struct Q10365ForTheSearchdogKing;

impl QuestScript for Q10365ForTheSearchdogKing {
    fn id(&self) -> i32 {
        10365
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10365_ForTheSearchdogKing"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DEP]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DEP, SEBION]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[EYESAROCH, CRITTER, RIDER]
    }
    fn quest_items(&self) -> &[i32] {
        &[KINGS_TONIC]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33453-06.html") {
            return Some(html);
        }
        if !ctx.other_quest_completed(
            crate::scripts::quests::q10364_obligations_of_the_seeker::QUEST_NAME,
        ) {
            return Some("33453-06.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33453-02.htm" | "33453-03.htm" => Some(event.to_string()),
            "33453-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "32978-02.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(172000, 15);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) && ctx.give_item_randomly(KINGS_TONIC, 1, 20, 0.5, true) {
            // Through 0, as Java does: the quest log's step flags
            // (`__compltdStateFlags`) come from that jump.
            ctx.set_cond(0, false);
            ctx.set_cond(2, false);
            ctx.send_screen_message_npc_string(
                USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_5,
                TOP_CENTER,
                4500,
            );
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == DEP {
                html = "33453-01.htm".to_string();
            }
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (DEP, 1) => {
                    ctx.send_screen_message_npc_string(
                        USE_THE_YE_SAGIRA_TELEPORT_DEVICE_TO_AREA_5,
                        TOP_CENTER,
                        10000,
                    );
                    html = "33453-05.html".to_string();
                }
                (SEBION, 2) => html = "32978-01.html".to_string(),
                _ => {}
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }
}
