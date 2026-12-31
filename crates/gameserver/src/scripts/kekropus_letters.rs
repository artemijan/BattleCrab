//! The logic of the Kekropus' Letter quests from A Clue Completed (10393) to
//! The Dragon's Transition (10530): the letter sends the player to somebody
//! in a town, who gives a second scroll and sends them on to somebody at the
//! hunting ground, who gives the reward. The letter part is [`Letter`]'s.
//!
//! Each quest file holds its [`KekropusLetter`] as `QUEST`; the logic is
//! here once. The first letter (10390) runs differently and keeps its own.

use super::quests::letter_quest::Letter;
use super::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const INVISIBLE_NPC: i32 = 19543;

/// On sight of the hunting ground's npc: a player at `cond` reads on the screen
/// what a good place it is.
pub(super) fn welcome(ctx: &mut QuestCtx, cond: i32, good_hunting_zone: i32) {
    if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(cond) {
        ctx.send_screen_message_npc_string(good_hunting_zone, TOP_CENTER, 6000);
    }
}

/// What one letter differs from the others in.
pub(super) struct KekropusLetter {
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The fields Java's constructor sets; the quest's id is its `quest_id`.
    pub letter: Letter,
    /// Who the letter sends the player to, and who that one sends them on
    /// to. Their pages are `<npc id>-NN`.
    pub npcs: [i32; 2],
    /// The extension of each one's pages.
    pub ext: [&'static str; 2],
    /// The second one's page that pays: `02`, or `03` where a talk page
    /// comes before it.
    pub reward_page: &'static str,
    /// The letter's scroll, and the one the first NPC gives.
    pub scrolls: [i32; 2],
    /// Exp and SP, and the level from which they are paid.
    pub reward: (i64, i64),
    pub reward_level: i32,
    /// The screen message shown with the reward.
    pub farewell: i32,
    /// The one shown at the hunting ground, on the way to the second NPC.
    pub good_hunting_zone: i32,
}

impl QuestScript for KekropusLetter {
    fn id(&self) -> i32 {
        self.letter.quest_id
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
        &self.npcs
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &self.scrolls
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        self.letter.start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let is = |who: usize, page: &str| {
            event == format!("{}-{page}.{}", self.npcs[who], self.ext[who])
        };
        if is(0, "03") && ctx.is_cond(2) {
            ctx.set_cond(3, true);
            ctx.give_items(self.scrolls[1], 1);
        } else if is(1, self.reward_page) {
            if !ctx.is_cond(3) {
                return None;
            }
            ctx.exit_quest(false, true);
            ctx.give_story_quest_reward();
            if ctx.player_level() >= self.reward_level {
                ctx.add_exp_and_sp(self.reward.0, self.reward.1);
            }
            ctx.send_screen_message_npc_string(self.farewell, TOP_CENTER, 6000);
        } else if !is(0, "02") && !is(1, "02") {
            return None;
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let who = usize::from(ctx.npc_id != self.npcs[0]);
        let page = match ctx.cond() {
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            2 if who == 0 => "01",
            3 if who == 0 => "04",
            3 => "01",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(format!("{}-{page}.{}", self.npcs[who], self.ext[who]))
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        welcome(ctx, 3, self.good_hunting_zone);
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        self.letter.on_tutorial_mark(ctx, mark_id);
    }
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        self.letter.on_player_bypass(ctx, command);
    }
    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        self.letter.on_level_changed(ctx, old_level, new_level);
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        self.letter.on_login(ctx);
    }
    fn on_quest_aborted(&self, ctx: &mut QuestCtx) {
        self.letter.on_quest_aborted(ctx);
    }
}
