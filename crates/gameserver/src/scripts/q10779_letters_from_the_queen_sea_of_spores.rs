//! Letters from the Queen: Sea of Spores (10779) — port of
//! `dist/game/data/scripts/quests/Q10779_LettersFromTheQueenSeaOfSpores/`,
//! the Ertheia [`LetterQuest`] at 52–57: Navari's letter sends the player
//! to Holint in Oren, who sends them on to Andy in the Sea of Spores.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10779_LettersFromTheQueenSeaOfSpores";

// NPCs
const HOLINT: i32 = 30191;
const ANDY: i32 = 33845;
// Items
const SOE_OREN: i32 = 39574;
const SOE_SEA_OF_SPORES: i32 = 39575;

const LETTER: Letter = Letter {
    quest_id: 10779,
    start_soe: SOE_OREN,
    teleport: (83633, 53064, -1456),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_5",
    min_level: 52,
    max_level: 57,
    mark: Mark::Anyone,
};
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_58: i32 = 1802673;

pub struct Q10779LettersFromTheQueenSeaOfSpores;

impl QuestScript for Q10779LettersFromTheQueenSeaOfSpores {
    fn id(&self) -> i32 {
        10779
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10779_LettersFromTheQueenSeaOfSpores"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HOLINT, ANDY]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_OREN, SOE_SEA_OF_SPORES]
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
            "30191-02.html" | "33845-02.html" => {}
            "30191-03.html" => {
                if ctx.is_cond(2) {
                    ctx.set_cond(3, true);
                    ctx.give_items(SOE_SEA_OF_SPORES, 1);
                }
            }
            "33845-03.html" => {
                if ctx.is_cond(3) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(635250, 152);
                    ctx.send_screen_message_npc_string(
                        GROW_STRONGER_UNTIL_NAVARI_AT_LV_58,
                        TOP_CENTER,
                        8000,
                    );
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let mut html = ctx.no_quest_html();
        if ctx.has_qs() && ctx.is_started() {
            if ctx.npc_id == HOLINT {
                html = if ctx.is_cond(2) {
                    "30191-01.html"
                } else {
                    "30191-04.html"
                }
                .to_string();
            } else if ctx.is_cond(3) {
                html = "33845-01.html".to_string();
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
