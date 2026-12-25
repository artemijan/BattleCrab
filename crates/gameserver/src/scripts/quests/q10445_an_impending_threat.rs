//! An Impending Threat (10445) — port of
//! `dist/game/data/scripts/quests/Q10445_AnImpendingThreat/`: Mathias' letter
//! to Tuska and the patrol's badge to Bruener, once, from 97. F176 on the
//! start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MATHIAS: i32 = 31340;
const TUSKA: i32 = 33839;
const BRUENER: i32 = 33840;
const LETTER: i32 = 36681;
const BADGE: i32 = 36685;
const ELIXIR_LIFE: i32 = 30357;
const ELIXIR_MANA: i32 = 30358;
const SSR: i32 = 34609;
const BSSR: i32 = 34616;
const SOE: i32 = 37017;
const MIN_LEVEL: i32 = 97;

pub struct Q10445AnImpendingThreat;

impl QuestScript for Q10445AnImpendingThreat {
    fn id(&self) -> i32 {
        10445
    }

    fn name(&self) -> &'static str {
        "Q10445_AnImpendingThreat"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10445_AnImpendingThreat"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MATHIAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MATHIAS, TUSKA, BRUENER]
    }

    fn quest_items(&self) -> &[i32] {
        &[LETTER, BADGE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31340-06.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31340-02.htm" | "31340-03.htm" | "33839-02.html" => {}
            "31340-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(LETTER, 1);
                }
            }
            "33839-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.take_items(LETTER, 1);
                ctx.give_items(BADGE, 1);
            }
            "33840-02.html" if ctx.is_cond(2) => {
                ctx.give_items(ELIXIR_LIFE, 50);
                ctx.give_items(ELIXIR_MANA, 50);
                ctx.give_items(SSR, 10_000);
                ctx.give_items(BSSR, 10_000);
                ctx.give_items(SOE, 1);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(100_506_183, 241_212);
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
            (TUSKA, 2) if ctx.is_started() => "33839-04.html",
            (BRUENER, 2) if ctx.is_started() => "33840-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
