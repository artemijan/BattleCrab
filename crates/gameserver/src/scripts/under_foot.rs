use crate::game_loop::quests::{QuestCtx, QuestScript};

pub(super) const KNIGHT_EPALUETTE: i32 = 9912;

pub(super) struct UnderFoot {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub wardens: &'static [i32],
    pub mark: i32,
    pub min_level: i32,
    pub holds: fn(&QuestCtx) -> bool,
}

/// The wardens stand in castle order, Gludio first.
pub(super) fn holds_castle(ctx: &QuestCtx) -> bool {
    crate::game_loop::manor::castle_owner_clan_id(ctx.world, ctx.npc_id - 36402)
        .is_some_and(|clan| ctx.is_owning_clan(clan))
}

pub(super) fn warden_refusal(
    ctx: &QuestCtx,
    min_level: i32,
    holds: fn(&QuestCtx) -> bool,
) -> Option<String> {
    if ctx.player_level() < min_level {
        Some("Warden-00a.htm".to_string())
    } else if !holds(ctx) {
        Some("Warden-00b.htm".to_string())
    } else {
        None
    }
}

impl QuestScript for UnderFoot {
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
        self.wardens
    }

    fn talk_npcs(&self) -> &[i32] {
        self.wardens
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        warden_refusal(ctx, self.min_level, self.holds)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "Warden-03.html" | "Warden-04.html" | "Warden-05.html" | "Warden-06.html"
            | "Warden-09.html" => {}
            "Warden-02.htm" => {
                ctx.accept_quest()?;
            }
            "Warden-10.html" if ctx.is_started() => {
                ctx.exit_quest(true, false);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "Warden-01.htm",
            (_, _) if ctx.is_started() && (ctx.quest_items_count(self.mark) > 0) => {
                let marks = ctx.quest_items_count(self.mark);
                ctx.take_items(self.mark, marks);
                ctx.give_items(KNIGHT_EPALUETTE, marks * 2);
                "Warden-08.html"
            }
            (_, _) if ctx.is_started() => "Warden-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
