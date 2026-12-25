//! The logic of the two Kekropus' Letters for 70–75, With Courage (10414)
//! for fighters and With Wisdom (10415) for mages: the letter sends the
//! player to Andrei in Goddard, who sends them on to Janitt at the Wall of
//! Argos. The letter part is [`Letter`]'s.
//!
//! Each quest is a `const` of [`WallOfArgosLetter`] in its own file.

use super::quests::letter_quest::{Letter, Mark};
use super::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

// NPCs
const ANDREI: i32 = 31292;
const JANITT: i32 = 33851;
const INVISIBLE_NPC: i32 = 19543;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 37119;
const SOE_WALL_OF_ARGOS: i32 = 37032;

const MIN_LEVEL: i32 = 70;
const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_76: i32 = 1802572;
const WALL_OF_ARGOS_IS_A_GOOD_HUNTING_ZONE: i32 = 1802559;

/// What differs between the fighters' letter and the mages'.
pub(super) struct WallOfArgosLetter {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// `canShowTutorialMark`: the mages' letter, or the fighters'.
    pub mages: bool,
}

impl WallOfArgosLetter {
    /// The fields Java's constructor sets.
    fn letter(&self) -> Letter {
        Letter {
            quest_id: self.id,
            start_soe: SOE_TOWN_OF_GODDARD,
            teleport: (147491, -56633, -2776),
            ertheia: false,
            start_sound: "Npcdialog1.kekrops_quest_8",
            min_level: MIN_LEVEL,
            max_level: 75,
            mark: if self.mages {
                Mark::Mages
            } else {
                Mark::Fighters
            },
        }
    }
}

impl QuestScript for WallOfArgosLetter {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDREI, JANITT]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOE_TOWN_OF_GODDARD, SOE_WALL_OF_ARGOS]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        self.letter().start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31292-02.html" => Some(event.to_string()),
            "31292-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SOE_WALL_OF_ARGOS, 1);
                Some(event.to_string())
            }
            "33851-02.html" if ctx.is_cond(3) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(1088640, 261);
                }
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_76,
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
                    "33851-01.html"
                }
                .to_string();
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(3) {
            ctx.send_screen_message_npc_string(
                WALL_OF_ARGOS_IS_A_GOOD_HUNTING_ZONE,
                TOP_CENTER,
                6000,
            );
        }
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        self.letter().on_tutorial_mark(ctx, mark_id);
    }
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        self.letter().on_player_bypass(ctx, command);
    }
    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        self.letter().on_level_changed(ctx, old_level, new_level);
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        self.letter().on_login(ctx);
    }
    fn on_quest_aborted(&self, ctx: &mut QuestCtx) {
        self.letter().on_quest_aborted(ctx);
    }
}
