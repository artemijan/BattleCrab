//! Kartia's Seed (10405) — port of
//! `dist/game/data/scripts/quests/Q10405_KartiasSeed/`: Shuvann in the
//! Fields of Massacre wants a hundred of Kartia's mutated seeds, for the
//! other races at 61–65. F176: the start button checks nothing; the port
//! checks the race and level.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10405_KartiasSeed";

const SHUVANN: i32 = 33867;
/// The Fields of Massacre's monsters, shared with 10786.
pub const FIELDS_OF_MASSACRE_MONSTERS: [i32; 14] = [
    21001, // Archer of Destruction
    21003, // Graveyard Lich
    21004, // Dismal Pole
    21005, // Graveyard Predator
    21002, // Doom Scout
    21006, // Doom Servant
    21007, // Doom Guard
    21008, // Doom Archer
    21009, // Doom Trooper
    21010, // Doom Warrior
    20674, // Doom Knight
    20974, // Spiteful Soul Leader
    20975, // Spiteful Soul Wizard
    20976, // Spiteful Soul Warrior
];
const KARTIA_SEED: i32 = 36714;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const ERTHEIA: i32 = 6;

pub struct Q10405KartiasSeed;

impl QuestScript for Q10405KartiasSeed {
    fn id(&self) -> i32 {
        10405
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10405_KartiasSeed"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FIELDS_OF_MASSACRE_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[KARTIA_SEED]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33867-09.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33867-08.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33867-02.htm" | "33867-03.htm" => {}
            "33867-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33867-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(31303665, 1500);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33867-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33867-05.html"
            } else {
                "33867-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly_without_npc(KARTIA_SEED, 1, 100, 1.0, true)
        {
            ctx.set_cond(2, false);
        }
    }
}
