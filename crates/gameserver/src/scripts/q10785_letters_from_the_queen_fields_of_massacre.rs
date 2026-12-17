//! Letters from the Queen: Fields of Massacre (10785) — port of
//! `dist/game/data/scripts/quests/Q10785_LettersFromTheQueenFieldsOfMassacre/`,
//! the Ertheia [`LetterQuest`] at 61–64: Navari's letter sends the player
//! to Orven in Aden, who sends them on to Shuvann in the Fields of Massacre.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10785_LettersFromTheQueenFieldsOfMassacre";

// NPCs
const ORVEN: i32 = 30857;
const SHUVANN: i32 = 33867;
// Items
const SOE_ADEN: i32 = 39578;
const SOE_FIELDS_OF_MASSACRE: i32 = 39579;

const LETTER: Letter = Letter {
    quest_id: 10785,
    start_soe: SOE_ADEN,
    teleport: (147446, 22761, -1984),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_7",
    min_level: 61,
    max_level: 64,
    mark: Mark::Anyone,
};
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_65: i32 = 1802675;

pub struct Q10785LettersFromTheQueenFieldsOfMassacre;

impl QuestScript for Q10785LettersFromTheQueenFieldsOfMassacre {
    fn id(&self) -> i32 {
        10785
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10785_LettersFromTheQueenFieldsOfMassacre"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ORVEN, SHUVANN]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_ADEN, SOE_FIELDS_OF_MASSACRE]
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
            "30857-02.html" | "33867-02.html" => {}
            "30857-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_FIELDS_OF_MASSACRE, 1);
            }
            "33867-03.html" if ctx.is_cond(3) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(807240, 193);
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_NAVARI_AT_LV_65,
                    TOP_CENTER,
                    8000,
                );
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let mut html = ctx.no_quest_html();
        if ctx.has_qs() && ctx.is_started() {
            if ctx.npc_id == ORVEN {
                html = if ctx.is_cond(2) {
                    "30857-01.html"
                } else {
                    "30857-04.html"
                }
                .to_string();
            } else if ctx.is_cond(3) {
                html = "33867-01.html".to_string();
            }
        }
        Some(html)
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
