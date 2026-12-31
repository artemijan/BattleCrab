//! Nikola's Heart (187) — port of
//! `dist/game/data/scripts/quests/Q00187_NikolasHeart/`: after 185, Lorain's
//! certificate buys a metallograph for Nikola, who sends the player to Kusto.
//!
//! F176: Lorain's start button checks only that the quest is new; the port
//! checks what her offer checks (185 done, the certificate, the level).
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00187_NikolasHeart";

const HEAD_BLACKSMITH_KUSTO: i32 = 30512;
const MAESTRO_NIKOLA: i32 = 30621;
const RESEARCHER_LORAIN: i32 = 30673;
const LORAINES_CERTIFICATE: i32 = 10362;
const METALLOGRAPH: i32 = 10368;

const MIN_LEVEL: i32 = 41;
const MAX_LEVEL_FOR_EXP_SP: i32 = 47;

pub struct Q00187NikolasHeart;

fn offered(ctx: &QuestCtx) -> bool {
    ctx.other_quest_completed(crate::scripts::quests::q00185_nikolas_cooperation::QUEST_NAME)
        && ctx.quest_items_count(LORAINES_CERTIFICATE) > 0
}

impl QuestScript for Q00187NikolasHeart {
    fn id(&self) -> i32 {
        187
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00187_NikolasHeart"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RESEARCHER_LORAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HEAD_BLACKSMITH_KUSTO, RESEARCHER_LORAIN, MAESTRO_NIKOLA]
    }
    fn quest_items(&self) -> &[i32] {
        &[METALLOGRAPH]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let memo = ctx.memo_state();
        match event {
            "30673-03.htm"
                if ctx.is_created() && offered(ctx) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.start_quest();
                ctx.set_memo_state(1);
                ctx.give_items(METALLOGRAPH, 1);
                ctx.take_items(LORAINES_CERTIFICATE, -1);
            }
            "30512-02.html" if memo == 2 => {}
            "30512-03.html" if memo == 2 => {
                ctx.give_adena(93383, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(285_935, 18711);
                }
                ctx.exit_quest(false, true);
            }
            "30621-02.html" if memo == 1 => {}
            "30621-03.html" if memo == 1 => {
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
            (ctx.npc_id == RESEARCHER_LORAIN && offered(ctx)).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "30673-01.htm"
                } else {
                    "30673-02.htm"
                }
            })
        } else if ctx.is_started() {
            match ctx.npc_id {
                RESEARCHER_LORAIN => (memo >= 1).then_some("30673-04.html"),
                HEAD_BLACKSMITH_KUSTO => (memo == 2).then_some("30512-01.html"),
                _ => match memo {
                    1 => Some("30621-01.html"),
                    2 => Some("30621-04.html"),
                    _ => None,
                },
            }
        } else if ctx.npc_id == RESEARCHER_LORAIN {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
