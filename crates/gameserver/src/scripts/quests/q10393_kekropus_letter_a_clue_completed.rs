//! Kekropus' Letter: A Clue Completed (10393) — port of
//! `dist/game/data/scripts/quests/Q10393_KekropusLetterAClueCompleted/`, a
//! [`LetterQuest`] for the other races at 46–51: Kekropus's letter sends
//! the player to Fluter in Oren, who sends them on to Kelios in the Outlaw
//! Forest.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::letter_quest::{Letter, Mark};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10393_KekropusLetterAClueCompleted";

// NPCs
const FLUTER: i32 = 30677;
const KELIOS: i32 = 33862;
const INVISIBLE_NPC: i32 = 19543;
// Items
const SOE_TOWN_OF_OREN: i32 = 37113;
const SOE_OUTLAW_FOREST: i32 = 37026;

const LETTER: Letter = Letter {
    quest_id: 10393,
    start_soe: SOE_TOWN_OF_OREN,
    teleport: (83676, 55510, -1512),
    ertheia: false,
    start_sound: "Npcdialog1.kekrops_quest_2",
    min_level: 46,
    max_level: 51,
    mark: Mark::Anyone,
};
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_52: i32 = 1802567;
const OUTLAW_FOREST_IS_A_GOOD_HUNTING_ZONE: i32 = 1802553;

pub struct Q10393KekropusLetterAClueCompleted;

impl QuestScript for Q10393KekropusLetterAClueCompleted {
    fn id(&self) -> i32 {
        10393
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10393_KekropusLetterAClueCompleted"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FLUTER, KELIOS]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_TOWN_OF_OREN, SOE_OUTLAW_FOREST]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        LETTER.start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30677-02.html" => Some(event.to_string()),
            "30677-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_OUTLAW_FOREST, 1);
                Some(event.to_string())
            }
            "33862-02.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(483840, 116);
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_52,
                    TOP_CENTER,
                    6000,
                );
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let mut html = ctx.no_quest_html();
        if ctx.has_qs() && ctx.is_started() {
            if ctx.is_cond(2) && ctx.npc_id == FLUTER {
                html = "30677-01.html".to_string();
            } else if ctx.is_cond(3) {
                html = if ctx.npc_id == FLUTER {
                    "30677-04.html"
                } else {
                    "33862-01.html"
                }
                .to_string();
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(3) {
            ctx.send_screen_message_npc_string(
                OUTLAW_FOREST_IS_A_GOOD_HUNTING_ZONE,
                TOP_CENTER,
                6000,
            );
        }
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        LETTER.on_tutorial_mark(ctx, mark_id);
    }
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        LETTER.on_player_bypass(ctx, command);
    }
    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        LETTER.on_level_changed(ctx, old_level, new_level);
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        LETTER.on_login(ctx);
    }
    fn on_quest_aborted(&self, ctx: &mut QuestCtx) {
        LETTER.on_quest_aborted(ctx);
    }
}
