//! Uncovering the Conspiracy (10532) — port of
//! `dist/game/data/scripts/quests/Q10532_UncoveringTheConspiracy/`: Namo
//! wants 200 kills in southern Dragon Valley from players of 81–84. F176:
//! the start button checks nothing; the port checks level and state. F204:
//! Java's list has the northern Emerald Dragon (23426) where its comment
//! names the Vampiric Drake (23433); the port counts the drake.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10532_UncoveringTheConspiracy";

const NAMO: i32 = 33973;
const MONSTERS: [i32; 8] = [
    23430, // Prey Drake
    23431, // Beast Drake
    23432, // Dust Drake
    23433, // Vampiric Drake
    23441, // Bloody Grave Warrior
    23442, // Dark Grave Warrior
    23443, // Dark Grave Wizard
    23444, // Dark Grave Knight
];
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;
const KILLS: i32 = 200;
const COUNT: &str = "KILLED_COUNT";
const SUBJUGATION: i32 = 553211;

pub struct Q10532UncoveringTheConspiracy;

impl QuestScript for Q10532UncoveringTheConspiracy {
    fn id(&self) -> i32 {
        10532
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10532_UncoveringTheConspiracy"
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
                ctx.add_exp_and_sp(651696104, 30466);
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
