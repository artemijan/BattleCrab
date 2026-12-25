//! Relic Exploration (183) — port of
//! `dist/game/data/scripts/quests/Q00183_RelicExploration/`: Kusto sends the
//! player to Lorain at Cruma Tower and on to Nikola, whose reward page
//! offers the choice of 184 or 185 (see
//! [`nikola_contract`](crate::scripts::quests::nikola_contract), F175).
//!
//! F176: Kusto's start button checks only that the quest is new; the port
//! also checks the level his page checks. Round 22: every page answers at
//! its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::{
    quests::q00184_art_of_persuasion as q184, quests::q00185_nikolas_cooperation as q185,
};

pub const QUEST_NAME: &str = "Q00183_RelicExploration";

const HEAD_BLACKSMITH_KUSTO: i32 = 30512;
const MAESTRO_NIKOLA: i32 = 30621;
const RESEARCHER_LORAIN: i32 = 30673;

const MIN_LEVEL: i32 = 40;
const MAX_LEVEL_FOR_EXP_SP: i32 = 46;

pub struct Q00183RelicExploration;

impl QuestScript for Q00183RelicExploration {
    fn id(&self) -> i32 {
        183
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00183_RelicExploration"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HEAD_BLACKSMITH_KUSTO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HEAD_BLACKSMITH_KUSTO, RESEARCHER_LORAIN, MAESTRO_NIKOLA]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here, and the two choices are Nikola's.
        let own = if event == "Contract" || event == "Consideration" {
            ctx.npc_id == MAESTRO_NIKOLA
        } else {
            event.starts_with(&ctx.npc_id.to_string())
        };
        if !ctx.has_qs() || !own {
            return None;
        }
        let memo = ctx.memo_state();
        match event {
            "30512-04.htm" if ctx.is_created() && ctx.player_level() >= MIN_LEVEL => {
                ctx.start_quest();
                ctx.set_memo_state(1);
                Some(event.to_string())
            }
            "30512-02.htm" => Some(event.to_string()),
            "30621-02.html" if memo == 2 && ctx.is_started() => {
                ctx.give_adena(18100, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(60000, 3000);
                }
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            "30673-02.html" | "30673-03.html" if memo == 1 => Some(event.to_string()),
            "30673-04.html" if memo == 1 => {
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
                Some(event.to_string())
            }
            "Contract" | "Consideration" if ctx.is_completed() => {
                let contract = if event == "Contract" {
                    q184::CONTRACT
                } else {
                    q185::CONTRACT
                };
                if !contract.offered(ctx) {
                    return None;
                }
                let page = if ctx.player_level() >= MIN_LEVEL {
                    "30621-03.htm"
                } else {
                    "30621-03a.htm"
                };
                ctx.with_other_quest(contract.name, |c| {
                    c.ensure_qs();
                    c.get_htm(page)
                })
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let memo = ctx.memo_state();
        let page = if ctx.is_created() {
            (ctx.npc_id == HEAD_BLACKSMITH_KUSTO).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "30512-01.htm"
                } else {
                    "30512-03.html"
                }
            })
        } else if ctx.is_started() {
            match ctx.npc_id {
                HEAD_BLACKSMITH_KUSTO => Some("30512-05.html"),
                MAESTRO_NIKOLA => (memo == 2).then_some("30621-01.html"),
                _ => match memo {
                    1 => Some("30673-01.html"),
                    2 => Some("30673-05.html"),
                    _ => None,
                },
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
