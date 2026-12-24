//! The logic shared by Kekropus' two boss quests after "Superion Appears":
//! "Queen Ramona, Controller of the Vessel" (10858) and "Own the Earth and
//! the Heavens" (10859).
//!
//! From 102, once: the boss dying moves a random party member at cond 1 and
//! within range to cond 2, and Kekropus pays with an item and experience.
//! The two differ in the boss, in the reward and in the quest id inside the
//! page names.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEKROPUS: i32 = 34222;
const MIN_LEVEL: i32 = 102;
const RANGE: i32 = 1500;

/// What differs between the two quests.
pub(super) struct KekropusBossQuest {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// What every page name starts with, up to the page's number.
    pub page_prefix: &'static str,
    pub boss: i32,
    pub reward_item: i32,
    pub exp: i64,
    pub sp: i64,
}

impl KekropusBossQuest {
    fn page(&self, suffix: &str) -> String {
        format!("{}{suffix}", self.page_prefix)
    }
}

impl QuestScript for KekropusBossQuest {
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
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.boss)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10856_SuperionAppears"))
            .then(|| self.page("02.htm"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        // The page's name without the quest's prefix.
        match event.strip_prefix(self.page_prefix) {
            Some("03.htm" | "04.htm") => {}
            Some("05.htm") => {
                // J, fixed: Java's case sets no page (null), here and on a
                // re-press; the page is shown, as for 10799.
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            Some("08.htm") if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest(false, true);
                ctx.give_items(self.reward_item, 1);
                ctx.add_exp_and_sp(self.exp, self.sp);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match ctx.cond() {
            _ if ctx.is_created() => self.page("01.htm"),
            1 if ctx.is_started() => self.page("06.htm"),
            2 if ctx.is_started() => self.page("07.htm"),
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        if ctx.check_if_in_range(ctx.player, RANGE, false) {
            ctx.set_cond(2, true);
        }
    }
}
