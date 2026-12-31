use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::talk::givers_offer_or_completed;
use commons::number::ToNumber;

pub(in crate::scripts) const HIERARCH: i32 = 31517;

pub(in crate::scripts) struct HierarchAltarRound {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The Hierarch, then the altars.
    pub talk_npcs: &'static [i32],
    /// The altars in the order they are visited; altar `i` takes the quest
    /// from cond `i + 1` to `i + 2`.
    pub altars: &'static [i32],
    pub item: i32,
    pub min_level: i32,
    pub previous: &'static str,
    pub reward_exp: i64,
    pub reward_sp: i64,
}

impl HierarchAltarRound {
    /// The altar's place in the round, from 1.
    fn altar_step(&self, npc_id: i32) -> Option<i32> {
        self.altars
            .iter()
            .position(|&a| a == npc_id)
            .map(|i| i.to_i32() + 1)
    }

    fn altar_count(&self) -> i32 {
        self.altars.len().to_i32()
    }
}

impl QuestScript for HierarchAltarRound {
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
        &[HIERARCH]
    }
    fn talk_npcs(&self) -> &[i32] {
        self.talk_npcs
    }
    fn quest_items(&self) -> &[i32] {
        std::slice::from_ref(&self.item)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < self.min_level {
            return Some("31517-07.html".to_string());
        }
        (!ctx.other_quest_completed(self.previous)).then(String::new)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(event.to_string());
        }
        if event == "31517-03.htm" {
            if ctx.accept_quest()? {
                ctx.give_items(self.item, i64::from(self.altar_count()));
            }
            return Some(event.to_string());
        }
        let Some(step) = self.altar_step(ctx.npc_id) else {
            return Some(event.to_string());
        };
        if event != format!("{}-02.htm", ctx.npc_id) {
            return Some(event.to_string());
        }
        if !ctx.is_started() || !ctx.is_cond(step) {
            return Some(event.to_string());
        }
        if ctx.quest_items_count(self.item) == 0 {
            return Some(format!("{}-03.html", ctx.npc_id));
        }
        ctx.set_memo_state(step);
        ctx.set_cond(step + 1, false);
        ctx.take_items(self.item, 1);
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(answer) = givers_offer_or_completed(ctx, HIERARCH, "31517-01.html") {
            return Some(answer);
        }
        let npc = ctx.npc_id;
        let cond = ctx.cond();
        let page = if npc == HIERARCH {
            if (1..=self.altar_count()).contains(&cond) {
                if ctx.quest_items_count(self.item) > 0 {
                    Some("31517-04.html".to_string())
                } else {
                    ctx.exit_quest(true, true);
                    Some("31517-06.html".to_string())
                }
            } else if cond == self.altar_count() + 1 {
                ctx.add_exp_and_sp(self.reward_exp, self.reward_sp);
                ctx.exit_quest(false, true);
                Some("31517-05.html".to_string())
            } else {
                None
            }
        } else {
            let step = self.altar_step(npc)?;
            if cond == step {
                Some(format!("{npc}-01.html"))
            } else if ctx.memo_state() == step {
                Some(format!("{npc}-04.html"))
            } else {
                None
            }
        };
        Some(page.unwrap_or_else(|| ctx.no_quest_html()))
    }
}
