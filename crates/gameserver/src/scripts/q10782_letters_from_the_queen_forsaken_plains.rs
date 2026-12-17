//! Letters from the Queen: Forsaken Plains (10782) — port of
//! `dist/game/data/scripts/quests/Q10782_LettersFromTheQueenForsakenPlains/`,
//! the Ertheia [`LetterQuest`] at 56–60: Navari's letter sends the player
//! to Orven in Aden, who sends them on to Novian in the Forsaken Plains.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10782_LettersFromTheQueenForsakenPlains";

// NPCs
const ORVEN: i32 = 30857;
const NOVIAN: i32 = 33866;
// Items
const SOE_ADEN: i32 = 39576;
const SOE_FORSAKEN_PLAINS: i32 = 39577;

const LETTER: Letter = Letter {
    quest_id: 10782,
    start_soe: SOE_ADEN,
    teleport: (147446, 22761, -1984),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_6",
    min_level: 56,
    max_level: 60,
    mark: Mark::Anyone,
};
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_61: i32 = 1802674;

pub struct Q10782LettersFromTheQueenForsakenPlains;

impl QuestScript for Q10782LettersFromTheQueenForsakenPlains {
    fn id(&self) -> i32 {
        10782
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10782_LettersFromTheQueenForsakenPlains"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ORVEN, NOVIAN]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_ADEN, SOE_FORSAKEN_PLAINS]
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
            "30857-02.html" | "33866-02.html" => {}
            "30857-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_FORSAKEN_PLAINS, 1);
            }
            "33866-03.html" if ctx.is_cond(3) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(731010, 175);
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_NAVARI_AT_LV_61,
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
                html = "33866-01.html".to_string();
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
