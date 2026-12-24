//! The logic of 10421 Assassination of the Varka Silenos Commander and
//! 10426 Assassination of the Ketra Orc Commander, which differ only in
//! their data.
//!
//! The NPC sends a non-Ertheia of one class group, who has finished the
//! camp's supporters quest, after the commander, and pays fifteen of the
//! attribute stone of the player's choice.
//!
//! The pages are named `<npc id>-<page>`.

use super::q10421_assassination_of_the_varka_silenos_commander::reward_stone;
use super::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MIN_LEVEL: i32 = 76;

/// What differs between the two quests.
pub(super) struct CommanderAssassination {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    /// The commander to kill.
    pub commander: i32,
    /// The category the player's class must be in.
    pub class_group: &'static str,
    /// The level cap of the start and of the exp; the Varka quest has none.
    pub max_level: Option<i32>,
    /// The name of the quest that must be finished first.
    pub previous: &'static str,
}

impl CommanderAssassination {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }

    /// Whether the player's level is outside the quest's.
    fn wrong_level(&self, ctx: &QuestCtx) -> bool {
        match self.max_level {
            Some(max) => ctx.cond_level(MIN_LEVEL, max, "").is_some(),
            None => ctx.player_level() < MIN_LEVEL,
        }
    }
}

impl QuestScript for CommanderAssassination {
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
    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.commander)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some(self.page("08.html"));
        }
        let refused = !ctx.is_in_category(self.class_group)
            || self.wrong_level(ctx)
            || !ctx.other_quest_completed(self.previous);
        refused.then(|| self.page("09.htm"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page("")) {
            Some("02.htm" | "03.htm") => {}
            Some("04.htm") => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => {
                let stone = reward_stone(event)?;
                if !ctx.is_started() || !ctx.is_cond(2) {
                    return None;
                }
                ctx.exit_quest(false, true);
                ctx.give_items(stone, 15);
                ctx.give_story_quest_reward();
                if !self.wrong_level(ctx) {
                    ctx.add_exp_and_sp(327446943, 1839);
                }
                return Some(self.page("07.html"));
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            self.page("01.htm")
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                self.page("05.html")
            } else {
                self.page("06.html")
            }
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
