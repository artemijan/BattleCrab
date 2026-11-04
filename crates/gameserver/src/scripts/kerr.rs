//! `ai/areas/OrcBarracks/Kerr/Kerr`: three Kerrs at any of fourteen spots,
//! never two on one spot; a killed Kerr comes back at a free spot a minute
//! later.
//!
//! The spot a Kerr holds is kept as its script value (spot + 1); a dead
//! one's spot stays held by its pending respawn, as Java's map keeps the
//! entry until the respawn runs.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KERR: i32 = 22140;
const SPAWNS: [(i32, i32, i32); 14] = [
    (-89895, 108555, -3530),
    (-88925, 112500, -3414),
    (-92690, 112605, -3728),
    (-95168, 110316, -3823),
    (-95823, 114893, -3528),
    (-93044, 117007, -3315),
    (-96494, 119720, -3196),
    (-96553, 106922, -3729),
    (-93522, 105608, -3491),
    (-96148, 102058, -3496),
    (-93228, 100642, -3551),
    (-91038, 102344, -3418),
    (-89841, 100158, -3612),
    (-88155, 103068, -3385),
];
const SPAWN_COUNT: usize = 3;
const RESPAWN_DELAY_MS: u64 = 60_000;
const RESPAWN: &str = "KERR_RESPAWN";

fn respawn_event(spot: usize) -> String {
    format!("{RESPAWN} {spot}")
}

/// Whether `spot` is held: by a live Kerr or by a dead one's respawn.
fn held(ctx: &mut QuestCtx, spot: usize) -> bool {
    if ctx.world.script_timers.has_shared(&respawn_event(spot)) {
        return true;
    }
    let live = ctx.world.npcs_with_id(KERR).to_vec();
    live.into_iter().any(|npc| {
        !crate::game_loop::helpers::is_dead(ctx.world, npc)
            && ctx.npc_script_value_of(npc) == spot as i32 + 1
    })
}

/// `spawnKerr`: random spots until a free one.
fn spawn_kerr(ctx: &mut QuestCtx) {
    loop {
        let spot = ctx.roll(SPAWNS.len() as i32) as usize;
        if held(ctx, spot) {
            continue;
        }
        let (x, y, z) = SPAWNS[spot];
        if let Some(kerr) = ctx.add_spawn(KERR, (x, y, z, 0), false, 0, 0) {
            ctx.set_npc_script_value_of(kerr, spot as i32 + 1);
        }
        return;
    }
}

pub struct Kerr;

impl QuestScript for Kerr {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Kerr"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/OrcBarracks/Kerr"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KERR]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        for _ in 0..SPAWN_COUNT {
            spawn_kerr(ctx);
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let spot = ctx.npc_script_value_of(ctx.npc) - 1;
        if spot >= 0 {
            ctx.add_timer(&respawn_event(spot as usize), RESPAWN_DELAY_MS, 0, 0);
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event.starts_with(RESPAWN) {
            spawn_kerr(ctx);
        }
    }
}
