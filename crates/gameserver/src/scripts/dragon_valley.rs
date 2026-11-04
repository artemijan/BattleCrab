//! `ai/areas/DragonValley/DragonValleySaturdaySpawn`: the Saturday dragons.
//! Fellow, the valley's Balthus Knight, is in `balthus_knights.rs`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NO_ANTHARAS: &str = "Dragon Valley No Antharas";
const ANTHARAS: &str = "Dragon Valley Antharas";

/// `SpawnTemplate.spawnAll` for every template named `name`: each group is
/// placed and shown, its own respawn restored.
fn spawn_template(ctx: &mut QuestCtx, name: &str) {
    let world = &mut *ctx.world;
    let keys: Vec<(usize, usize)> = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .filter(|(_, t)| t.name.as_deref() == Some(name))
        .flat_map(|(s, t)| (0..t.groups.len()).map(move |g| (s, g)))
        .collect();
    for (spawn_idx, group_idx) in keys {
        world
            .spawn_respawn_overrides
            .remove(&(spawn_idx, group_idx));
        for oid in crate::game_loop::npc::spawn_scripts::spawn_group(world, spawn_idx, group_idx) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
}

/// `ai/areas/DragonValley/DragonValleySaturdaySpawn`: on Saturday (UTC here,
/// the JVM's zone in Java) Dragon Valley holds the Antharas dragons, other
/// days its usual monsters. Both templates are off by default.
///
/// Java quirks kept:
/// - The switch is made once, at boot. The scheduled re-run calls
///   `scheduleDragonValleySpawns` while `_isScheduling` is still set and
///   only clears the flag afterwards, so the re-run returns at once and
///   nothing switches again: a server booted on a Saturday keeps the
///   dragons all week, one booted on another day never gets them.
///
/// Not kept: the scheduled re-run itself, which does nothing.
pub struct DragonValleySaturdaySpawn;

impl QuestScript for DragonValleySaturdaySpawn {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DragonValleySaturdaySpawn"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DragonValley"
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
    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        // `Calendar.SATURDAY`.
        let saturday = crate::game_loop::upkeep::restart::calendar_day_of_week(now) == 7;
        spawn_template(ctx, if saturday { ANTHARAS } else { NO_ANTHARAS });
    }
}
