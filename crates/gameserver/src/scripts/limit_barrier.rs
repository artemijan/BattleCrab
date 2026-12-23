//! `ai/others/SeeThroughSilentMove.java`: the monsters silent movement does
//! not hide anyone from.
//!
//! `ai/bosses/LimitBarrier.java` is not ported: Java marks it `@Disabled`, so
//! its script loader never runs it, and no raid boss puts up the barrier
//! (round 5; it had been ported and switched on with F258).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const WATCHFUL: [i32; 49] = [
    18001, 18002, 22199, 22215, 22216, 22217, 22746, 22747, 22748, 22749, 22750, 22751, 22752,
    22753, 22754, 22755, 22756, 22757, 22758, 22759, 22760, 22761, 22762, 22763, 22764, 22765,
    22794, 22795, 22796, 22797, 22798, 22799, 22800, 22843, 22857, 25725, 25726, 25727, 29009,
    29010, 29011, 29012, 29013, // Zellaka, Pelline and Kalios
    19253, 25882, 19254, 25883, 19255, 25884,
];

pub struct SeeThroughSilentMove;

impl QuestScript for SeeThroughSilentMove {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "SeeThroughSilentMove"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &WATCHFUL
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_sees_silent_move(ctx.npc);
    }
}
