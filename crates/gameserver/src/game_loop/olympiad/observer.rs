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

/// `OlyManager`'s `watchmatch`: the match list, only in the competition
/// window.
pub(crate) fn handle_watch_match(world: &World, client_id: u32, player_oid: i32) {
    if !world.olympiad.in_comp_period {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            player_oid,
            sp::sm_ids::THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW,
            &[],
        );
        return;
    }
    send_match_list(world, client_id);
}

/// `OlyManager`'s `arenachange <id>` (also the match list's
/// `_olympiad?command` buttons): from a peace zone, outside any instance,
/// timed hunting zone or teleport, not queued or fighting, in the window and
/// off events, into the chosen stadium at a random spectator spawn.
pub(crate) fn enter_observer(world: &mut World, player_oid: i32, arena: i32) {
    use crate::game_loop::helpers::{send_message_to_player, send_sm_to_player};
    use sp::sm_ids;
    let teleporting = world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.teleporting);
    let timed_hunting = world
        .objects
        .get_component::<crate::model::components::space::ZoneFlags>(&player_oid)
        .is_some_and(|z| z.timed_hunting);
    if !crate::game_loop::space::zones::has_zone_flag(
        world,
        player_oid,
        crate::data::zone_data::ZoneKind::Peace,
    ) || crate::game_loop::helpers::instance_of(world, player_oid) != 0
        || timed_hunting
        || teleporting
    {
        send_sm_to_player(
            world,
            player_oid,
            sm_ids::OLYMPIAD_CAN_BE_WATCHES_IN_PEACE_ZONE_ONLY,
            &[],
        );
        return;
    }
    // `isRegisteredInComp`.
    if world.olympiad.is_registered(player_oid) || world.olympiad.is_in_competition(player_oid) {
        send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_MAY_NOT_OBSERVE_A_OLYMPIAD_GAMES_MATCH_WHILE_YOU_ARE_ON_THE_WAITING_LIST,
            &[],
        );
        return;
    }
    if !world.olympiad.in_comp_period {
        send_sm_to_player(
            world,
            player_oid,
            sm_ids::THE_OLYMPIAD_IS_NOT_HELD_RIGHT_NOW,
            &[],
        );
        return;
    }
    if world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.on_event)
    {
        send_message_to_player(
            world,
            player_oid,
            "You can not observe games while registered on an event",
        );
        return;
    }
    let Some(zone) = usize::try_from(arena)
        .ok()
        .and_then(|i| world.olympiad.stadiums.get(i))
        .map(|s| s.zone)
    else {
        return;
    };
    let spawns = world.data.zone_data.olympiad_stadiums()[zone]
        .spectator_spawns
        .clone();
    if spawns.is_empty() {
        tracing::warn!("OlyManager: Zone: {zone} doesn't have specatator spawns defined!");
        return;
    }
    let spot = spawns[world.roll(spawns.len() as i32) as usize];
    enter_olympiad_observer_mode(world, player_oid, spot, arena);
}

/// `Player.enterOlympiadObserverMode(loc, id)`: the summons and cubics go,
/// Hide ends, the party is left; then, standing, untargeted, invulnerable
/// and invisible, into the stadium's instance at `loc` (the return spot
/// kept from the first entry only), `ExOlympiadMode` 3 and a `UserInfo`.
pub(crate) fn enter_olympiad_observer_mode(
    world: &mut World,
    player_oid: i32,
    loc: (i32, i32, i32),
    arena: i32,
) {
    let Some(instance_id) = usize::try_from(arena)
        .ok()
        .and_then(|i| world.olympiad.stadiums.get(i))
        .map(|s| s.instance_id)
    else {
        return;
    };
    if crate::game_loop::servitor::pet::pet_of(world, player_oid).is_some()
        || crate::game_loop::servitor::servitor_of(world, player_oid).is_some()
    {
        crate::game_loop::servitor::unsummon_servitor(world, player_oid);
    }
    for s in crate::game_loop::servitor::extra_servitors(world, player_oid) {
        crate::game_loop::servitor::unsummon_extra_servitor(world, player_oid, s);
    }
    crate::game_loop::skills::effects::expire_buffs_where(world, player_oid, |_, b| {
        b.abnormal_type == "HIDE"
    });
    if world
        .objects
        .get_component::<crate::game_loop::skills::cubic::Cubics>(&player_oid)
        .is_some_and(|c| !c.0.is_empty())
    {
        crate::game_loop::skills::cubic::unsummon_cubic(world, player_oid, -1);
    }
    if let Some(party) = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&player_oid)
        .map(|r| r.0)
    {
        crate::game_loop::party::remove_party_member(
            world,
            party,
            player_oid,
            crate::game_loop::party::LeaveType::Expelled,
        );
    }
    crate::game_loop::character::sit_stand::stand_up(world, player_oid);
    // `if (!_observerMode) setLastLocation()`.
    if let Some(o) = world
        .objects
        .get_component_mut::<OlympiadObserver>(&player_oid)
    {
        o.arena = arena;
    } else {
        let return_pos = pos_of(world, player_oid).unwrap_or(loc);
        world
            .objects
            .add_components(&player_oid, OlympiadObserver { return_pos, arena });
    }
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        crate::game_loop::combat::target::set_target(world, cid, player_oid, None);
    }
    set_observer_flags(world, player_oid, true);
    // `setInstance(stadium)` then `teleToLocation(loc)`: a switch from another
    // stadium leaves that instance first (`onPlayerLeave`), and joining makes
    // the spectator an instance member, which is who the stadium's broadcasts
    // reach. Re-entering the same stadium only moves them.
    use crate::game_loop::space::instances;
    if crate::game_loop::helpers::instance_of(world, player_oid) == instance_id {
        crate::game_loop::death::teleport_player(world, player_oid, loc.0, loc.1, loc.2);
    } else {
        instances::leave(world, player_oid);
        instances::enter_at(world, player_oid, instance_id, Some(loc));
    }
    crate::game_loop::helpers::send_to_player(world, player_oid, sp::ex_olympiad_mode(3));
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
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
    crate::game_loop::combat::target::set_target(world, client_id, player_oid, None);
    send_to_client(world, client_id, sp::ex_olympiad_mode(0));
    // `setInstance(null)`: out of the stadium's member list.
    crate::game_loop::space::instances::leave(world, player_oid);
    // Clear the spectator's invul + invisible (Java restores the normal state).
    set_observer_flags(world, player_oid, false);
    let (x, y, z) = observer.return_pos;
    // `exitOlympiadObserverMode` → `teleToLocation(_lastLoc, true)`: the
    // return is one of Java's four scattering teleports.
    crate::game_loop::death::teleport_player_scattered(world, player_oid, x, y, z);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// Whether the player is currently spectating a match.
pub(crate) fn is_observing(world: &World, player_oid: i32) -> bool {
    world.objects.has_component::<OlympiadObserver>(&player_oid)
}
