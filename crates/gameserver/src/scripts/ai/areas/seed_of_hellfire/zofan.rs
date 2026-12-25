//! The Zofans of the Seed of Hellfire — port of
//! `ai/areas/SeedOfHellfire/Zofan.java`: a Zofan placed by its spawn line
//! brings the family that line names (`i_adult1_sil` … `i_child6_sil`), unless
//! it guards the children's garden.
//!
//! Java asks `npc.getSpawn() != null`, which a minion (no spawn of its own)
//! fails. Here the family is read from the spawn line's parameters alone: a
//! minion, or any NPC placed at run time, has no line, and the templates name
//! no family, so it brings nobody either.

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::minions::add_minion;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ZOFANS: [i32; 5] = [
    23215, // Zofan
    23216, // Zofan
    23227, // Beggar Zofan
    23229, // Zofan
    23237, // Engineer Zofan
];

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
