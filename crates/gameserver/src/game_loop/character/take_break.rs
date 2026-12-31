//! `WarnUserTakeBreakTask`: once an hour online, "You have played for $s1 hr.
//! Please take a break." (`Player.onPlayerEnter` → `startWarnUserTakeBreak`).

use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::ticks::ms_to_ticks;
use network::server_packets::{SmParam, sm_ids};

/// `scheduleAtFixedRate(…, 3600000, 3600000)`.
const PERIOD_MS: u64 = 3_600_000;

/// The session's task: the tick it started on, which the scheduled firings
/// carry. Java's `_taskWarnUserTakeBreak`; a firing from an earlier session on
/// the same object id finds a different `since` (or no component) and ends.
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub(crate) struct WarnTakeBreak {
    since: u64,
}

/// `startWarnUserTakeBreak`: the first warning an hour from now.
pub(crate) fn start(world: &mut World, player_oid: i32) {
    if world.objects.has_component::<WarnTakeBreak>(&player_oid) {
        return;
    }
    let since = world.tick;
    world
        .objects
        .add_components(&player_oid, WarnTakeBreak { since });
    world.scheduler.schedule(
        since + ms_to_ticks(PERIOD_MS),
        ScheduledTask::WarnUserTakeBreak { player_oid, since },
    );
}

/// `WarnUserTakeBreakTask.run`: the hours online (`getUptime() + 1 min`,
/// truncated), then the next firing an hour on.
pub(crate) fn handle(world: &mut World, player_oid: i32, since: u64) {
    if world
        .objects
        .get_component::<WarnTakeBreak>(&player_oid)
        .is_none_or(|t| t.since != since)
    {
        return;
    }
    let uptime_ms = (world.tick - since) * 100;
    let hours = (uptime_ms + 60_000) / PERIOD_MS;
    send_sm_to_player(
        world,
        player_oid,
        sm_ids::YOU_HAVE_PLAYED_FOR_S1_HR_PLEASE_TAKE_A_BREAK,
        &[SmParam::Long(hours.to_i64())],
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(PERIOD_MS),
        ScheduledTask::WarnUserTakeBreak { player_oid, since },
    );
}
