//! Lost Dream (190) — port of
//! `dist/game/data/scripts/quests/Q00190_LostDream/`: after 187, Kusto sends
//! the player to Juris, then Lorain and Nikola, and pays.
//!
//! F176: Kusto's start button checks only that the quest is new; the port
//! checks what his offer checks (187 done, the level).
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00190_LostDream";

const JURIS: i32 = 30113;
const HEAD_BLACKSMITH_KUSTO: i32 = 30512;
const MAESTRO_NIKOLA: i32 = 30621;
const RESEARCHER_LORAIN: i32 = 30673;

const MIN_LEVEL: i32 = 42;
const MAX_LEVEL_FOR_EXP_SP: i32 = 48;

pub struct Q00190LostDream;

fn offered(ctx: &QuestCtx) -> bool {
    ctx.other_quest_completed(crate::scripts::quests::q00187_nikolas_heart::QUEST_NAME)
}

impl QuestScript for Q00190LostDream {
    fn id(&self) -> i32 {
        190
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00190_LostDream"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HEAD_BLACKSMITH_KUSTO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            HEAD_BLACKSMITH_KUSTO,
            RESEARCHER_LORAIN,
            MAESTRO_NIKOLA,
            JURIS,
        ]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let memo = ctx.memo_state();
        match event {
            "30512-03.htm"
                if ctx.is_created() && offered(ctx) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.start_quest();
                ctx.set_memo_state(1);
            }
            "30512-06.html" if memo == 2 => {
                ctx.set_memo_state(3);
                ctx.set_cond(3, true);
            }
            "30113-02.html" if memo == 1 => {}
            "30113-03.html" if memo == 1 => {
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let memo = ctx.memo_state();
        let page = if ctx.is_created() {
            (ctx.npc_id == HEAD_BLACKSMITH_KUSTO && offered(ctx)).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "30512-01.htm"
                } else {
                    "30512-02.htm"
                }
            })
        } else if ctx.is_started() {
            match (ctx.npc_id, memo) {
                (HEAD_BLACKSMITH_KUSTO, 1) => Some("30512-04.html"),
                (HEAD_BLACKSMITH_KUSTO, 2) => Some("30512-05.html"),
                (HEAD_BLACKSMITH_KUSTO, 3 | 4) => Some("30512-07.html"),
                (HEAD_BLACKSMITH_KUSTO, 5) => {
                    ctx.give_adena(109_427, true);
                    if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                        ctx.add_exp_and_sp(309_467, 20614);
                    }
                    ctx.exit_quest(false, true);
                    Some("30512-08.html")
                }
                (JURIS, 1) => Some("30113-01.html"),
                (JURIS, 2) => Some("30113-04.html"),
                (MAESTRO_NIKOLA, 4) => {
                    ctx.set_memo_state(5);
                    ctx.set_cond(5, true);
                    Some("30621-01.html")
                }
                (MAESTRO_NIKOLA, 5) => Some("30621-02.html"),
                (RESEARCHER_LORAIN, 3) => {
                    ctx.set_memo_state(4);
                    ctx.set_cond(4, true);
                    Some("30673-01.html")
                }
                (RESEARCHER_LORAIN, 4) => Some("30673-02.html"),
                _ => None,
            }
        } else if ctx.npc_id == HEAD_BLACKSMITH_KUSTO {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
