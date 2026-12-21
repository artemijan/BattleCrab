//! Letters from the Queen: Swamp of Screams (10789) — port of
//! `dist/game/data/scripts/quests/Q10789_LettersFromTheQueenSwampOfScreams/`,
//! the Ertheia [`LetterQuest`] for fighters at 65–69: Navari's letter sends
//! the player to Innocentin in Rune, who sends them on to Dokara in the
//! Swamp of Screams. Mages get 10792.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10789_LettersFromTheQueenSwampOfScreams";

// NPCs
const INNOCENTIN: i32 = 31328;
const DOKARA: i32 = 33847;
// Items
const SOE_RUNE: i32 = 39580;
const SOE_SWAMP_OF_SCREAMS: i32 = 39581;

const LETTER: Letter = Letter {
    quest_id: 10789,
    start_soe: SOE_RUNE,
    teleport: (36563, -49178, -1128),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_9",
    min_level: 65,
    max_level: 69,
    mark: Mark::Fighters,
};
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_70: i32 = 1802676;

pub struct Q10789LettersFromTheQueenSwampOfScreams;

impl QuestScript for Q10789LettersFromTheQueenSwampOfScreams {
    fn id(&self) -> i32 {
        10789
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10789_LettersFromTheQueenSwampOfScreams"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[INNOCENTIN, DOKARA]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_RUNE, SOE_SWAMP_OF_SCREAMS]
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
            "31328-02.html" | "33847-02.html" => {}
            "31328-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_SWAMP_OF_SCREAMS, 1);
            }
            "33847-03.html" if ctx.is_cond(3) => {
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
                html = "33847-01.html".to_string();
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
