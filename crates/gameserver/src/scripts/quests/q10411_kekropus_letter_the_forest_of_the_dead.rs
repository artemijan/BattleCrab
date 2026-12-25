//! Kekropus' Letter: The Forest of the Dead (10411) — port of
//! `dist/game/data/scripts/quests/Q10411_KekropusLetterTheForestOfTheDead/`,
//! a [`LetterQuest`] for mages of the other races at 65–69: Kekropus's letter sends
//! the player to Mathias in Rune, who sends them on to Hatuba in the
//! Forest of the Dead. Only mages get it; fighters get 10408.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::letter_quest::{Letter, Mark};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10411_KekropusLetterTheForestOfTheDead";

// NPCs
const MATHIAS: i32 = 31340;
const HATUBA: i32 = 33849;
const INVISIBLE_NPC: i32 = 19543;
// Items
const SOE_TOWN_OF_RUNE: i32 = 37118;
const SOE_FOREST_OF_THE_DEAD: i32 = 37031;

const MIN_LEVEL: i32 = 65;
const LETTER: Letter = Letter {
    quest_id: 10411,
    start_soe: SOE_TOWN_OF_RUNE,
    teleport: (42682, -47986, -792),
    ertheia: false,
    start_sound: "Npcdialog1.kekrops_quest_7",
    min_level: MIN_LEVEL,
    max_level: 69,
    mark: Mark::Mages,
};
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_70: i32 = 1802571;
const FOREST_OF_THE_DEAD_IS_A_GOOD_HUNTING_ZONE: i32 = 1802558;

pub struct Q10411KekropusLetterTheForestOfTheDead;

impl QuestScript for Q10411KekropusLetterTheForestOfTheDead {
    fn id(&self) -> i32 {
        10411
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10411_KekropusLetterTheForestOfTheDead"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS, HATUBA]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_TOWN_OF_RUNE, SOE_FOREST_OF_THE_DEAD]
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
            "31340-02.html" => Some(event.to_string()),
            "31340-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_FOREST_OF_THE_DEAD, 1);
                Some(event.to_string())
            }
            "33849-02.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(942690, 226);
                }
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_70,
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
            if ctx.is_cond(2) && ctx.npc_id == MATHIAS {
                html = "31340-01.html".to_string();
            } else if ctx.is_cond(3) {
                html = if ctx.npc_id == MATHIAS {
                    "31340-04.html"
                } else {
                    "33849-01.html"
                }
                .to_string();
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(3) {
            ctx.send_screen_message_npc_string(
                FOREST_OF_THE_DEAD_IS_A_GOOD_HUNTING_ZONE,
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
