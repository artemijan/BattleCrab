//! The logic of 10422 Assassination of the Varka Silenos Chief and 10427
//! Assassination of the Ketra Orc Chief, which differ only in their data.
//!
//! The NPC sends a non-Ertheia of 76–80 of one class group, who has
//! finished the camp's commander quest, after the chief; Kampf, Sakum's
//! clone, shows up for a minute when the chief falls, and the pay is
//! fifteen of the attribute stone of the player's choice.
//!
//! The pages are named `<npc id>-<page>`.

use super::quests::q10421_assassination_of_the_varka_silenos_commander::reward_stone;
use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KAMPF: i32 = 27516;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;

/// What differs between the two quests.
pub(super) struct ChiefAssassination {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    /// The chief to kill.
    pub chief: i32,
    /// Where Kampf shows up.
    pub kampf_at: (i32, i32, i32, i32),
    /// The category the player's class must be in.
    pub class_group: &'static str,
    /// The name of the quest that must be finished first.
    pub previous: &'static str,
    pub reward_exp: i64,
}

impl ChiefAssassination {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }
}

impl QuestScript for ChiefAssassination {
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
        std::slice::from_ref(&self.chief)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some(self.page("08.html"));
        }
        let refused = !ctx.is_in_category(self.class_group)
            || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(self.previous);
        refused.then(|| self.page("09.htm"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page("")) {
            Some("02.htm" | "04.html") => {}
            Some("03.htm") => {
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
                if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_none() {
                    ctx.add_exp_and_sp(self.reward_exp, 1839);
                }
                return Some(self.page("07.html"));
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("05.html"),
                2 => Some("06.html"),
                _ => None,
            }
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), |page| self.page(page)))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
        if ctx.is_cond(2) {
            ctx.add_spawn(KAMPF, self.kampf_at, true, 60_000, 0);
        }
    }
}
