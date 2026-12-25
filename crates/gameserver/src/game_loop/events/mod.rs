//! The event engine — the Rust counterpart of the `Event`-derived scripts
//! (`Event extends Quest`, adding `eventStart`/`eventStop`/`eventBypass`) plus
//! their schedule. Java has no central engine class; each event drives itself.
//! The port centralizes the *lifecycle* (start/stop a named event) so the admin
//! trigger — and, later, a cron schedule — can drive any registered event,
//! while each event's logic and state live in its own module.
//!
//! Only **Team vs Team** ([`tvt`]) is such an event. Handy's Block Checker,
//! Krateis' Cube, the Underground Coliseum and the Ceremony of Chaos keep
//! their own clocks. `Event`s start
//! either from the cron schedule in their `config.xml` ([`schedule_at_boot`],
//! Java's `loadConfig` + `Schedule<n>` timers) or by GM trigger
//! (`//event_start`, `game_loop/admin/events.rs`). **On this dist the TvT
//! schedule ships commented out**, so nothing auto-starts until an operator
//! uncomments it — the loader is live either way.

pub(crate) mod arena;
pub(crate) mod block_checker;
pub(crate) mod ceremony_of_chaos;
pub(crate) mod krateis_cube;
pub(crate) mod long_time_event;
pub(crate) mod saving_santa;
pub(crate) mod tvt;
pub(crate) mod underground_coliseum;

use crate::game_loop::world::World;

/// The player fights in a match that decides by itself when and where its
/// fallen get up: no return to the village, and no eviction of the corpse.
pub(crate) fn holds_fallen(world: &World, player: i32) -> bool {
    krateis_cube::match_of(world, player).is_some()
        || underground_coliseum::is_fighting(world, player)
        || ceremony_of_chaos::is_challenger(world, player)
}

/// `Escape` and `Teleport`: whether a spell may take the player away. It takes
/// them out of Krateis' Cube, and out of no other arena.
pub(crate) fn may_teleport_away(world: &mut World, player: i32) -> bool {
    if underground_coliseum::is_fighting(world, player)
        || ceremony_of_chaos::is_challenger(world, player)
    {
        return false;
    }
    krateis_cube::walk_out(world, player);
    true
}

/// A fighter of one of the arenas fell; `killer` is the player behind it.
pub(crate) fn on_player_death(world: &mut World, player: i32, killer: i32) {
    tvt::on_player_death(world, player, killer);
    krateis_cube::on_player_death(world, player, killer);
    underground_coliseum::on_player_death(world, player, killer);
    ceremony_of_chaos::on_player_death(world, player, killer);
}

/// `OnPlayerLogout`, before the position is saved.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    block_checker::on_logout(world, player);
    krateis_cube::on_logout(world, player);
    underground_coliseum::on_logout(world, player);
    ceremony_of_chaos::on_logout(world, player);
}

/// The commands of the arenas' own NPCs. `false`: not one of them.
pub(crate) fn npc_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) -> bool {
    let Some((npc_id, kind)) =
        crate::game_loop::npc::npc_template(world, npc_oid).map(|t| (t.id, t.type_name.clone()))
    else {
        return false;
    };
    match kind.as_str() {
        "KrateisCubeManager" => {
            krateis_cube::entrance_bypass(world, client_id, player, npc_oid, command)
        }
        "KrateisMatchManager" => {
            krateis_cube::match_bypass(world, client_id, player, (npc_oid, npc_id), command)
        }
        "UCManager" => {
            underground_coliseum::manager_bypass(world, client_id, player, npc_oid, command)
        }
        "UCHelper" => underground_coliseum::helper_bypass(world, player, command),
        _ => false,
    }
}

/// The events the engine knows, for the admin panel / listing.
pub(crate) const EVENT_NAMES: &[&str] = &[tvt::NAME];

/// `Event.eventStart(eventMaker)` for the named event. Returns `false` when the
/// name is unknown or the event refused to start (already running).
pub(crate) fn start(world: &mut World, name: &str) -> bool {
    match name {
        tvt::NAME => tvt::event_start(world),
        _ => false,
    }
}

/// `Event.eventStop()` for the named event. Returns `false` when the name is
/// unknown or the event was not running.
pub(crate) fn stop(world: &mut World, name: &str) -> bool {
    match name {
        tvt::NAME => tvt::event_stop(world),
        _ => false,
    }
}

/// Java's per-event `loadConfig()`: read each event's `config.xml`, parse its
/// `<schedule pattern="…">` entries, and arm the first firing of each. Called
/// once at boot; every firing re-arms itself.
pub(crate) fn schedule_at_boot(world: &mut World) {
    krateis_cube::start(world);
    ceremony_of_chaos::start(world);
    let patterns = tvt::load_schedule(&world.data.root);
    for (index, pattern) in patterns.into_iter().enumerate() {
        arm_schedule(world, index, &pattern);
    }
}

/// Arm one schedule slot's next firing (Java `getTimers().addTimer("Schedule<n>",
/// …, schedulingPattern.getDelayToNextFromNow())`).
pub(crate) fn arm_schedule(world: &mut World, index: usize, pattern: &str) {
    let Some(parsed) = commons::cron::SchedulingPattern::parse(pattern) else {
        tracing::warn!("Events: bad schedule pattern [{pattern}], ignored.");
        return;
    };
    let now = commons::util::now_millis();
    let Some(delay_ms) = parsed.delay_from(now) else {
        tracing::warn!("Events: schedule pattern [{pattern}] never fires, ignored.");
        return;
    };
    tracing::info!(
        "Events: {} scheduled in {} s (pattern [{pattern}]).",
        tvt::NAME,
        delay_ms / 1000
    );
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_ms,
        crate::game_loop::scheduler::ScheduledTask::EventSchedule {
            index,
            pattern: pattern.to_string(),
        },
    );
}

/// A schedule slot fired: start the event and re-arm for the next occurrence
/// (Java re-adds the timer with `getDelayToNextFromNow() + 1000`).
pub(crate) fn on_schedule_fired(world: &mut World, index: usize, pattern: String) {
    start(world, tvt::NAME);
    arm_schedule(world, index, &pattern);
}
