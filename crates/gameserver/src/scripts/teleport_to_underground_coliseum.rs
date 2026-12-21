//! Port of `ai/others/TeleportToUndergroundColiseum`: Paddies sends people to
//! the Underground Coliseum, its managers send them back to Fantasy Isle, and
//! the helper there to the five arenas' managers.

use crate::game_loop::events::underground_coliseum::HELPER_PLACES;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const HELPER: i32 = 32491;
const PADDIES: i32 = 32378;
const NPCS: [i32; 7] = [32377, 32513, 32514, 32515, 32516, HELPER, PADDIES];

const COLISEUM: [(i32, i32, i32); 4] = [
    (-81_896, -49_589, -10_352),
    (-82_271, -49_196, -10_352),
    (-81_886, -48_784, -10_352),
    (-81_490, -49_167, -10_352),
];
const FANTASY_ISLE: [(i32, i32, i32); 5] = [
    (-59_161, -56_954, -2036),
    (-59_155, -56_831, -2036),
    (-59_299, -56_955, -2036),
    (-59_224, -56_837, -2036),
    (-59_134, -56_899, -2036),
];

pub struct TeleportToUndergroundColiseum;

fn send(ctx: &mut QuestCtx, places: &[(i32, i32, i32)]) {
    let (x, y, z) = places[ctx.roll(places.len() as i32) as usize];
    ctx.teleport_to(x, y, z);
}

impl QuestScript for TeleportToUndergroundColiseum {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "TeleportToUndergroundColiseum"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others/TeleportToUndergroundColiseum"
    }

    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "return" {
            send(ctx, &FANTASY_ISLE);
        } else if let Some(places) = event
            .parse::<usize>()
            .ok()
            .and_then(|n| HELPER_PLACES.get(n.wrapping_sub(1)))
        {
            send(ctx, places);
        }
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if matches!(ctx.npc_id, HELPER | PADDIES) {
            send(ctx, &COLISEUM);
        } else {
            send(ctx, &FANTASY_ISLE);
        }
        None
    }
}
