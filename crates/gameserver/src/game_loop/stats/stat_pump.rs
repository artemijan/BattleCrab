//! The delayed half of Java's `CreatureStat.recalculateStats`.
//!
//! Java schedules every recompute 50 ms out and folds the requests made
//! meanwhile into it; its delayed pumps (`TriggerSkillByStat`, and here
//! `TriggerSkillByMaxHp`) run after every other pump, so they read the
//! finished stats. This port recomputes in place, so only those pumps wait:
//! every path that refolds a creature's stats calls [`request`], and
//! [`run`] fires them once per pending task.

use crate::model::components::stats::StatPumpPending;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// A creature's stats were just recomputed: run the delayed pumps 50 ms out,
/// unless a run is already pending.
pub(crate) fn request(world: &mut World, object_id: i32) {
    if world.objects.has_component::<StatPumpPending>(&object_id) {
        return;
    }
    world.objects.add_components(&object_id, StatPumpPending);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(50),
        ScheduledTask::StatPump { object_id },
    );
}

/// The scheduled run: clear the pending mark first, so a cast the pumps fire
/// (which recomputes again) can request the next one.
pub(crate) fn run(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<StatPumpPending>(&object_id);
    crate::game_loop::skills::effects::pump_stat_triggers(world, object_id);
}
