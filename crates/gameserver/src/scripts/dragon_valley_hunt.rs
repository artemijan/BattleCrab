//! The logic of Namo's two Dragon Valley hunts, Odd Happenings at Dragon
//! Valley (10531) and Uncovering the Conspiracy (10532): 200 kills in one
//! half of the valley, from players of 81–84, for experience and SP.
//!
//! Each quest is a `const` of [`DragonValleyHunt`] in its own file.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::network::server_packets::quest_sounds;

const NAMO: i32 = 33973;
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;
const KILLS: i32 = 200;
const COUNT: &str = "KILLED_COUNT";

/// What differs between the northern hunt and the southern one.
pub(super) struct DragonValleyHunt {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The monsters of this half of the valley.
    pub monsters: &'static [i32],
    /// The NpcString of the kill counter in the quest log.
    pub subjugation: i32,
    /// The SP of the reward; the experience is the same.
    pub sp: i64,
}

impl QuestScript for DragonValleyHunt {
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
        &[NAMO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAMO]
    }
    fn kill_npcs(&self) -> &[i32] {
        self.monsters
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
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33973-06.htm" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(651696104, self.sp);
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
        vec![(self.subjugation, true, ctx.get_int(COUNT))]
    }
}
