//! Kekropus' Letter: The Dragon's Transition (10530) — port of
//! `dist/game/data/scripts/quests/Q10530_KekropusLetterTheDragonsTransition/`,
//! a [`LetterQuest`] for the other races at 81–84: Kekropus's letter sends
//! the player to Jeronin in Giran, who sends them on to Namo in Dragon
//! Valley. Java's hint on the way names the Den of Evil; the client has no
//! Dragon Valley line for it, so it is kept.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::letter_quest::{Letter, Mark};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10530_KekropusLetterTheDragonsTransition";

// NPCs
const JERONIN: i32 = 30121;
const NAMO: i32 = 33973;
const INVISIBLE_NPC: i32 = 19543;
// Items
const SOE_TOWN_OF_GIRAN: i32 = 46733;
const SOE_DRAGON_VALLEY: i32 = 46734;

const MIN_LEVEL: i32 = 81;
const LETTER: Letter = Letter {
    quest_id: 10530,
    start_soe: SOE_TOWN_OF_GIRAN,
    teleport: (84015, 147219, -3395),
    ertheia: false,
    start_sound: "Npcdialog1.kekrops_quest_15",
    min_level: MIN_LEVEL,
    max_level: 84,
    mark: Mark::Anyone,
};
const YOU_HAVE_COMPLETED_ALL_OF_KEKROPUS_LETTER: i32 = 1802574;
const DEN_OF_EVIL_IS_A_GOOD_HUNTING_ZONE: i32 = 1802562;

pub struct Q10530KekropusLetterTheDragonsTransition;

impl QuestScript for Q10530KekropusLetterTheDragonsTransition {
    fn id(&self) -> i32 {
        10530
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10530_KekropusLetterTheDragonsTransition"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JERONIN, NAMO]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_TOWN_OF_GIRAN, SOE_DRAGON_VALLEY]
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
            "30121-02.htm" | "33973-02.html" => Some(event.to_string()),
            "30121-03.htm" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_DRAGON_VALLEY, 1);
                Some(event.to_string())
            }
            "33973-03.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(1533168, 306);
                }
                ctx.send_screen_message_npc_string(
                    YOU_HAVE_COMPLETED_ALL_OF_KEKROPUS_LETTER,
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
            if ctx.is_cond(2) && ctx.npc_id == JERONIN {
                html = "30121-01.htm".to_string();
            } else if ctx.is_cond(3) {
                html = if ctx.npc_id == JERONIN {
                    "30121-04.htm"
                } else {
                    "33973-01.html"
                }
                .to_string();
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(3) {
            ctx.send_screen_message_npc_string(
                DEN_OF_EVIL_IS_A_GOOD_HUNTING_ZONE,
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
