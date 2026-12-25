//! Hideout of the Dawn (instance template 113) — port of
//! `dist/game/data/scripts/instances/SSQHideoutOfTheDawn/`: Wood lets the
//! player in to see Franz ([`crate::scripts::quests::q00198_seven_signs_embryo`],
//! [`crate::scripts::quests::q10292_seven_signs_girl_of_doubt`]), Jeina lets them out.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const WOOD: i32 = 32593;
const JEINA: i32 = 32617;
const TEMPLATE_ID: i32 = 113;

pub struct SsqHideoutOfTheDawn;

impl QuestScript for SsqHideoutOfTheDawn {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "SSQHideoutOfTheDawn"
    }
    fn html_dir(&self) -> &'static str {
        "instances/SSQHideoutOfTheDawn"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WOOD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WOOD, JEINA]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == WOOD {
            ctx.enter_instance(TEMPLATE_ID);
            return Some("32593-01.htm".to_string());
        }
        let world = ctx.player_instance();
        if world != 0 {
            ctx.finish_instance(world, 0);
        }
        Some("32617-01.htm".to_string())
    }
}
