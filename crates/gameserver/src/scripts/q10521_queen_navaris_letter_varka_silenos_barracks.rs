//! Queen Navari's Letter: Varka Silenos Barracks (10521) — port of
//! `dist/game/data/scripts/quests/Q10521_QueenNavarisLetterVarkaSilenosBarracks/`,
//! the Ertheia [`LetterQuest`] at 76–80 for Rippers: Navari's letter sends
//! the player to High Priest Gregory in Goddard, who sends them on to Hansen
//! at the Varka Silenos Barracks. Stratomancers get 10525.
//!
//! [`LetterQuest`]: super::letter_quest

use super::letter_quest::{Letter, Mark};
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10521_QueenNavarisLetterVarkaSilenosBarracks";

// NPCs
const GREGORY: i32 = 31279;
const HANSEN: i32 = 33853;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 46731;
const SOE_VARKA_SILENOS_BARRACKS: i32 = 46730;
const RIPPER: i32 = 186;

const MIN_LEVEL: i32 = 76;
const LETTER: Letter = Letter {
    quest_id: 10521,
    start_soe: SOE_TOWN_OF_GODDARD,
    teleport: (147711, -52920, -2728),
    ertheia: true,
    start_sound: "Npcdialog1.serenia_quest_13",
    min_level: MIN_LEVEL,
    max_level: 80,
    mark: Mark::Class(RIPPER),
};
const YOU_HAVE_COMPLETED_ALL_OF_QUEEN_NAVARIS_LETTER: i32 = 1802678;

pub struct Q10521QueenNavarisLetterVarkaSilenosBarracks;

impl QuestScript for Q10521QueenNavarisLetterVarkaSilenosBarracks {
    fn id(&self) -> i32 {
        10521
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10521_QueenNavarisLetterVarkaSilenosBarracks"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GREGORY, HANSEN]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_TOWN_OF_GODDARD, SOE_VARKA_SILENOS_BARRACKS]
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
            "31279-02.htm" => {}
            "31279-03.htm" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_VARKA_SILENOS_BARRACKS, 1);
            }
            "33853-02.htm" if ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(1277640, 306);
                ctx.give_story_quest_reward();
                ctx.send_screen_message_npc_string(
                    YOU_HAVE_COMPLETED_ALL_OF_QUEEN_NAVARIS_LETTER,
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
            if ctx.npc_id == GREGORY {
                html = if ctx.is_cond(2) {
                    "31279-01.htm"
                } else {
                    "31279-04.html"
                }
                .to_string();
            } else if ctx.is_cond(3) {
                html = "33853-01.html".to_string();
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
