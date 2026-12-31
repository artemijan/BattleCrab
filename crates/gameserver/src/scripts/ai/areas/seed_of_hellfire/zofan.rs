//! A Zofan's family comes from its spawn line's parameters only, so a minion or
//! an NPC placed at run time brings nobody.

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::minions::add_minion;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ZOFANS: [i32; 5] = [23215, 23216, 23227, 23229, 23237];

const FAMILY: [&str; 9] = [
    "i_adult1_sil",
    "i_adult2_sil",
    "i_adult3_sil",
    "i_child1_sil",
    "i_child2_sil",
    "i_child3_sil",
    "i_child4_sil",
    "i_child5_sil",
    "i_child6_sil",
];

pub struct Zofan;

impl QuestScript for Zofan {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Zofan"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/SeedOfHellfire"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &ZOFANS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if instance_of(ctx.world, npc) != 0
            || ctx.npc_param_int(npc, "i_childrengarden_guard", 0) != 0
        {
            return;
        }
        for param in FAMILY {
            let member = ctx.npc_param_int(npc, param, -1);
            if member != -1 {
                add_minion(ctx.world, npc, member);
            }
        }
    }
}
