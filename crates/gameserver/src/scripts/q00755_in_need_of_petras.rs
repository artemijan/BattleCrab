//! In Need of Petras (755) — port of
//! `dist/game/data/scripts/quests/Q00755_InNeedOfPetras/`: fifty Petras a day
//! for Aku. F176 on the start button. F227: it could be done once and never
//! again, Aku's minions did not take the Petras though he says they do, and
//! the Petras beyond the fifty, which 782 pays in, were taken too, as they were
//! on giving up.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const AKU: i32 = 33671;
const AKUS_MINION: i32 = 33677;
const MONSTERS: [i32; 16] = [
    23213, 23214, 23227, 23228, // Beggar Zofan
    23215, 23216, 23229, 23230, // Zofan
    23217, 23218, 23231, 23232, // Young Zofan
    23219, 23233, 23234, 23237, // Engineer Zofan
];
const AKUS_SUPPLY_BOX: i32 = 35550;
const ENERGY_OF_DESTRUCTION: i32 = 35562;
const PETRA: i32 = 34959;
const PETRAS: i64 = 50;
const MIN_LEVEL: i32 = 97;

pub struct Q00755InNeedOfPetras;

impl QuestScript for Q00755InNeedOfPetras {
    fn id(&self) -> i32 {
        755
    }
    fn name(&self) -> &'static str {
        "Q00755_InNeedOfPetras"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00755_InNeedOfPetras"
    }
    fn start_npcs(&self) -> &[i32] {
        &[AKU]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[AKU, AKUS_MINION]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "sofa_aku_q0755_05.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "sofa_aku_q0755_03.html" => {}
            "sofa_aku_q0755_04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == AKU {
            if !ctx.is_now_available() {
                return Some("sofa_aku_q0755_06.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (AKU, _) if ctx.is_created() => "sofa_aku_q0755_01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (_, 2) if ctx.take_items(PETRA, PETRAS) => {
                ctx.add_exp_and_sp(570_676_680, 26_102_484);
                ctx.give_items(AKUS_SUPPLY_BOX, 1);
                ctx.give_items(ENERGY_OF_DESTRUCTION, 1);
                ctx.exit_quest_type(QuestType::Daily, true);
                "sofa_aku_q0755_08.html"
            }
            _ => "sofa_aku_q0755_07.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(1) && ctx.give_item_randomly(PETRA, 1, PETRAS, 0.75, true) {
            ctx.set_cond(2, false);
        }
    }
}
