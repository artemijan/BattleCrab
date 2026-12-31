//! Java's `scripts/instances/BalthusKnights/`.

use crate::game_loop::quests::QuestCtx;

pub(in crate::scripts) mod antharas_nest;
pub(in crate::scripts) mod balthus_powers;
pub(in crate::scripts) mod hatchling_nests;

/// The "enterInstance" button lets a player with `quest` on into `template`. No
/// page answers.
fn enter_for_quest(ctx: &mut QuestCtx, event: &str, quest: &str, template: i32) -> Option<String> {
    let started = ctx.with_other_quest(quest, |q| q.is_started());
    if event == "enterInstance" && started == Some(true) {
        ctx.enter_instance(template);
    }
    None
}
