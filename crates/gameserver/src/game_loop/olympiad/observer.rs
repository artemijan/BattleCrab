//! Observer mode (spectating): the match list, enter/leave observer and the
//! spectator flags.

use super::stadium;
use crate::game_loop::helpers;
use crate::game_loop::helpers::{send_sm_bare_to_client, send_to_client};
use crate::game_loop::servitor;
use crate::game_loop::space::position::pos_of;
use crate::model::Player;
use crate::model::components::player::{LastFolkNpc, OlympiadObserver};
use crate::model::components::social::PartyRef;
use crate::model::components::space::InstanceId;
use crate::model::olympiad::{CompetitionType, MatchState, OLYMPIAD_MANAGER_NPC};
use crate::network::server_packets as sp;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// How near the Olympiad Manager a spectator must stand to be let in.
const MANAGER_RADIUS: f64 = 300.0;

/// `ExOlympiadMatchList`: every bout whose fighters are in the arena.
pub(crate) fn send_match_list(world: &World, client_id: u32) {
    let rows: Vec<sp::OlympiadMatchRow> = world
        .olympiad
        .matches
        .iter()
        .filter(|m| m.is_game_started() && m.state != MatchState::TeleportToTown)
        .map(|m| sp::OlympiadMatchRow {
            arena: m.arena as i32,
            classed: m.kind == CompetitionType::Classed,
            player_a: m.fighters[0].name.clone(),
            player_b: m.fighters[1].name.clone(),
        })
        .collect();
    send_to_client(world, client_id, sp::ex_olympiad_match_list(&rows));
}

/// `OlyManager.onCommand("watchmatch")`.
pub(crate) fn watch_match(world: &World, client_id: u32) {
    if !world.olympiad.in_comp_period {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_OLYMPIAD_GAMES_ARE_NOT_CURRENTLY_IN_PROGRESS,
        );
        return;
    }
    send_match_list(world, client_id);
}

/// `OlyManager.onCommand("arenachange <n>")`: any of the eighty stadiums, with
/// a bout in it or not.
pub(crate) fn change_arena(world: &mut World, client_id: u32, player_oid: i32, arena: usize) {
    if !is_at_manager(world, player_oid) {
        return;
    }
    if world.olympiad.is_registered(player_oid) || world.olympiad.is_in_competition(player_oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_OBSERVE_A_OLYMPIAD_GAMES_MATCH_WHILE_YOU_ARE_ON_THE_WAITING_LIST,
        );
        return;
    }
    if !world.olympiad.in_comp_period {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_OLYMPIAD_GAMES_ARE_NOT_CURRENTLY_IN_PROGRESS,
        );
        return;
    }
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(Player::is_registered_on_event)
    {
        helpers::send_message(
            world,
            client_id,
            "You can not observe games while registered on an event.",
        );
        return;
    }
    if arena < stadium::STADIUM_COUNT {
        enter_observer(world, client_id, player_oid, arena);
    }
}

/// The last NPC talked to is the Olympiad Manager, and it is near, unless the
/// player is in the stands already.
fn is_at_manager(world: &World, player_oid: i32) -> bool {
    let Some(&LastFolkNpc(npc)) = world.objects.get_component::<LastFolkNpc>(&player_oid) else {
        return false;
    };
    if crate::game_loop::npc::npc_id_of(world, npc) != Some(OLYMPIAD_MANAGER_NPC) {
        return false;
    }
    if is_observing(world, player_oid) {
        return true;
    }
    let (Some(a), Some(b)) = (pos_of(world, player_oid), pos_of(world, npc)) else {
        return false;
    };
    f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1)) < MANAGER_RADIUS
}

/// `Player.enterOlympiadObserverMode`.
pub(crate) fn enter_observer(world: &mut World, client_id: u32, player_oid: i32, arena: usize) {
    if let Some(pet) = servitor::pet_of(world, player_oid) {
        servitor::unsummon(world, pet);
    }
    for s in servitor::servitors_of(world, player_oid) {
        servitor::unsummon(world, s);
    }
    crate::game_loop::skills::effects::expire_buffs_where(world, player_oid, |_, b| {
        b.abnormal_type == "HIDE"
    });
    crate::game_loop::skills::cubic::stop_cubics(world, player_oid);
    if let Some(&PartyRef(party)) = world.objects.get_component::<PartyRef>(&player_oid) {
        crate::game_loop::party::remove_party_member(
            world,
            party,
            player_oid,
            crate::game_loop::party::LeaveType::Expelled,
        );
    }
    crate::game_loop::character::sit_stand::stand_up(world, player_oid);

    let (x, y, z) = stadium::arena_of(arena).spectators;
    // On first entry, remember where to return to (Java `setLastLocation`).
    let return_pos = world
        .objects
        .get_component::<OlympiadObserver>(&player_oid)
        .map(|o| o.return_pos)
        .or_else(|| pos_of(world, player_oid))
        .unwrap_or((x, y, z));
    world.objects.add_components(
        &player_oid,
        OlympiadObserver {
            return_pos,
            arena: arena as i32,
        },
    );
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    set_observer_flags(world, player_oid, true);
    let instance = stadium::instance_of_stadium(world, arena);
    world
        .objects
        .add_components(&player_oid, InstanceId(instance));
    crate::game_loop::death::teleport_player(world, player_oid, x, y, z);
    send_to_client(world, client_id, sp::ex_olympiad_mode(3));
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// `setInvul` + `setInvisible`, leaving any other admin flag untouched.
fn set_observer_flags(world: &mut World, player_oid: i32, on: bool) {
    helpers::update_admin_flags(world, player_oid, |f| {
        f.invul = on;
        f.hidden = on;
    });
}

/// `updateZoneInfoForObservers`: every spectator of the stadium enters
/// observer mode again (`enterOlympiadObserverMode`: back to the stand, mode 3
/// re-sent) and gets the new pair's bars (`sendOlympiadInfo`). Round 23: the
/// port re-sent the bars only.
///
/// J, fixed: Java's loop over the instance's players `return`s at the first
/// one not observing, and by now the two fighters stand in the same instance,
/// so whether any spectator is refreshed depends on set order. Every
/// spectator is refreshed here, as the loop means (F259 had kept the bars
/// half).
pub(super) fn refresh_observers(world: &mut World, arena: usize) {
    let mut spectators = Vec::new();
    for oid in world.in_game_player_oids() {
        let watching = world
            .objects
            .get_component::<OlympiadObserver>(&oid)
            .is_some_and(|o| o.arena == arena as i32);
        if watching {
            spectators.push(oid);
        }
    }
    for oid in spectators {
        let Some(client_id) = helpers::client_for_player(world, oid) else {
            continue;
        };
        enter_observer(world, client_id, oid, arena);
        stadium::send_match_info(world, arena, oid);
    }
}

/// `Player.leaveOlympiadObserverMode`.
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
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    send_to_client(world, client_id, sp::ex_olympiad_mode(0));
    world.objects.remove_component::<InstanceId>(&player_oid);
    let (x, y, z) = observer.return_pos;
    // `teleToLocation(_lastLoc, true)`: the return is one of Java's four
    // scattering teleports.
    crate::game_loop::death::teleport_player_scattered(world, player_oid, x, y, z);
    if !helpers::is_gm(world, player_oid) {
        set_observer_flags(world, player_oid, false);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// A spectator who logs out is saved where they came from.
pub(super) fn on_leave_world(world: &mut World, player_oid: i32) {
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
    super::matches::leave_stadium_to(world, player_oid, Some(observer.return_pos));
}

/// Whether the player is currently spectating a match.
pub(crate) fn is_observing(world: &World, player_oid: i32) -> bool {
    world.objects.has_component::<OlympiadObserver>(&player_oid)
}
