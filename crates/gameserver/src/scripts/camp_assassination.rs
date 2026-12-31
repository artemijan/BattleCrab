//! The logic of the four attribute stone assassinations, which differ only in
//! their data: the Varka Silenos Commander (10421) and Chief (10422), the Ketra
//! Orc Commander (10426) and Chief (10427).
//!
//! The npc sends a non-Ertheia of one class group, who has finished the camp's
//! quest before this one, after the target, and pays fifteen of the attribute
//! stone of the player's choice. When a chief falls, Kampf, Sakum's clone,
//! shows up for a minute.
//!
//! The pages are named `<npc id>-<page>`.

use super::embryo_supporters::{talk, wrong_level};
use super::quest_kinds::kills;
use super::quests::q10421_assassination_of_the_varka_silenos_commander::reward_stone;
use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KAMPF: i32 = 27516;

/// What differs between the four quests.
pub(super) struct CampAssassination {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    /// The commander or chief to kill.
    pub target: i32,
    /// Where Kampf shows up as the target falls.
    pub kampf_at: Option<(i32, i32, i32, i32)>,
    /// The pages of the story, and the one that accepts it.
    pub story: [&'static str; 2],
    pub accept: &'static str,
    /// What the npc says once all is done.
    pub finished: &'static str,
    pub reward_exp: i64,
    /// The category the player's class must be in.
    pub class_group: &'static str,
    /// The level cap of the start and of the exp; the Varka
    /// commander's has none.
    pub max_level: Option<i32>,
    /// The name of the quest that must be finished first.
    pub previous: &'static str,
}

impl CampAssassination {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }

    fn wrong_level(&self, ctx: &QuestCtx) -> bool {
        wrong_level(ctx, self.max_level)
    }
}

impl QuestScript for CampAssassination {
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
        std::slice::from_ref(&self.target)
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
            Some(page) if self.story.contains(&page) => {}
            Some(page) if page == self.accept => {
                ctx.accept_quest()?;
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
                    ctx.add_exp_and_sp(self.reward_exp, 1839);
                }
                return Some(self.page("07.html"));
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.page(self.finished));
        }
        talk(ctx, self.npc)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_started() {
            return;
        }
        kills::advance(ctx, 1);
        if ctx.is_cond(2)
            && let Some(at) = self.kampf_at
        {
            ctx.add_spawn(KAMPF, at, true, 60_000, 0);
        }
    }
}
