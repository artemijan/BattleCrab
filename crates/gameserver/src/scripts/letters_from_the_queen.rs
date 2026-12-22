//! The logic of ten of Queen Navari's letters to the Ertheia, Letters from
//! the Queen: Windy Hill (10755), Orc Barracks (10760), Cruma Tower, Part 2
//! (10774), Sea of Spores (10779), Forsaken Plains (10782), Fields of
//! Massacre (10785), Swamp of Screams (10789), Forest of the Dead (10792),
//! Wall of Agros (10795) and Dragon Valley (10798).
//!
//! Every one is the same quest: the letter sends the player to somebody in
//! a town, who gives a second scroll and sends them on to somebody at the
//! hunting ground, who gives the reward. The letter part is [`Letter`]'s.
//! They differ in the letter, the two NPCs, the two scrolls, the reward,
//! and in what Java's `onAdvEvent` answers when it has nothing to do.
//!
//! Each quest file holds its `QueenLetter` as `QUEST`; the logic is here
//! once.

use super::letter_quest::Letter;
use super::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

/// What one letter differs from the others in.
pub(super) struct QueenLetter {
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The fields Java's constructor sets; the quest's id is its `quest_id`.
    pub letter: Letter,
    /// Who the letter sends the player to, and who that one sends them on
    /// to. Their pages are `<npc id>-NN.html`.
    pub npcs: [i32; 2],
    /// The letter's scroll, and the one the first NPC gives.
    pub scrolls: [i32; 2],
    /// The screen message shown with the second scroll, and for how many
    /// milliseconds, in the letters that have one.
    pub scroll_hint: Option<(i32, i32)>,
    pub reward_exp: i64,
    pub reward_sp: i64,
    /// The screen message shown with the reward.
    pub farewell: i32,
    pub answers: Answers,
}

/// Which events `onAdvEvent` answers with their own page when it does
/// nothing for them.
pub(super) enum Answers {
    /// Only the two `-02.html` pages; a `-03.html` step whose cond is not
    /// met gets no page.
    PagesOnly,
    /// The `-02.html` pages, and the `-03.html` steps even when their cond
    /// is not met.
    PagesAndSteps,
    /// Every event.
    Everything,
}

impl QuestScript for QueenLetter {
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
        let [first, second] = self.npcs;
        let is = |npc: i32, page: &str| event == format!("{npc}-{page}");
        if is(first, "03.html") && ctx.is_cond(2) {
            ctx.set_cond(3, true);
            ctx.give_items(self.scrolls[1], 1);
            if let Some((hint, time)) = self.scroll_hint {
                ctx.send_screen_message_npc_string(hint, TOP_CENTER, time);
            }
        } else if is(second, "03.html") && ctx.is_cond(3) {
            ctx.give_story_quest_reward();
            ctx.add_exp_and_sp(self.reward_exp, self.reward_sp);
            ctx.send_screen_message_npc_string(self.farewell, TOP_CENTER, 8000);
            ctx.exit_quest(false, true);
        } else {
            let page = is(first, "02.html") || is(second, "02.html");
            let step = is(first, "03.html") || is(second, "03.html");
            let answered = match self.answers {
                Answers::PagesOnly => page,
                Answers::PagesAndSteps => page || step,
                Answers::Everything => true,
            };
            if !answered {
                return None;
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let [first, second] = self.npcs;
        let mut html = ctx.no_quest_html();
        if ctx.has_qs() && ctx.is_started() {
            if ctx.npc_id == first {
                html = if ctx.is_cond(2) {
                    format!("{first}-01.html")
                } else {
                    format!("{first}-04.html")
                };
            } else if ctx.is_cond(3) {
                html = format!("{second}-01.html");
            }
        }
        Some(html)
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
