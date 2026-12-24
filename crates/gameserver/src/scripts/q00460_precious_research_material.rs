//! Precious Research Material (460) — port of
//! `dist/game/data/scripts/quests/Q00460_PreciousResearchMaterial/`: Amer, who
//! lies at the entrance of Teredor's dwelling, asks for twenty fragments of its
//! eggs to be taken to Filaur, once a day. He gives it without a question.
//! F230: Filaur's button paid at any step; and a fragment for the quest of
//! someone in the party went to whoever broke the egg. Round 22: Filaur
//! takes the fragments only with all twenty in the bag, as Java's talk asks.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const AMER: i32 = 33092;
const FILAUR: i32 = 30535;
const EGG: i32 = 18997;
const PROOF_OF_FIDELITY: i32 = 19450;
const TEREDOR_EGG_FRAGMENT: i32 = 17735;
const FRAGMENTS: i64 = 20;
const MIN_LEVEL: i32 = 85;

pub struct Q00460PreciousResearchMaterial;

impl Q00460PreciousResearchMaterial {
    /// Filaur's talk test: cond 2 and the twenty fragments. Java's button
    /// tests nothing (F230); it is held to the same.
    fn ready(&self, ctx: &mut QuestCtx) -> bool {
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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30535-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "30535-02.html" || !self.ready(ctx) {
            return None;
        }
        ctx.give_items(PROOF_OF_FIDELITY, 3);
        ctx.exit_quest_type(QuestType::Daily, true);
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id == FILAUR {
            return Some(if self.ready(ctx) {
                "30535-01.html".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.no_quest_html());
            }
            ctx.set_state(state::CREATED);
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
        if ctx.retarget_random_party_member(1, 3)
            && ctx.give_item_randomly_without_npc(TEREDOR_EGG_FRAGMENT, 1, FRAGMENTS, 0.7, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
