use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;

const AMER: i32 = 33092;
const FILAUR: i32 = 30535;
const EGG: i32 = 18997;
const PROOF_OF_FIDELITY: i32 = 19450;
const TEREDOR_EGG_FRAGMENT: i32 = 17735;
const FRAGMENTS: i64 = 20;
const MIN_LEVEL: i32 = 85;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30535-00.html")];

pub struct Q00460PreciousResearchMaterial;

impl Q00460PreciousResearchMaterial {
    fn ready(ctx: &mut QuestCtx) -> bool {
        ctx.is_cond(2) && ctx.quest_items_count(TEREDOR_EGG_FRAGMENT) >= FRAGMENTS
    }
}

impl QuestScript for Q00460PreciousResearchMaterial {
    fn id(&self) -> i32 {
        460
    }
    fn name(&self) -> &'static str {
        "Q00460_PreciousResearchMaterial"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00460_PreciousResearchMaterial"
    }
    fn start_npcs(&self) -> &[i32] {
        &[AMER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[AMER, FILAUR]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[EGG]
    }
    fn quest_items(&self) -> &[i32] {
        &[TEREDOR_EGG_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "30535-02.html" || !Self::ready(ctx) {
            return None;
        }
        ctx.give_items(PROOF_OF_FIDELITY, 3);
        ctx.exit_quest_type(QuestType::Daily, true);
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id == FILAUR {
            return Some(if Self::ready(ctx) {
                "30535-01.html".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        if ctx.waits_for_reset() {
            return Some(ctx.no_quest_html());
        }
        if !ctx.is_created() {
            return Some("33092-01.htm".to_string());
        }
        if let Some(refusal) = self.start_condition_html(ctx) {
            return Some(refusal);
        }
        ctx.start_quest();
        Some("33092-02.html".to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_by_one(ctx, (1, 3), (TEREDOR_EGG_FRAGMENT, FRAGMENTS, 0.7));
    }
}
