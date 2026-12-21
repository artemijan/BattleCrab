//! Krateis' Cube — port of `ai/areas/FantasyIsle/KrateisCube.java`: a monster
//! of the cube is a point for whoever kills it. The match itself is
//! [`crate::game_loop::events::krateis_cube`].

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MONSTERS: [i32; 22] = [
    18579, 18580, 18581, 18582, 18583, 18584, 18585, 18586, 18587, 18588, 18589, 18590, 18591,
    18592, 18593, 18594, 18595, 18596, 18597, 18598, 18599, 18600,
];

pub struct KrateisCube;

impl QuestScript for KrateisCube {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "KrateisCube"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/FantasyIsle"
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

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let player = ctx.player;
        crate::game_loop::events::krateis_cube::on_monster_kill(ctx.world, player);
    }
}
