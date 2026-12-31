//! For The Searchdog King (10365) — port of
//! `dist/game/data/scripts/quests/Q10365_ForTheSearchdogKing/`: Dep wants 20
//! King's Tonics from the husks of exploration area 4; Sebion pays.
//!
//! Java's Ye Sagira teleport device sends this quest a
//! `TELEPORT_TO_NEXT_STAGE` event that it has no case for; it is dropped
//! here too.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10364_obligations_of_the_seeker::search_ruins;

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
const USE_THE_DEVICE_TO_AREA_5: i32 = 536_505;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "33453-06.html"),
    (
        Finished(super::q10364_obligations_of_the_seeker::QUEST_NAME),
        "33453-06.html",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33453-02.htm", Show),
    ("33453-03.htm", Show),
    ("33453-04.htm", Accept),
    ("32978-02.html", Do(2, &[ExpSp(172_000, 15), Finish])),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        search_ruins(ctx, 1, (KINGS_TONIC, 20), USE_THE_DEVICE_TO_AREA_5);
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
                    ctx.send_screen_message_npc_string(USE_THE_DEVICE_TO_AREA_5, TOP_CENTER, 10000);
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
