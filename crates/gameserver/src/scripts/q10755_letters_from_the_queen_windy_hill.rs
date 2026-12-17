//! Letters from the Queen: Windy Hill (10755) — port of
//! `dist/game/data/scripts/quests/Q10755_LettersFromTheQueenWindyHill/`, a [`LetterQuest`]: Queen
//! Navari's letter sends an Ertheia of level 20–29 to Levian in Gludin,
//! who sends them on to Pio at Windy Hill with a second scroll.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10755_LettersFromTheQueenWindyHill";

// NPCs
const LEVIAN: i32 = 30037;
const PIO: i32 = 33963;
// Items
const SOE_GLUDIN_VILLAGE: i32 = 39491;
const SOE_WINDY_HILL: i32 = 39492;

const LETTER: Letter = Letter {
    quest_id: 10755,
    start_soe: SOE_GLUDIN_VILLAGE,
    teleport: (-79816, 150828, -3040),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_1",
    min_level: 20,
    max_level: 29,
    mark: Mark::Anyone,
};
const TRY_USING_THE_TELEPORT_SCROLL_LEVIAN_GAVE_YOU: i32 = 1802587;
const GROW_STRONGER_HERE_UNTIL_THE_NEXT_LETTER_AT_LV_30: i32 = 1802670;

pub struct Q10755LettersFromTheQueenWindyHill;

impl QuestScript for Q10755LettersFromTheQueenWindyHill {
    fn id(&self) -> i32 {
        10755
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10755_LettersFromTheQueenWindyHill"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEVIAN, PIO]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_GLUDIN_VILLAGE, SOE_WINDY_HILL]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        LETTER.start_condition_html(ctx)
    }

    /// Java returns the event as the page in every case, including the two
    /// guarded steps when their cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30037-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_WINDY_HILL, 1);
                ctx.send_screen_message_npc_string(
                    TRY_USING_THE_TELEPORT_SCROLL_LEVIAN_GAVE_YOU,
                    TOP_CENTER,
                    5000,
                );
            }
            "33963-03.html" if ctx.is_cond(3) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(120960, 29);
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_HERE_UNTIL_THE_NEXT_LETTER_AT_LV_30,
                    TOP_CENTER,
                    8000,
                );
                ctx.exit_quest(false, true);
            }
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let mut html = ctx.no_quest_html();
        if ctx.has_qs() && ctx.is_started() {
            if ctx.npc_id == LEVIAN {
                html = if ctx.is_cond(2) {
                    "30037-01.html"
                } else {
                    "30037-04.html"
                }
                .to_string();
            } else if ctx.is_cond(3) {
                html = "33963-01.html".to_string();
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
