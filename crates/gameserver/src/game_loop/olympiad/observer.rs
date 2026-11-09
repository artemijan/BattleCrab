//! Observer mode (spectating): the match list, enter/leave observer and the
//! spectator flags.

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::space::position::pos_of;
use crate::model::components::player::OlympiadObserver;
use crate::network::server_packets as sp;
use crate::world::World;

/// Java `ExOlympiadMatchList`: every stadium whose game has started and is
/// not yet past its battle, with the participants' snapshot names. Every
/// listed task is running, so the status is always "playing" (2).
pub(crate) fn send_match_list(world: &World, client_id: u32) {
    let rows: Vec<sp::OlympiadMatchRow> = world
        .olympiad
        .stadiums
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_game_started() && !s.is_battle_finished())
        .filter_map(|(i, s)| {
            let g = s.game.as_ref()?;
            Some(sp::OlympiadMatchRow {
                arena: i as i32,
                running: s.is_running(),
                player_a: g.one.name.clone(),
                player_b: g.two.name.clone(),
            })
        })
        .collect();
    send_to_client(world, client_id, sp::ex_olympiad_match_list(&rows));
}

/// Java `OlyManager.arenachange` → `Player.enterOlympiadObserverMode`: teleport
/// the viewer into the chosen arena's instance as a hidden spectator. Refused
/// outside the competition period, or while registered / competing.
pub(crate) fn enter_observer(world: &mut World, client_id: u32, player_oid: i32, arena: i32) {
    if !world.olympiad.in_comp_period
        || world.olympiad.is_registered(player_oid)
        || world.olympiad.is_in_competition(player_oid)
    {
        return;
    }
    // `getOlympiadTask(arenaId)` and a random spectator spawn of its zone.
    let Some((instance_id, zone)) = usize::try_from(arena)
        .ok()
        .and_then(|i| world.olympiad.stadiums.get(i))
        .map(|s| (s.instance_id, s.zone))
    else {
        return;
    };
    let spawns = world.data.zone_data.olympiad_stadiums()[zone]
        .spectator_spawns
        .clone();
    if spawns.is_empty() {
        return;
    }
    let spot = spawns[world.roll(spawns.len() as i32) as usize];

    // On first entry, remember where to return to (Java `setLastLocation`).
    let already = world.objects.has_component::<OlympiadObserver>(&player_oid);
    if !already {
        let return_pos = pos_of(world, player_oid).unwrap_or(spot);
        world
            .objects
            .add_components(&player_oid, OlympiadObserver { return_pos, arena });
    } else if let Some(o) = world
        .objects
        .get_component_mut::<OlympiadObserver>(&player_oid)
    {
        o.arena = arena; // switching arenas
    }
    // Scope the viewer to the match's instance so they see only that fight.
    world.objects.add_components(
        &player_oid,
        crate::model::components::space::InstanceId(instance_id),
    );
    crate::game_loop::death::teleport_player(world, player_oid, spot.0, spot.1, spot.2);
    send_to_client(world, client_id, sp::ex_olympiad_mode(3));
    // Java `enterOlympiadObserverMode` also makes the spectator invulnerable +
    // invisible so a stray AoE can't touch them and they don't clutter the
    // arena. Set the two flags (adding the component if absent), leaving any
    // other admin flag untouched.
    set_observer_flags(world, player_oid, true);
}

/// Toggle the spectator's invulnerable + invisible flags (Java the observer
/// mode's `setInvul`/`setInvisible`), adding the `AdminFlags` component on first
/// use and preserving any other flags already set (e.g. a GM's).
fn set_observer_flags(world: &mut World, player_oid: i32, on: bool) {
    crate::game_loop::helpers::update_admin_flags(world, player_oid, |f| {
        f.invul = on;
        f.hidden = on;
    });
}

/// Java `RequestOlympiadObserverEnd` → `Player.leaveOlympiadObserverMode`:
/// teleport the spectator back and drop the observer state.
pub(crate) fn leave_observer(world: &mut World, client_id: u32, player_oid: i32) {
    let Some(observer) = world
        .objects
        .get_component::<OlympiadObserver>(&player_oid)
        .copied()
    else {
        return;
    };
    world
        .objects
        .remove_component::<OlympiadObserver>(&player_oid);
    world
        .objects
        .remove_component::<crate::model::components::space::InstanceId>(&player_oid);
    // Clear the spectator's invul + invisible (Java restores the normal state).
    set_observer_flags(world, player_oid, false);
    send_to_client(world, client_id, sp::ex_olympiad_mode(0));
    let (x, y, z) = observer.return_pos;
    // `exitOlympiadObserverMode` → `teleToLocation(_lastLoc, true)`: the
    // return is one of Java's four scattering teleports.
    crate::game_loop::death::teleport_player_scattered(world, player_oid, x, y, z);
}

/// Whether the player is currently spectating a match.
pub(crate) fn is_observing(world: &World, player_oid: i32) -> bool {
    world.objects.has_component::<OlympiadObserver>(&player_oid)
}
