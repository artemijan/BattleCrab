//! Kekropus' Letter: A Hidden Meaning (10404) — port of
//! `dist/game/data/scripts/quests/Q10404_KekropusLetterAHiddenMeaning/`,
//! a [`LetterQuest`] for the other races at 61–64: Kekropus's letter sends
//! the player to Paterson in Aden, who sends them on to Shuvann in the
//! Fields of Massacre.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::letter_quest::{Letter, Mark};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10404_KekropusLetterAHiddenMeaning";

// NPCs
const PATERSON: i32 = 33864;
const SHUVANN: i32 = 33867;
const INVISIBLE_NPC: i32 = 19543;
// Items
const SOE_TOWN_OF_ADEN: i32 = 37116;
const SOE_FIELDS_OF_MASSACRE: i32 = 37029;

const MIN_LEVEL: i32 = 61;
const LETTER: Letter = Letter {
    quest_id: 10404,
    start_soe: SOE_TOWN_OF_ADEN,
    teleport: (147619, 24681, -1984),
    ertheia: false,
    start_sound: "Npcdialog1.kekrops_quest_5",
    min_level: MIN_LEVEL,
    max_level: 64,
    mark: Mark::Anyone,
};
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_65: i32 = 1802570;
const FIELDS_OF_MASSACRE_IS_A_GOOD_HUNTING_ZONE: i32 = 1802556;

pub struct Q10404KekropusLetterAHiddenMeaning;

impl QuestScript for Q10404KekropusLetterAHiddenMeaning {
    fn id(&self) -> i32 {
        10404
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10404_KekropusLetterAHiddenMeaning"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PATERSON, SHUVANN]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_TOWN_OF_ADEN, SOE_FIELDS_OF_MASSACRE]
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
            "33864-02.html" => Some(event.to_string()),
            "33864-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_FIELDS_OF_MASSACRE, 1);
                Some(event.to_string())
            }
            "33867-02.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(807240, 193);
                }
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_65,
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
            if ctx.is_cond(2) && ctx.npc_id == PATERSON {
                html = "33864-01.html".to_string();
            } else if ctx.is_cond(3) {
                html = if ctx.npc_id == PATERSON {
                    "33864-04.html"
                } else {
                    "33867-01.html"
                }
                .to_string();
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(3) {
            ctx.send_screen_message_npc_string(
                FIELDS_OF_MASSACRE_IS_A_GOOD_HUNTING_ZONE,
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
