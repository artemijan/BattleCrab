use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const NAMO: i32 = 33973;
const STONES: [i32; 6] = [9546, 9547, 9548, 9549, 9550, 9551];
const ERTHEIA: i32 = 6;
const KILLS: i32 = 200;

const TALK: &[TalkPage] = &[
    (ANY, Created, "33973-01.htm"),
    (ANY, At(1), "33973-05.html"),
    (ANY, Started, "33973-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub(super) struct ErtheiaDragonValleyHunt {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub monsters: &'static [i32],
    pub min_level: i32,
    pub max_level: i32,
    pub no_ertheia_page: &'static str,
    pub no_level_page: &'static str,
    /// The quest to finish first and the page shown without it; checked after
    /// race and level.
    pub previous: Option<(&'static str, &'static str)>,
    pub count_var: &'static str,
    /// `NpcString` id of the kill counter in the quest log.
    pub subjugation: i32,
    /// The SP of the reward; the experience is the same number.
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
        let is_10800 = self.id == 10800;
        if !ctx.has_qs() {
            return is_10800.then(|| ctx.no_quest_html());
        }
        match event {
            "33973-02.htm" | "33973-03.htm" | "33973-07.html" => {}
            "33973-04.htm" => {
                if !ctx.is_created() {
                    return is_10800.then(|| event.to_string());
                }
                if self.start_condition_html(ctx).is_some() {
                    return None;
                }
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
                ctx.add_exp_and_sp(543_080_087, self.sp);
                return Some("33973-08.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::count_kill_at(ctx, 1, self.count_var, KILLS);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, (self.subjugation, true), self.count_var)
    }
}
