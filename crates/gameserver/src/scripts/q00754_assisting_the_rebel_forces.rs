//! Assisting the Rebel Forces (754) — port of
//! `dist/game/data/scripts/quests/Q00754_AssistingTheRebelForces/`: fifteen
//! Kundas a day for Sizrak and a Mark of the Resistance, which the Temple of
//! Tauti asks for. F176 on the start button. F227: it could be done once and
//! never again, though the page says once a day.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const SIZRAK: i32 = 33669;
const COMMUNICATIONS_ASSISTANT: i32 = 33676;
const REBELS_SUPPLY_BOX: i32 = 35549;
const MARK_OF_THE_RESISTANCE: i32 = 34909;
const KUNDAS: [i32; 3] = [
    23224, // Kunda Guardian
    23225, // Kunda Berserker
    23226, // Kunda Executor
];
const OF_EACH: i32 = 5;
const MIN_LEVEL: i32 = 97;

pub struct Q00754AssistingTheRebelForces;

impl QuestScript for Q00754AssistingTheRebelForces {
    fn id(&self) -> i32 {
        754
    }
    fn name(&self) -> &'static str {
        "Q00754_AssistingTheRebelForces"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00754_AssistingTheRebelForces"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIZRAK, COMMUNICATIONS_ASSISTANT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KUNDAS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "sofa_sizraku_q0754_05.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "sofa_sizraku_q0754_03.html" => Some(event.to_string()),
            "quest_accpted.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some("sofa_sizraku_q0754_04.html".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == SIZRAK {
            if !ctx.is_now_available() {
                return Some("sofa_sizraku_q0754_06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (SIZRAK, _) if ctx.is_created() => "sofa_sizraku_q0754_01.htm",
            (_, 2) if ctx.is_started() => {
                ctx.add_exp_and_sp(570_676_680, 261_024_840);
                ctx.give_items(REBELS_SUPPLY_BOX, 1);
                ctx.give_items(MARK_OF_THE_RESISTANCE, 1);
                ctx.exit_quest_type(QuestType::Daily, true);
                "sofa_sizraku_q0754_08.html"
            }
            (SIZRAK, _) if ctx.is_started() => "sofa_sizraku_q0754_07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let kunda = ctx.npc_id.to_string();
        let killed = ctx.get_int(&kunda);
        if killed < OF_EACH {
            ctx.set_var(&kunda, (killed + 1).to_string());
        }
        ctx.send_npc_log_list();
        if KUNDAS
            .iter()
            .all(|id| ctx.get_int(&id.to_string()) >= OF_EACH)
        {
            ctx.set_cond(2, false);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        KUNDAS
            .iter()
            .map(|&id| (id, false, ctx.get_int(&id.to_string())))
            .collect()
    }
}
