//! Extreme Challenge: Primal Mother Resurrected (150) — port of
//! `dist/game/data/scripts/quests/Q00150_ExtremeChallengePrimalMotherResurrected/`:
//! the extreme Istina for Rumiese, and her soul in a bottle. F176 on the start
//! button. F229: only the killer's party was counted.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00150_ExtremeChallengePrimalMotherResurrected";

const RUMIESE: i32 = 33293;
const ISTINA: i32 = 29196;
const SHILENS_MARK: i32 = 17589;
const BOTTLE_OF_ISTINAS_SOUL: i32 = 34883;
const MIN_LEVEL: i32 = 97;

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33293-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33293-02.htm" | "33293-03.htm" => {}
            "33293-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
        ctx.ensure_qs();
        let page = match ctx.cond() {
            _ if ctx.is_created() => "33293-01.htm",
            _ if ctx.is_completed() => "Complete.html",
            2 => "33293-06.html",
            _ => "33293-05.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, true) {
            ctx.retarget(member);
            if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
                ctx.give_items(SHILENS_MARK, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
