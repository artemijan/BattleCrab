//! Vain Conclusion (191) — port of
//! `dist/game/data/scripts/quests/Q00191_VainConclusion/`: after 188,
//! Dorothy's repaired metallograph goes to Lorain, Shegfield and back, and
//! Kusto pays.
//!
//! F176: Dorothy's start button checks only that the quest is new; the port
//! checks what her offer checks (188 done, the level).
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00191_VainConclusion";

const SHEGFIELD: i32 = 30068;
const HEAD_BLACKSMITH_KUSTO: i32 = 30512;
const RESEARCHER_LORAIN: i32 = 30673;
const DOROTHY_LOCKSMITH: i32 = 30970;
const REPAIRED_METALLOGRAPH: i32 = 10371;

const MIN_LEVEL: i32 = 42;
const MAX_LEVEL_FOR_EXP_SP: i32 = 48;

pub struct Q00191VainConclusion;

fn offered(ctx: &QuestCtx) -> bool {
    ctx.other_quest_completed(crate::scripts::quests::q00188_seal_removal::QUEST_NAME)
}

impl QuestScript for Q00191VainConclusion {
    fn id(&self) -> i32 {
        191
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00191_VainConclusion"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DOROTHY_LOCKSMITH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            DOROTHY_LOCKSMITH,
            HEAD_BLACKSMITH_KUSTO,
            RESEARCHER_LORAIN,
            SHEGFIELD,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[REPAIRED_METALLOGRAPH]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let memo = ctx.memo_state();
        match event {
            "30970-03.htm" => {}
            "30970-04.htm"
                if ctx.is_created() && offered(ctx) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.start_quest();
                ctx.set_memo_state(1);
                ctx.give_items(REPAIRED_METALLOGRAPH, 1);
            }
            "30068-02.html" if memo == 2 => {}
            "30068-03.html" if memo == 2 => {
                ctx.set_memo_state(3);
                ctx.set_cond(3, true);
            }
            "30512-02.html" if memo == 4 => {
                ctx.give_adena(117_327, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(309_467, 20614);
                }
                ctx.exit_quest(false, true);
            }
            "30673-02.html" if memo == 1 => {
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
                ctx.take_items(REPAIRED_METALLOGRAPH, -1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == DOROTHY_LOCKSMITH && offered(ctx)).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "30970-01.htm"
                } else {
                    "30970-02.htm"
                }
            })
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (DOROTHY_LOCKSMITH, _) => (ctx.memo_state() >= 1).then_some("30970-05.html"),
                (SHEGFIELD, 2) => Some("30068-01.html"),
                (SHEGFIELD, 3) => Some("30068-04.html"),
                (HEAD_BLACKSMITH_KUSTO, _) => (ctx.memo_state() == 4).then_some("30512-01.html"),
                (RESEARCHER_LORAIN, 1) => Some("30673-01.html"),
                (RESEARCHER_LORAIN, 2) => Some("30673-03.html"),
                (RESEARCHER_LORAIN, 3) => {
                    ctx.set_memo_state(4);
                    ctx.set_cond(4, true);
                    Some("30673-04.html")
                }
                (RESEARCHER_LORAIN, 4) => Some("30673-05.html"),
                _ => None,
            }
        } else if ctx.npc_id == DOROTHY_LOCKSMITH {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
