//! `ai/areas/DragonValley/DragonValleySaturdaySpawn`: the Saturday dragons.
//! Fellow, the valley's Balthus Knight, is in `balthus_knights.rs`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NO_ANTHARAS: &str = "Dragon Valley No Antharas";
const ANTHARAS: &str = "Dragon Valley Antharas";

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
        crate::game_loop::npc::spawn_scripts::spawn_template_named(
            ctx.world,
            if saturday { ANTHARAS } else { NO_ANTHARAS },
        );
    }
}
