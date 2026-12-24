//! The Annihilated Plains - 1 (10442) — port of
//! `dist/game/data/scripts/quests/Q10442_TheAnnihilatedPlains1/`: Mathias'
//! word carried to Tuska in the Raiders' land, once, from 99. F176 on the
//! start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MATHIAS: i32 = 31340;
const TUSKA: i32 = 33839;
const MIN_LEVEL: i32 = 99;

pub struct Q10442TheAnnihilatedPlains1;

impl QuestScript for Q10442TheAnnihilatedPlains1 {
    fn id(&self) -> i32 {
        10442
    }

    fn name(&self) -> &'static str {
        "Q10442_TheAnnihilatedPlains1"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10442_TheAnnihilatedPlains1"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS, TUSKA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31340-06.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31340-02.htm" | "31340-03.htm" => {}
            "31340-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33839-02.html" if ctx.is_cond(1) => {
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(15_436_575, 3_704);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == MATHIAS {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (MATHIAS, _) if ctx.is_created() => "31340-01.htm",
            (MATHIAS, 1) if ctx.is_started() => "31340-05.html",
            (TUSKA, 1) if ctx.is_started() => "33839-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
