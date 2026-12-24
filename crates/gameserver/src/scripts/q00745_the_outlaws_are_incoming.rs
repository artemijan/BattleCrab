//! The Outlaws are Incoming (745) — port of
//! `dist/game/data/scripts/quests/Q00745_TheOutlawsAreIncoming/`, a
//! subclass hunt at 46–55: Fluter sends the player to Kelios, whose
//! gargoyles, basilisks and Ol Mahums pay out at Mouen.
//!
//! F177: Kelios's go-ahead button works at any step, so at the last step it
//! sends the quest back to the hunt. The port takes it at the first step
//! only. F176: Fluter's start button checks nothing; the port checks what
//! his offer checks. Round 22: Kelios's and Mouen's buttons answer at their
//! own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00745_TheOutlawsAreIncoming";

// Items
const GARGOYLE_FRAGMENT: i32 = 47047;
const BASILISK_SCALE: i32 = 47048;
const MAHUM_ID_TAG: i32 = 47049;
// NPCs
const FLUTTER: i32 = 30677;
const KELIOS: i32 = 33862;
const MOUEN: i32 = 30196;
/// Monster, drop.
const MONSTER_LIST: [(i32, i32); 7] = [
    (20241, GARGOYLE_FRAGMENT), // Hunter Gargoyle
    (20573, BASILISK_SCALE),    // Tarlk Basilisk
    (20574, BASILISK_SCALE),    // Elder Tarlk Basilisk
    (21261, MAHUM_ID_TAG),      // Ol Mahum Transcender
    (21262, MAHUM_ID_TAG),      // Ol Mahum Transcender
    (21263, MAHUM_ID_TAG),      // Ol Mahum Transcender
    (21264, MAHUM_ID_TAG),      // Ol Mahum Transcender
];
const MONSTERS: [i32; 7] = [
    MONSTER_LIST[0].0,
    MONSTER_LIST[1].0,
    MONSTER_LIST[2].0,
    MONSTER_LIST[3].0,
    MONSTER_LIST[4].0,
    MONSTER_LIST[5].0,
    MONSTER_LIST[6].0,
];
/// Item, count needed.
const COUNTS: [(i32, i64); 3] = [
    (GARGOYLE_FRAGMENT, 20),
    (BASILISK_SCALE, 50),
    (MAHUM_ID_TAG, 80),
];

const MIN_LEVEL: i32 = 46;
const MAX_LEVEL: i32 = 55;

pub struct Q00745TheOutlawsAreIncoming;

impl QuestScript for Q00745TheOutlawsAreIncoming {
    fn id(&self) -> i32 {
        745
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00745_TheOutlawsAreIncoming"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FLUTTER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FLUTTER, KELIOS, MOUEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[GARGOYLE_FRAGMENT, BASILISK_SCALE, MAHUM_ID_TAG]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.is_subclass_active() {
            return Some("head_blacksmith_flutter_q0745_03.htm".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "head_blacksmith_flutter_q0745_02.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "head_blacksmith_flutter_q0745_04.htm"
            | "head_blacksmith_flutter_q0745_05.htm"
            | "kelios_q0745_02.htm" => {}
            "head_blacksmith_flutter_q0745_06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "kelios_q0745_03.htm" => {
                // J, fixed: Java acts on whichever NPC was last talked to;
                // Kelios's and Mouen's buttons answer at their own NPC only.
                if ctx.npc_id == KELIOS && ctx.is_subclass_active() && ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
            }
            "mouen_q0745_03.htm" => {
                if ctx.npc_id == MOUEN && ctx.is_subclass_active() && ctx.is_cond(3) {
                    if ctx.player_level() < MIN_LEVEL {
                        return Some(ctx.no_quest_level_reward_html());
                    }
                    ctx.exit_quest(false, true);
                    for (item, count) in COUNTS {
                        ctx.take_items(item, count);
                    }
                    ctx.add_exp_and_sp(39862785, 3750);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() && ctx.npc_id == FLUTTER {
            return Some("head_blacksmith_flutter_q0745_01.htm".to_string());
        }
        // Java falls through from CREATED to STARTED for Kelios and Mouen,
        // where cond 0 matches nothing.
        let page = match (ctx.npc_id, ctx.cond()) {
            (FLUTTER, 1) => Some("head_blacksmith_flutter_q0745_07.htm"),
            (KELIOS, 1) => Some("kelios_q0745_01.htm"),
            (KELIOS, 2) => Some("kelios_q0745_04.htm"),
            (KELIOS, 3) => Some("kelios_q0745_05.htm"),
            (MOUEN, 2) => Some("mouen_q0745_01.htm"),
            (MOUEN, 3) => Some("mouen_q0745_02.htm"),
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_subclass_active() || !ctx.is_cond(2) {
            return;
        }
        let Some(&(_, item)) = MONSTER_LIST.iter().find(|(id, _)| *id == ctx.npc_id) else {
            return;
        };
        let limit = COUNTS.iter().find(|(i, _)| *i == item).map_or(0, |c| c.1);
        if ctx.quest_items_count(item) < limit {
            ctx.give_item_randomly(item, 1, limit, 1.0, true);
        }
        if COUNTS.iter().all(|&(i, n)| ctx.quest_items_count(i) >= n) {
            ctx.set_cond(3, true);
        }
    }
}
