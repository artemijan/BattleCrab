//! The three soul bottle quests: Bottle of Istina's Soul (10703), Bottle of
//! Octavis' Soul (10704) and Bottle of Tauti's Soul (10705), ports of
//! `dist/game/data/scripts/quests/Q1070N_BottleOf*Soul/`.
//!
//! For a bottle, an NPC gives the boss's own quest once more: that quest,
//! finished, goes back to not taken. They differ in the NPC, the bottle,
//! the level, the boss's quest, and whether that quest is marked as given
//! back.
//!
//! The pages are named `<npc id>-<page>`.
//!
//! Each quest file holds its `BottleOfSoul` as `QUEST`; the logic is here
//! once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::quest::state;

/// What one of the three differs from the others in.
pub(in crate::scripts) struct BottleOfSoul {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    pub bottle: i32,
    pub min_level: i32,
    /// The name of the boss's quest: it must be finished, and is the one
    /// given once more.
    pub boss_quest: &'static str,
    /// Whether the boss's quest gets memo state 1 when given once more, by
    /// which it then pays a bottle alone.
    pub marks_boss_quest: bool,
}

impl BottleOfSoul {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }
}

impl QuestScript for BottleOfSoul {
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
        std::slice::from_ref(&self.npc)
    }
    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.npc)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < self.min_level || !ctx.other_quest_completed(self.boss_quest))
            .then(|| self.page("00.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page(""))? {
            "02.html" | "03.html" | "04.html" => {}
            "05.html" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.quest_items_count(self.bottle) == 0
                {
                    return None;
                }
                ctx.start_quest();
            }
            "06.html" => {
                // Java answers the no-quest page for any refusal here.
                if !ctx.is_cond(1)
                    || !ctx.other_quest_completed(self.boss_quest)
                    || !ctx.take_items(self.bottle, 1)
                {
                    return Some(ctx.no_quest_html());
                }
                ctx.with_other_quest(self.boss_quest, |boss| {
                    boss.set_state(state::CREATED);
                    if self.marks_boss_quest {
                        boss.set_memo_state(1);
                    }
                });
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_cond(1) {
            return Some(self.page("05.html"));
        }
        Some(
            if ctx.is_created() && ctx.quest_items_count(self.bottle) > 0 {
                self.page("01.html")
            } else {
                ctx.no_quest_html()
            },
        )
    }
}
