//! Contract Completion (189) — port of
//! `dist/game/data/scripts/quests/Q00189_ContractCompletion/`: after 186,
//! Luka's scroll of decoding goes to Lorain, Shegfield and back, and Kusto
//! pays.
//!
//! F176: Luka's start button checks only that the quest is new; the port
//! checks what his offer checks (186 done, the level).
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00189_ContractCompletion";

const SHEGFIELD: i32 = 30068;
const HEAD_BLACKSMITH_KUSTO: i32 = 30512;
const RESEARCHER_LORAIN: i32 = 30673;
const BLUEPRINT_SELLER_LUKA: i32 = 31437;
const SCROLL_OF_DECODING: i32 = 10370;

const MIN_LEVEL: i32 = 42;
const MAX_LEVEL_FOR_EXP_SP: i32 = 48;

pub struct Q00189ContractCompletion;

fn offered(ctx: &QuestCtx) -> bool {
    ctx.other_quest_completed(crate::scripts::quests::q00186_contract_execution::QUEST_NAME)
}

impl QuestScript for Q00189ContractCompletion {
    fn id(&self) -> i32 {
        189
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00189_ContractCompletion"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BLUEPRINT_SELLER_LUKA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            BLUEPRINT_SELLER_LUKA,
            HEAD_BLACKSMITH_KUSTO,
            RESEARCHER_LORAIN,
            SHEGFIELD,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[SCROLL_OF_DECODING]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let memo = ctx.memo_state();
        match event {
            "31437-03.htm"
                if ctx.is_created() && offered(ctx) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.start_quest();
                ctx.set_memo_state(1);
                ctx.give_items(SCROLL_OF_DECODING, 1);
            }
            "30512-02.html" if memo == 4 => {
                ctx.give_adena(121_527, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(309_467, 20614);
                }
                ctx.exit_quest(false, true);
            }
            "30673-02.html" if memo == 1 => {
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
                ctx.take_items(SCROLL_OF_DECODING, -1);
            }
            "30068-02.html" if memo == 2 => {}
            "30068-03.html" if memo == 2 => {
                ctx.set_memo_state(3);
                ctx.set_cond(3, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == BLUEPRINT_SELLER_LUKA && offered(ctx)).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "31437-01.htm"
                } else {
                    "31437-02.htm"
                }
            })
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (BLUEPRINT_SELLER_LUKA, _) => (ctx.memo_state() >= 1).then_some("31437-04.html"),
                (HEAD_BLACKSMITH_KUSTO, _) => (ctx.memo_state() == 4).then_some("30512-01.html"),
                (RESEARCHER_LORAIN, 1) => Some("30673-01.html"),
                (RESEARCHER_LORAIN, 2) => Some("30673-03.html"),
                (RESEARCHER_LORAIN, 3) => {
                    ctx.set_memo_state(4);
                    ctx.set_cond(4, true);
                    Some("30673-04.html")
                }
                (RESEARCHER_LORAIN, 4) => Some("30673-05.html"),
                (SHEGFIELD, 2) => Some("30068-01.html"),
                (SHEGFIELD, 3) => Some("30068-04.html"),
                _ => None,
            }
        } else if ctx.npc_id == BLUEPRINT_SELLER_LUKA {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
