//! Seal Removal (188) — port of
//! `dist/game/data/scripts/quests/Q00188_SealRemoval/`: Lorain's broken
//! metal pieces go to Nikola, then to Dorothy the locksmith.
//!
//! F176: Lorain's start button checks only that the quest is new; the port
//! checks what her offer checks.
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00188_SealRemoval";

const MAESTRO_NIKOLA: i32 = 30621;
const RESEARCHER_LORAIN: i32 = 30673;
const DOROTHY_LOCKSMITH: i32 = 30970;
const LORAINES_CERTIFICATE: i32 = 10362;
const BROKEN_METAL_PIECES: i32 = 10369;

const MIN_LEVEL: i32 = 41;
const MAX_LEVEL_FOR_EXP_SP: i32 = 47;

pub struct Q00188SealRemoval;

/// Lorain's offer, as Java's talk has it: no certificate in hand, and 184
/// done, or 185 done with neither 186 nor 187 ever taken.
fn offered(ctx: &mut QuestCtx) -> bool {
    if ctx.quest_items_count(LORAINES_CERTIFICATE) > 0 {
        return false;
    }
    let untaken =
        |ctx: &mut QuestCtx, name| !ctx.with_other_quest(name, |c| c.has_qs()).unwrap_or(false);
    ctx.other_quest_completed(crate::scripts::quests::q00184_art_of_persuasion::QUEST_NAME)
        || (ctx
            .other_quest_completed(crate::scripts::quests::q00185_nikolas_cooperation::QUEST_NAME)
            && untaken(
                ctx,
                crate::scripts::quests::q00186_contract_execution::QUEST_NAME,
            )
            && untaken(
                ctx,
                crate::scripts::quests::q00187_nikolas_heart::QUEST_NAME,
            ))
}

impl QuestScript for Q00188SealRemoval {
    fn id(&self) -> i32 {
        188
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00188_SealRemoval"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RESEARCHER_LORAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RESEARCHER_LORAIN, MAESTRO_NIKOLA, DOROTHY_LOCKSMITH]
    }
    fn quest_items(&self) -> &[i32] {
        &[BROKEN_METAL_PIECES]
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
                if ctx.is_created() && ctx.player_level() >= MIN_LEVEL && offered(ctx) =>
            {
                ctx.start_quest();
                ctx.set_memo_state(1);
                ctx.give_items(BROKEN_METAL_PIECES, 1);
            }
            "30621-02.html" if memo == 1 => {}
            "30621-03.html" if memo == 1 => {
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
            }
            "30621-04.html" | "30970-02.html" if memo == 2 => {}
            "30970-03.html" if memo == 2 => {
                ctx.give_adena(98583, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(285_935, 18711);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let memo = ctx.memo_state();
        let page = if ctx.is_created() {
            if ctx.npc_id == RESEARCHER_LORAIN && offered(ctx) {
                Some(if ctx.player_level() >= MIN_LEVEL {
                    "30673-01.htm"
                } else {
                    "30673-02.htm"
                })
            } else {
                None
            }
        } else if ctx.is_started() {
            match ctx.npc_id {
                RESEARCHER_LORAIN => Some("30673-04.html"),
                MAESTRO_NIKOLA => match memo {
                    1 => Some("30621-01.html"),
                    2 => Some("30621-05.html"),
                    _ => None,
                },
                _ => (memo == 2).then_some("30970-01.html"),
            }
        } else if ctx.npc_id == RESEARCHER_LORAIN {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
