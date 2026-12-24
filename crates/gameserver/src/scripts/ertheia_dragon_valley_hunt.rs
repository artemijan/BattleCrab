//! The logic of Namo's two Dragon Valley hunts for Ertheia, Strange Things
//! Afoot in the Valley (10799) and Reconnaissance at Dragon Valley (10800):
//! 200 kills in one half of the valley, for 30 of a stone of the player's
//! choice.
//!
//! Each quest is a `const` of [`ErtheiaDragonValleyHunt`] in its own file.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const NAMO: i32 = 33973;
/// The stones `33973-07.html` offers.
const STONES: [i32; 6] = [9546, 9547, 9548, 9549, 9550, 9551];
const ERTHEIA: i32 = 6;
const KILLS: i32 = 200;

/// What differs between the northern hunt and the southern one.
pub(super) struct ErtheiaDragonValleyHunt {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The monsters of this half of the valley.
    pub monsters: &'static [i32],
    pub min_level: i32,
    pub max_level: i32,
    /// The page for the other races.
    pub no_ertheia_page: &'static str,
    /// The page for a player outside the levels.
    pub no_level_page: &'static str,
    /// The quest that must be completed first, and the page for a player
    /// who has not; checked after race and level.
    pub previous: Option<(&'static str, &'static str)>,
    /// The quest variable that counts the kills.
    pub count_var: &'static str,
    /// The NpcString of the kill counter in the quest log.
    pub subjugation: i32,
    /// The SP of the reward; the experience is the same.
    pub sp: i64,
}

impl QuestScript for ErtheiaDragonValleyHunt {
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
        if ctx.player_race() != ERTHEIA {
            return Some(self.no_ertheia_page.to_string());
        }
        let level = ctx.player_level();
        if !(self.min_level..=self.max_level).contains(&level) {
            return Some(self.no_level_page.to_string());
        }
        let (quest, page) = self.previous?;
        (!ctx.other_quest_completed(quest)).then(|| page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // 10800's Java answers an event without a quest state with the
        // no-quest page; 10799's with nothing.
        let is_10800 = self.id == 10800;
        if !ctx.has_qs() {
            return is_10800.then(|| ctx.no_quest_html());
        }
        match event {
            "33973-02.htm" | "33973-03.htm" | "33973-07.html" => {}
            "33973-04.htm" => {
                // 10800's Java `startQuest` does nothing past CREATED and the
                // page still shows; a failed offer is refused (J, fixed: Java
                // starts).
                if !ctx.is_created() {
                    return is_10800.then(|| event.to_string());
                }
                if self.start_condition_html(ctx).is_some() {
                    return None;
                }
                // 10799's Java case starts the quest and returns null, so no
                // page shows (F204, J, fixed: the page is shown, as 10800's).
                ctx.start_quest();
            }
            _ => {
                let stone = event
                    .strip_prefix("giveReward_")?
                    .parse::<i32>()
                    .ok()
                    .filter(|id| STONES.contains(id))?;
                if !ctx.is_started() || !ctx.is_cond(2) || ctx.player_level() < self.min_level {
                    return None;
                }
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.give_items(stone, 30);
                ctx.add_exp_and_sp(543080087, self.sp);
                return Some("33973-08.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else if ctx.is_created() {
            "33973-01.htm"
        } else if ctx.is_cond(1) {
            "33973-05.html"
        } else {
            "33973-06.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(self.count_var) + 1;
        ctx.set_var(self.count_var, count.to_string());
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
        let count = ctx.get_int(self.count_var);
        if count > 0 {
            vec![(self.subjugation, true, count)]
        } else {
            Vec::new()
        }
    }
}
