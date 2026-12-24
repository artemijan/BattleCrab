//! The Role of a Watcher (787) — port of
//! `dist/game/data/scripts/quests/Q00787_TheRoleOfAWatcher/`: Namo's
//! daily for Ertheia of 81–84: 50 Dragon Bone Dust from Dragon Valley,
//! then up to 900 Dragon Bone Fragments; every hundred fragments adds
//! another Emissary's Reward Box and another share of exp, up to ten.
//! F176: the start button checked nothing; the port checks race, level and
//! state.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00787_TheRoleOfAWatcher";

const NAMO: i32 = 33973;
const MONSTERS: [i32; 19] = [
    23423, // Mesmer Dragon
    23424, // Gargoyle Dragon
    23425, // Black Dragon
    23427, // Sand Dragon
    23428, // Captain Dragonblood
    23429, // Minion Dragonblood
    23436, // Cave Servant Archer
    23437, // Cave Servant Warrior
    23438, // Metallic Cave Servant
    23439, // Iron Cave Servant
    23440, // Headless Knight
    23430, // Prey Drake
    23431, // Beast Drake
    23432, // Dust Drake
    23433, // Vampiric Drake
    23441, // Bloody Grave Warrior
    23442, // Dark Grave Warrior
    23443, // Dark Grave Wizard
    23444, // Dark Grave Knight
];
const DRAGON_BONE_DUST: i32 = 39736;
const DRAGON_BONE_FRAGMENT: i32 = 39737;
const EMISSARY_REWARD_BOX: i32 = 39728; // High-grade
const DUST_COUNT: i64 = 50;
const FRAGMENT_LIMIT: i64 = 900;
const ERTHEIA: i32 = 6;
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;

pub struct Q00787TheRoleOfAWatcher;

impl QuestScript for Q00787TheRoleOfAWatcher {
    fn id(&self) -> i32 {
        787
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00787_TheRoleOfAWatcher"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAMO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAMO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[DRAGON_BONE_DUST, DRAGON_BONE_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("noErtheia.html".to_string());
        }
        let level = ctx.player_level();
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&level)).then(|| "no_level.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33973-02.htm" | "33973-03.htm" | "33973-07.html" | "33973-08.html" => {}
            "33973-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33973-09.html" => {
                if ctx.quest_items_count(DRAGON_BONE_DUST) < DUST_COUNT {
                    return None;
                }
                // One share below 100 fragments, one more per hundred, ten
                // from 900.
                let shares = (ctx.quest_items_count(DRAGON_BONE_FRAGMENT) / 100).min(9) + 1;
                ctx.add_exp_and_sp(14_140_350 * shares, 3393 * shares);
                ctx.give_items(EMISSARY_REWARD_BOX, shares);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("33973-10.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "33973-01.htm"
        } else if ctx.is_cond(1) {
            "33973-05.html"
        } else if ctx.is_cond(2) {
            "33973-06.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly(DRAGON_BONE_DUST, 1, DUST_COUNT, 0.15, true) {
            ctx.set_cond(2, true);
        }
        // The kill that fills the dust also rolls for a fragment, as in
        // Java.
        if ctx.is_cond(2)
            && ctx.give_item_randomly(DRAGON_BONE_FRAGMENT, 1, FRAGMENT_LIMIT, 0.25, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
