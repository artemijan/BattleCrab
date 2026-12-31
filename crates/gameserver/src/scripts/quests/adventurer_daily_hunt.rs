use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;
use data::model::quest::state;

pub(in crate::scripts) const ADVENTURER: i32 = 32327;

pub(in crate::scripts) fn on_event<Q: QuestScript + ?Sized>(
    quest: &Q,
    ctx: &mut QuestCtx,
    event: &str,
) -> Option<String> {
    if !ctx.has_qs() {
        return None;
    }
    match event {
        "32327-02.htm" | "32327-03.htm" => {}
        "32327-04.htm" => {
            if ctx.is_created() {
                if quest.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
        }
        _ => return None,
    }
    Some(event.to_string())
}

/// The experience and SP go only to a player still of `min_level`.
pub(in crate::scripts) fn pay(
    ctx: &mut QuestCtx,
    min_level: i32,
    adena: i64,
    (exp, sp): (i64, i64),
) {
    ctx.exit_quest_type(QuestType::Daily, true);
    ctx.give_adena(adena, true);
    if ctx.player_level() >= min_level {
        ctx.add_exp_and_sp(exp, sp);
    }
}

pub(in crate::scripts) struct AdventurerDailyHunt {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The Adventurer, then the one who pays.
    pub talk_npcs: [i32; 2],
    pub monsters: &'static [i32],
    pub item: i32,
    pub needed: i64,
    pub min_level: i32,
    pub max_level: i32,
    pub start_page: &'static str,
    pub hunting_page: &'static str,
    pub reward_page: &'static str,
    pub done_page: &'static str,
    pub reward_adena: i64,
    pub reward_exp: i64,
    pub reward_sp: i64,
}

impl QuestScript for AdventurerDailyHunt {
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
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.talk_npcs
    }
    fn kill_npcs(&self) -> &[i32] {
        self.monsters
    }
    fn quest_items(&self) -> &[i32] {
        std::slice::from_ref(&self.item)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(self.min_level, self.max_level, "")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        on_event(self, ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let adventurer = ctx.npc_id == ADVENTURER;
        let page = if ctx.is_created() {
            adventurer.then_some(self.start_page)
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                Some(if adventurer {
                    "32327-05.html"
                } else {
                    self.hunting_page
                })
            } else if adventurer {
                Some("32327-06.html")
            } else {
                let exp_sp = (self.reward_exp, self.reward_sp);
                pay(ctx, self.min_level, self.reward_adena, exp_sp);
                Some(self.reward_page)
            }
        } else if adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
            Some(self.start_page)
        } else if !adventurer && !ctx.is_now_available() {
            Some(self.done_page)
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::without_npc(ctx, |ctx| {
            kills::collect(ctx, 1, (self.item, self.needed, 0.4), true);
        });
    }
}
