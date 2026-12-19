//! Blade Under Foot (512) — port of
//! `dist/game/data/scripts/quests/Q00512_BladeUnderFoot/`: The wardens of the
//! castles buy the marks of their dungeons' monsters, from 90, for the clan
//! that holds the castle. F176 on the start button, which also asks for the
//! castle now (F237).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NPCS: [i32; 9] = [
    36403, 36404, 36405, 36406, 36407, 36408, 36409, 36410, 36411,
];
const MARK: i32 = 9798;
const KNIGHT_EPALUETTE: i32 = 9912;
const MIN_LEVEL: i32 = 90;

/// `npc.getCastle()`: the wardens stand in castle order, Gludio first.
fn holds_castle(ctx: &QuestCtx) -> bool {
    crate::game_loop::manor::castle_owner_clan_id(ctx.world, ctx.npc_id - 36402)
        .is_some_and(|clan| ctx.is_owning_clan(clan))
}
pub struct Q00512BladeUnderFoot;

impl QuestScript for Q00512BladeUnderFoot {
    fn id(&self) -> i32 {
        512
    }

    fn name(&self) -> &'static str {
        "Q00512_BladeUnderFoot"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00512_BladeUnderFoot"
    }

    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("Warden-00a.htm".to_string())
        } else if !holds_castle(ctx) {
            Some("Warden-00b.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "Warden-03.html" | "Warden-04.html" | "Warden-05.html" | "Warden-06.html"
            | "Warden-09.html" => {}
            "Warden-02.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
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
            (_, _) if ctx.is_started() && (ctx.quest_items_count(MARK) > 0) => {
                let marks = ctx.quest_items_count(MARK);
                ctx.take_items(MARK, marks);
                ctx.give_items(KNIGHT_EPALUETTE, marks * 2);
                "Warden-08.html"
            }
            (_, _) if ctx.is_started() => "Warden-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
