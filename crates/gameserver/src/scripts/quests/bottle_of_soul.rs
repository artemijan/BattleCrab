use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::quest::state;

pub(in crate::scripts) struct BottleOfSoul {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub npc: i32,
    pub bottle: i32,
    pub min_level: i32,
    /// Must be finished; it goes back to not taken.
    pub boss_quest: &'static str,
    /// Whether the reopened boss quest gets memo state 1, by which it then pays
    /// a bottle alone.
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
