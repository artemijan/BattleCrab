//! Letters from the Queen: Cruma Tower, Part 1 (10769) — port of
//! `dist/game/data/scripts/quests/Q10769_LettersFromTheQueenCrumaTowerPart1/`,
//! a [`LetterQuest`]: Queen Navari's letter sends an Ertheia of level 40–45
//! to Sylvain in Dion, who sends them on to Lorain at Cruma Tower.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::letter_quest::{Letter, Mark};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10769_LettersFromTheQueenCrumaTowerPart1";

// NPCs
const SYLVAIN: i32 = 30070;
const LORAIN: i32 = 30673;
// Items
const SOE_DION_TOWN: i32 = 39593;
const SOE_CRUMA_TOWER: i32 = 39594;
const ENCHANT_WEAPON_C: i32 = 951;
const ENCHANT_ARMOR_C: i32 = 952;

const LETTER: Letter = Letter {
    quest_id: 10769,
    start_soe: SOE_DION_TOWN,
    teleport: (16014, 142326, -2688),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_3",
    min_level: 40,
    max_level: 45,
    mark: Mark::Anyone,
};
const TRY_USING_THE_TELEPORT_SCROLL_SYLVAIN_GAVE_YOU: i32 = 1802591;
const GROW_STRONGER_UNTIL_NAVARI_AT_LV_46: i32 = 1802671;

pub struct Q10769LettersFromTheQueenCrumaTowerPart1;

impl QuestScript for Q10769LettersFromTheQueenCrumaTowerPart1 {
    fn id(&self) -> i32 {
        10769
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10769_LettersFromTheQueenCrumaTowerPart1"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SYLVAIN, LORAIN]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_DION_TOWN, SOE_CRUMA_TOWER]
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
            "30070-02.html" | "30673-02.html" => {}
            "30070-03.html" => {
                if ctx.is_cond(2) {
                    ctx.set_cond(3, true);
                    ctx.give_items(SOE_CRUMA_TOWER, 1);
                    ctx.send_screen_message_npc_string(
                        TRY_USING_THE_TELEPORT_SCROLL_SYLVAIN_GAVE_YOU,
                        TOP_CENTER,
                        5000,
                    );
                }
            }
            "30673-03.html" => {
                if ctx.is_cond(3) {
                    ctx.give_items(ENCHANT_WEAPON_C, 1);
                    ctx.give_items(ENCHANT_ARMOR_C, 1);
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(370440, 88);
                    ctx.send_screen_message_npc_string(
                        GROW_STRONGER_UNTIL_NAVARI_AT_LV_46,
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
            if ctx.npc_id == SYLVAIN {
                html = if ctx.is_cond(2) {
                    "30070-01.html"
                } else {
                    "30070-04.html"
                }
                .to_string();
            } else if ctx.is_cond(3) {
                html = "30673-01.html".to_string();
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
