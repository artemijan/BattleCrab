//! Light Within The Darkness (726) — port of
//! `dist/game/data/scripts/quests/Q00726_LightWithinTheDarkness/`: A
//! fortress's prison emptied for its warden, who forgives a kill for it, from
//! 85. F176 on the start button, which also asks for the fortress now (F260).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NPCS: [i32; 21] = [
    35666, 35698, 35735, 35767, 35804, 35835, 35867, 35904, 35936, 35974, 36011, 36043, 36081,
    36118, 36149, 36181, 36219, 36257, 36294, 36326, 36364,
];
const KNIGHT_EPALUETTE: i32 = 9912;
const MIN_LEVEL: i32 = 85;

pub struct Q00726LightWithinTheDarkness;

impl QuestScript for Q00726LightWithinTheDarkness {
    fn id(&self) -> i32 {
        726
    }

    fn name(&self) -> &'static str {
        "Q00726_LightWithinTheDarkness"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00726_LightWithinTheDarkness"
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
        } else if !crate::scripts::fortress_services::owns_fort_of_npc(ctx) {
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
            "Warden-03.html" | "Warden-04.html" => {}
            "Warden-02.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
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
            (_, 1) if ctx.is_started() => "Warden-03.html",
            (_, _) if ctx.is_started() => {
                ctx.forgive_pk_kills(1);
                ctx.give_items(KNIGHT_EPALUETTE, 200);
                ctx.exit_quest(true, false);
                "Warden-05.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
