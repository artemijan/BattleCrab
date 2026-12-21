//! Letters from the Queen: Forest of the Dead (10792) — port of
//! `dist/game/data/scripts/quests/Q10792_LettersFromTheQueenForestOfTheDead/`,
//! the Ertheia [`LetterQuest`] for mages at 65–69: Navari's letter sends the
//! player to Innocentin in Rune, who sends them on to Hatuba in the Forest of
//! the Dead. Fighters get 10789. F194: a wrong-step button showed its page
//! without doing anything; the port shows nothing, as 10789 does.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10792_LettersFromTheQueenForestOfTheDead";

// NPCs
const INNOCENTIN: i32 = 31328;
const HATUBA: i32 = 33849;
// Items
const SOE_RUNE: i32 = 39582;
const SOE_FOREST_OF_DEAD: i32 = 39583;

const LETTER: Letter = Letter {
    quest_id: 10792,
    start_soe: SOE_RUNE,
    teleport: (36563, -49178, -1128),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_8",
    min_level: 65,
    max_level: 69,
    mark: Mark::Mages,
};
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_70: i32 = 1802676;

pub struct Q10792LettersFromTheQueenForestOfTheDead;

impl QuestScript for Q10792LettersFromTheQueenForestOfTheDead {
    fn id(&self) -> i32 {
        10792
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10792_LettersFromTheQueenForestOfTheDead"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[INNOCENTIN, HATUBA]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_RUNE, SOE_FOREST_OF_DEAD]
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
            "31328-02.html" | "33849-02.html" => {}
            "31328-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_FOREST_OF_DEAD, 1);
            }
            "33849-03.html" if ctx.is_cond(3) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(942690, 226);
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_NAVARI_AT_LV_70,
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
            if ctx.npc_id == INNOCENTIN {
                html = if ctx.is_cond(2) {
                    "31328-01.html"
                } else {
                    "31328-04.html"
                }
                .to_string();
            } else if ctx.is_cond(3) {
                html = "33849-01.html".to_string();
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
