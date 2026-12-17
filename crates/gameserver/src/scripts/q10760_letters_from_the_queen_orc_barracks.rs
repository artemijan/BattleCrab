//! Letters from the Queen: Orc Barracks (10760) — port of
//! `dist/game/data/scripts/quests/Q10760_LettersFromTheQueenOrcBarracks/`, a [`LetterQuest`]: Queen
//! Navari's letter sends an Ertheia of level 30–39 to Levian in Gludin,
//! who sends them on to Piotur at the Orc Barracks with a second scroll.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10760_LettersFromTheQueenOrcBarracks";

// NPCs
const LEVIAN: i32 = 30037;
const PIOTUR: i32 = 30597;
// Items
const SOE_GLUDIN_VILLAGE: i32 = 39486;
const SOE_ORC_BARRACKS: i32 = 39487;

const LETTER: Letter = Letter {
    quest_id: 10760,
    start_soe: SOE_GLUDIN_VILLAGE,
    teleport: (-79816, 150828, -3040),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_2",
    min_level: 30,
    max_level: 39,
    mark: Mark::Anyone,
};
const TRY_USING_THE_TELEPORT_SCROLL_TO_GO_TO_ORC_BARRACKS: i32 = 1802590;
const TRY_TALKING_TO_VORBOS_BY_THE_WELL: i32 = 1802615;

pub struct Q10760LettersFromTheQueenOrcBarracks;

impl QuestScript for Q10760LettersFromTheQueenOrcBarracks {
    fn id(&self) -> i32 {
        10760
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10760_LettersFromTheQueenOrcBarracks"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEVIAN, PIOTUR]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_GLUDIN_VILLAGE, SOE_ORC_BARRACKS]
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
                ctx.give_items(SOE_ORC_BARRACKS, 1);
                ctx.send_screen_message_npc_string(
                    TRY_USING_THE_TELEPORT_SCROLL_TO_GO_TO_ORC_BARRACKS,
                    TOP_CENTER,
                    5000,
                );
            }
            "30597-03.html" if ctx.is_cond(3) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(242760, 58);
                ctx.send_screen_message_npc_string(
                    TRY_TALKING_TO_VORBOS_BY_THE_WELL,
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
                html = "30597-01.html".to_string();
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
