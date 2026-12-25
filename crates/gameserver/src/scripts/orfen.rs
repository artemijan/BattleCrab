//! Orfen's `onSkillSee` (`ai/bosses/Orfen`); the rest of her script is
//! [`orfen`](crate::game_loop::orfen).

use crate::game_loop::orfen::ORFEN;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct Orfen;

impl QuestScript for Orfen {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Orfen"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Orfen"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[ORFEN]
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, level: i32, _targets: &[i32]) {
        // `isSummon ? servitor-or-pet : caster` is who Java pulls and
        // paralyses; the port has no `teleToLocation` for a summon, so a
        // summon's cast is left alone (it reached no script before round 45).
        if ctx.attack_is_summon() {
            return;
        }
        let (npc, caster) = (ctx.npc, ctx.player);
        crate::game_loop::orfen::on_skill_seen(ctx.world, npc, caster, skill_id, level);
    }
}
