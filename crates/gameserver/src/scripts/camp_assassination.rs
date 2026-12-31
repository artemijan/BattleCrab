use super::embryo_supporters::{talk, wrong_level};
use super::quest_kinds::kills;
use super::quests::q10421_assassination_of_the_varka_silenos_commander::reward_stone;
use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KAMPF: i32 = 27516;

pub(super) struct CampAssassination {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub npc: i32,
    pub target: i32,
    pub kampf_at: Option<(i32, i32, i32, i32)>,
    /// The pages of the story, and the one that accepts it.
    pub story: [&'static str; 2],
    pub accept: &'static str,
    pub finished: &'static str,
    pub reward_exp: i64,
    pub class_group: &'static str,
    /// `None`: no level cap on the start or the exp.
    pub max_level: Option<i32>,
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
