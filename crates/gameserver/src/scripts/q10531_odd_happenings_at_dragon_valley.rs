//! Odd Happenings at Dragon Valley (10531) — port of
//! `dist/game/data/scripts/quests/Q10531_OddHappeningsAtDragonValley/`: Namo
//! wants 200 kills in northern Dragon Valley from players of 81–84. F176:
//! the start button checks nothing; the port checks level and state. F204:
//! Java's list has the level-50 Headless Knight (20146) where the valley's
//! (23440) belongs; the port counts the valley's.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10531_OddHappeningsAtDragonValley";

const NAMO: i32 = 33973;
const MONSTERS: [i32; 12] = [
    23423, // Mesmer Dragon
    23424, // Gargoyle Dragon
    23425, // Black Dragon
    23426, // Emerald Dragon
    23427, // Sand Dragon
    23428, // Dragonblood Captain
    23429, // Dragonblood Minion
    23436, // Cave Servant Archer
    23437, // Cave Servant Warrior
    23438, // Metallic Cave Servant
    23439, // Iron Cave Servant
    23440, // Headless Knight
];
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;
const KILLS: i32 = 200;
const COUNT: &str = "KILLED_COUNT";
const SUBJUGATION: i32 = 553111;

pub struct Q10531OddHappeningsAtDragonValley;

impl QuestScript for Q10531OddHappeningsAtDragonValley {
    fn id(&self) -> i32 {
        10531
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10531_OddHappeningsAtDragonValley"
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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&level)).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33973-02.htm" | "33973-03.htm" | "33973-05.htm" => {}
            "33973-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33973-06.htm" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(651696104, 23435);
                ctx.exit_quest_type(QuestType::OneTime, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else if ctx.is_created() {
            Some("33973-01.htm")
        } else {
            ctx.is_cond(2).then_some("33973-05.htm")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(COUNT) + 1;
        ctx.set_var(COUNT, count.to_string());
        if count >= KILLS {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(SUBJUGATION, true, ctx.get_int(COUNT))]
    }
}
