//! Extreme Challenge: Primal Mother Resurrected (150) — port of
//! `dist/game/data/scripts/quests/Q00150_ExtremeChallengePrimalMotherResurrected/`:
//! the extreme Istina for Rumiese, and her soul in a bottle. F176 on the start
//! button. F229: only the killer's party was counted.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::istina::{self, RUMIESE, SHILENS_MARK};

pub const QUEST_NAME: &str = "Q00150_ExtremeChallengePrimalMotherResurrected";

const ISTINA: i32 = 29196;
const BOTTLE_OF_ISTINAS_SOUL: i32 = 34883;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "33293-00.htm")];

pub struct Q00150ExtremeChallengePrimalMotherResurrected;

impl QuestScript for Q00150ExtremeChallengePrimalMotherResurrected {
    fn id(&self) -> i32 {
        150
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00150_ExtremeChallengePrimalMotherResurrected"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ISTINA]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33293-02.htm" | "33293-03.htm" => {}
            "33293-04.htm" => {
                ctx.accept_quest()?;
            }
            "33293-07.html" if ctx.is_cond(2) && ctx.take_items(SHILENS_MARK, 1) => {
                ctx.give_items(BOTTLE_OF_ISTINAS_SOUL, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(istina::talk(ctx))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        istina::on_kill(ctx);
    }
}
