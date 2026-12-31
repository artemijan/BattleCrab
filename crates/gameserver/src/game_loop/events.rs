pub(crate) mod arena;
pub(crate) mod block_checker;
pub(crate) mod ceremony_of_chaos;
pub(crate) mod krateis_cube;
pub(crate) mod long_time_event;
pub(crate) mod saving_santa;
pub(crate) mod tvt;
pub(crate) mod underground_coliseum;

use crate::game_loop::world::World;

pub(crate) fn holds_fallen(world: &World, player: i32) -> bool {
    krateis_cube::match_of(world, player).is_some()
        || underground_coliseum::is_fighting(world, player)
        || ceremony_of_chaos::is_challenger(world, player)
}

/// Escape and teleport spells take a player out of Krateis' Cube and no other
/// arena.
pub(crate) fn may_teleport_away(world: &mut World, player: i32) -> bool {
    if underground_coliseum::is_fighting(world, player)
        || ceremony_of_chaos::is_challenger(world, player)
    {
        return false;
    }
    krateis_cube::walk_out(world, player);
    true
}

pub(crate) fn on_player_death(world: &mut World, player: i32, killer: i32) {
    tvt::on_player_death(world, player, killer);
    krateis_cube::on_player_death(world, player, killer);
    underground_coliseum::on_player_death(world, player, killer);
    ceremony_of_chaos::on_player_death(world, player, killer);
}

pub(crate) fn on_logout(world: &mut World, player: i32) {
    block_checker::on_logout(world, player);
    krateis_cube::on_logout(world, player);
    underground_coliseum::on_logout(world, player);
    ceremony_of_chaos::on_logout(world, player);
}

pub(crate) fn npc_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) -> bool {
    let Some((template_id, kind)) =
        crate::game_loop::npc::npc_template(world, npc_oid).map(|t| (t.id, t.type_name.clone()))
    else {
        return false;
    };
    match kind.as_str() {
        "KrateisCubeManager" => {
            krateis_cube::entrance_bypass(world, client_id, player, npc_oid, command)
        }
        "KrateisMatchManager" => {
            krateis_cube::match_bypass(world, client_id, player, (npc_oid, template_id), command)
        }
        "UCManager" => {
            underground_coliseum::manager_bypass(world, client_id, player, npc_oid, command)
        }
        "UCHelper" => underground_coliseum::helper_bypass(world, player, command),
        _ => false,
    }
}

pub(crate) struct Event {
    pub(crate) name: &'static str,
    pub(crate) start: fn(&mut World) -> bool,
    pub(crate) stop: fn(&mut World) -> bool,
}

pub(crate) const EVENTS: &[Event] = &[Event {
    name: tvt::NAME,
    start: tvt::event_start,
    stop: tvt::event_stop,
}];

pub(crate) fn schedule_at_boot(world: &mut World) {
    krateis_cube::start(world);
    ceremony_of_chaos::start(world);
    let patterns = tvt::load_schedule(&world.data.root);
    for (index, pattern) in patterns.into_iter().enumerate() {
        arm_schedule(world, index, &pattern);
    }
}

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

pub(crate) fn on_schedule_fired(world: &mut World, index: usize, pattern: &str) {
    tvt::event_start(world);
    arm_schedule(world, index, pattern);
}
