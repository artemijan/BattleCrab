use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::components::combat::AttackState;

const ORAHOCHIN: i32 = 32111;
const GARIACHIN: i32 = 32112;

const TELEPORT_ORAHOCHIN: (i32, i32, i32) = (5361, -2638, -3176);
const TELEPORT_GARIACHIN: (i32, i32, i32) = (7327, -5501, -3232);

pub struct ElrokiTeleporters;

impl QuestScript for ElrokiTeleporters {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ElrokiTeleporters"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/PrimevalIsle/ElrokiTeleporters"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ORAHOCHIN, GARIACHIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ORAHOCHIN, GARIACHIN]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ORAHOCHIN, GARIACHIN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "TELEPORT" {
            return None;
        }
        let in_combat = ctx
            .world
            .objects
            .get_component::<AttackState>(&ctx.player)
            .is_some_and(|a| a.stance_until_tick > ctx.world.tick);
        if in_combat {
            return Some(format!("{}-no.html", ctx.npc_id));
        }
        let (x, y, z) = if ctx.npc_id == ORAHOCHIN {
            TELEPORT_ORAHOCHIN
        } else {
            TELEPORT_GARIACHIN
        };
        ctx.teleport_to(x, y, z);
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
}
