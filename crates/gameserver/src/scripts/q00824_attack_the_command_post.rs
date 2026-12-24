//! Attack The Command Post (824) — port of
//! `dist/game/data/scripts/quests/Q00824_AttackTheCommandPost/`: Burnstein's
//! death for Devianne, paid by Elikia, daily, from 100. F176 on the start
//! button. F237: the reward button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const DEVIANNE: i32 = 34089;
const ELIKIA: i32 = 34057;
const BURNSTEIN: i32 = 26136;
const ADEN_VANGUARD_SUPPLY_BOX: i32 = 46283;
const MIN_LEVEL: i32 = 100;

pub struct Q00824AttackTheCommandPost;

impl QuestScript for Q00824AttackTheCommandPost {
    fn id(&self) -> i32 {
        824
    }

    fn name(&self) -> &'static str {
        "Q00824_AttackTheCommandPost"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00824_AttackTheCommandPost"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DEVIANNE, ELIKIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[BURNSTEIN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34089-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34089-02.htm" | "34089-03.htm" => {}
            "34089-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34057-07.html" if ctx.is_cond(2) => {
                ctx.give_items(ADEN_VANGUARD_SUPPLY_BOX, 1);
                ctx.add_exp_and_sp(3954960000, 9491880);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (DEVIANNE, _) if ctx.is_created() => "34089-01.htm",
            (DEVIANNE, 1) if ctx.is_started() => "34089-05.html",
            (ELIKIA, 2) if ctx.is_started() => "34057-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
