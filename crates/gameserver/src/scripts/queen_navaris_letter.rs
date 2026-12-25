//! The logic of the two Queen Navari's Letters for 76–80, Varka Silenos
//! Barracks (10521) for Rippers and Ketra Orc Outpost (10525) for
//! Stratomancers: the letter sends the player to High Priest Gregory in
//! Goddard, who sends them on to somebody at the hunting ground. The letter
//! part is [`Letter`]'s.
//!
//! Each quest is a `const` of [`QueenNavarisLetter`] in its own file.

use super::quests::letter_quest::{Letter, Mark};
use super::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MIN_LEVEL: i32 = 76;
const YOU_HAVE_COMPLETED_ALL_OF_QUEEN_NAVARIS_LETTER: i32 = 1802678;

/// What differs between the Rippers' letter and the Stratomancers'.
pub(super) struct QueenNavarisLetter {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// `canShowTutorialMark`: the one class that gets this letter.
    pub class: i32,
    /// Gregory, and who he sends the player on to. Their pages are
    /// `<npc id>-NN`.
    pub npcs: [i32; 2],
    /// The letter's scroll to Goddard, and the one Gregory gives.
    pub scrolls: [i32; 2],
}

impl QueenNavarisLetter {
    /// The fields Java's constructor sets.
    fn letter(&self) -> Letter {
        Letter {
            quest_id: self.id,
            start_soe: self.scrolls[0],
            teleport: (147711, -52920, -2728),
            ertheia: true,
            start_sound: "Npcdialog1.serenia_quest_13",
            min_level: MIN_LEVEL,
            max_level: 80,
            mark: Mark::Class(self.class),
        }
    }
}

impl QuestScript for QueenNavarisLetter {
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
        &self.npcs
    }
    fn quest_items(&self) -> &[i32] {
        &self.scrolls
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
        let [gregory, second] = self.npcs;
        let is = |npc: i32, page: &str| event == format!("{npc}-{page}");
        if is(gregory, "02.htm") {
        } else if is(gregory, "03.htm") && ctx.is_cond(2) {
            ctx.set_cond(3, true);
            ctx.give_items(self.scrolls[1], 1);
        } else if is(second, "02.htm") && ctx.is_cond(3) {
            if ctx.player_level() < MIN_LEVEL {
                return Some(ctx.no_quest_level_reward_html());
            }
            ctx.add_exp_and_sp(1277640, 306);
            ctx.give_story_quest_reward();
            ctx.send_screen_message_npc_string(
                YOU_HAVE_COMPLETED_ALL_OF_QUEEN_NAVARIS_LETTER,
                TOP_CENTER,
                8000,
            );
            ctx.exit_quest(false, true);
        } else {
            return None;
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let [gregory, second] = self.npcs;
        let mut html = ctx.no_quest_html();
        if ctx.has_qs() && ctx.is_started() {
            if ctx.npc_id == gregory {
                html = if ctx.is_cond(2) {
                    format!("{gregory}-01.htm")
                } else {
                    format!("{gregory}-04.html")
                };
            } else if ctx.is_cond(3) {
                html = format!("{second}-01.html");
            }
        }
        Some(html)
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
