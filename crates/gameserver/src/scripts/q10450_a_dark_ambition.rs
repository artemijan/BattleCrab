//! A Dark Ambition (10450) — port of
//! `dist/game/data/scripts/quests/Q10450_ADarkAmbition/`: Mathias' worry over
//! the Noble Orcs told to Tuska, once, from 99. F176 on the start button.
//! F237: Tuska paid at a step the quest never reached.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MATHIAS: i32 = 31340;
const TUSKA: i32 = 33839;
const ELIXIR_LIFE: i32 = 30357;
const ELIXIR_MANA: i32 = 30358;
const SSR: i32 = 34609;
const BSSR: i32 = 34616;
const SOE: i32 = 37019;
const MIN_LEVEL: i32 = 99;

pub struct Q10450ADarkAmbition;

impl QuestScript for Q10450ADarkAmbition {
    fn id(&self) -> i32 {
        10450
    }

    fn name(&self) -> &'static str {
        "Q10450_ADarkAmbition"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10450_ADarkAmbition"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS, TUSKA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31340-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31340-02.htm" | "31340-03.htm" | "31340-04.htm" | "33839-02.html" => {}
            "31340-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33839-03.html" if ctx.is_cond(1) => {
                ctx.give_items(ELIXIR_LIFE, 50);
                ctx.give_items(ELIXIR_MANA, 50);
                ctx.give_items(SSR, 10_000);
                ctx.give_items(BSSR, 10_000);
                ctx.give_items(SOE, 1);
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
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (MATHIAS, _) if ctx.is_created() => "31340-01.htm",
            (MATHIAS, 1) if ctx.is_started() => "31340-06.html",
            (TUSKA, 1) if ctx.is_started() => "33839-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
