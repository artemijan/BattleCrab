//! Kekropus' Letter: Kampf's Whereabouts (10419) — port of
//! `dist/game/data/scripts/quests/Q10419_KekropusLetterKampfsWhereabouts/`,
//! a [`LetterQuest`] for fighters of the other races at 76–80: Kekropus's letter sends
//! the player to Andrei in Goddard, who sends them on to Hansen at the
//! Varka Silenos Barracks. Only fighters get it; mages get 10424.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::letter_quest::{Letter, Mark};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10419_KekropusLetterKampfsWhereabouts";

// NPCs
const ANDREI: i32 = 31292;
const HANSEN: i32 = 33853;
const INVISIBLE_NPC: i32 = 19543;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 37121;
const SOE_VARKA_SILENOS_BARRACKS: i32 = 37034;

const MIN_LEVEL: i32 = 76;
const LETTER: Letter = Letter {
    quest_id: 10419,
    start_soe: SOE_TOWN_OF_GODDARD,
    teleport: (147491, -56633, -2776),
    ertheia: false,
    start_sound: "Npcdialog1.kekrops_quest_9",
    min_level: MIN_LEVEL,
    max_level: 80,
    mark: Mark::Fighters,
};
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_81: i32 = 1802573;
const VARKA_SILENOS_BARRACKS_IS_A_GOOD_HUNTING_ZONE: i32 = 1802560;

pub struct Q10419KekropusLetterKampfsWhereabouts;

impl QuestScript for Q10419KekropusLetterKampfsWhereabouts {
    fn id(&self) -> i32 {
        10419
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10419_KekropusLetterKampfsWhereabouts"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDREI, HANSEN]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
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
            "31292-02.html" => Some(event.to_string()),
            "31292-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_VARKA_SILENOS_BARRACKS, 1);
                Some(event.to_string())
            }
            "33853-02.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(1277640, 306);
                }
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_81,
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
            if ctx.is_cond(2) && ctx.npc_id == ANDREI {
                html = "31292-01.html".to_string();
            } else if ctx.is_cond(3) {
                html = if ctx.npc_id == ANDREI {
                    "31292-04.html"
                } else {
                    "33853-01.html"
                }
                .to_string();
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(3) {
            ctx.send_screen_message_npc_string(
                VARKA_SILENOS_BARRACKS_IS_A_GOOD_HUNTING_ZONE,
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
