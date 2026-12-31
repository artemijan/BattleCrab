//! `bypasshandlers/Observation` — the Broadcasting Tower's spectator seats, and
//! `Player.enterObserverMode` / `leaveObserverMode` behind them.
//!
//! A tower sells a view: pay the fee, get teleported to a fixed camera point
//! and put into free-look mode until the client asks to come back. Java uses it
//! for three things — the Coliseum stands, the nine castle siege overlooks, and
//! the Oracle Dusk/Dawn galleries — all off one table of 31 positions.
//!
//! Exactly one `BroadcastingTower` npc ships (31031). Its htmls under
//! `data/html/observation/` bind all three verbs: `observe 18`-`20` (the
//! Coliseum), `observeSiege 0`-`17` (the castle overlooks, refused outside a
//! running siege) and `observeOracle 21`-`30` (the Dusk/Dawn galleries).
//!
//! This is the **plain** observer mode, not the Olympiad's
//! (`olympiad::observer`). Java keeps one `_observerMode` flag for both but two
//! enter/leave pairs and two client packets, so the port keeps two components
//! for the same reason — the Olympiad viewer is scoped into a match instance
//! and answers `ExOlympiadMode`, this one is not and answers `ObservationMode`.

use crate::game_loop::helpers::{
    send_action_failed, send_message, send_sm_bare_to_client, send_to_client,
};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::components::player::Observing;
use network::server_packets::{self, sm_ids};

/// Java's `LOCATIONS` table: `(x, y, z, cost)`. The index is the bypass's
/// second token, so the order is load-bearing — a shifted row sells the wrong
/// view.
const LOCATIONS: &[(i32, i32, i32, i64)] = &[
    // Gludio
    (-18347, 114_000, -2360, 500),
    (-18347, 113_255, -2447, 500),
    // Dion
    (22321, 155_785, -2604, 500),
    (22321, 156_492, -2627, 500),
    // Giran
    (112_000, 144_864, -2445, 500),
    (112_657, 144_864, -2525, 500),
    // Innadril
    (116_260, 244_600, -775, 500),
    (116_260, 245_264, -721, 500),
    // Oren
    (78100, 36950, -2242, 500),
    (78744, 36950, -2244, 500),
    // Aden
    (147_457, 9601, -233, 500),
    (147_457, 8720, -252, 500),
    // Goddard
    (147_542, -43543, -1328, 500),
    (147_465, -45259, -1328, 500),
    // Rune
    (20598, -49113, -300, 500),
    (18702, -49150, -600, 500),
    // Schuttgart
    (77541, -147_447, 353, 500),
    (77541, -149_245, 353, 500),
    // Coliseum — indexes 18, 19, 20, the only three this dist's htmls bind.
    (148_416, 46724, -3000, 80),
    (149_500, 46724, -3000, 80),
    (150_511, 46724, -3000, 80),
    // Dusk (Seven Signs)
    (-77200, 88500, -4800, 500),
    (-75320, 87135, -4800, 500),
    (-76840, 85770, -4800, 500),
    (-76840, 85770, -4800, 500),
    (-79950, 85165, -4800, 500),
    // Dawn (Seven Signs)
    (-79185, 112_725, -4300, 500),
    (-76175, 113_330, -4300, 500),
    (-74305, 111_965, -4300, 500),
    (-75915, 110_600, -4300, 500),
    (-78930, 110_005, -4300, 500),
];

/// `Observation.useBypass`. `verb` is already lower-cased by the bypass router.
pub(crate) fn handle_bypass(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    npc_object_id: i32,
    verb: &str,
    args: &str,
) {
    // `if (!(target instanceof BroadcastingTower)) return false` — the seats
    // are the tower's, and a bypass forged at another NPC buys nothing.
    if !crate::game_loop::npc::is_of_type(world, npc_object_id, "BroadcastingTower") {
        return;
    }
    // A summon would be left behind by the teleport.
    if crate::game_loop::servitor::first_servitor(world, player_oid).is_some()
        || crate::game_loop::servitor::pet_of(world, player_oid).is_some()
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_OBSERVE_A_SIEGE_WITH_A_PET_OR_SERVITOR_SUMMONED,
        );
        return;
    }
    if world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(data::model::Player::is_registered_on_event)
    {
        send_message(world, client_id, "Cannot use while registered on an event.");
        return;
    }

    // `Integer.parseInt(command.split(" ")[1])` — Java logs and bails on a
    // non-numeric tail, and range-checks the index against the table.
    let Some(param) = args
        .split_whitespace()
        .next()
        .and_then(|a| a.parse::<usize>().ok())
    else {
        return;
    };
    let Some(&(x, y, z, cost)) = LOCATIONS.get(param) else {
        return;
    };

    if verb == "observesiege"
        && crate::game_loop::siege::active_siege_residence_at(world, x, y, z).is_none()
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::OBSERVATION_IS_ONLY_POSSIBLE_DURING_A_SIEGE,
        );
        return;
    }

    do_observe(world, client_id, player_oid, x, y, z, cost);
}

/// Java's `doObserve`: charge the fee, and only on success enter the mode.
/// `ActionFailed` goes out either way — the click is answered whether or not
/// the player could afford it.
fn do_observe(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    x: i32,
    y: i32,
    z: i32,
    cost: i64,
) {
    // `reduceAdena(FEE, cost, npc, true)`: "not enough adena" when short, the
    // inventory update and "$s1 Adena disappeared" when paid.
    if crate::game_loop::character::inventory::reduce_adena(world, client_id, player_oid, cost) {
        enter_observer_mode(world, client_id, player_oid, x, y, z);
        // `player.sendItemList(false)` — the fee left the bag.
        crate::game_loop::items::handle_request_item_list(world, client_id);
    }
    send_action_failed(world, client_id);
}

/// `Player.enterObserverMode(loc)`: `setLastLocation`, Hide comes off,
/// `setObserving(true)` (target dropped, invulnerable, invisible), then
/// `ObservationMode`, the teleport and `UserInfo`. Left: `setBlockActions`,
/// whose gates the observer's own checks (`Action`, `useMagic`) cover.
fn enter_observer_mode(world: &mut World, client_id: u32, player_oid: i32, x: i32, y: i32, z: i32) {
    // `setLastLocation()` — where `leaveObserverMode` puts them back.
    let Some(here) = maybe_position(world, player_oid) else {
        return;
    };
    world.objects.add_components(
        &player_oid,
        Observing {
            return_pos: (here.x, here.y, here.z),
        },
    );
    crate::game_loop::skills::effects::expire_buffs_where(world, player_oid, |_, b| {
        b.abnormal_type == "HIDE"
    });
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    crate::game_loop::helpers::update_admin_flags(world, player_oid, |f| {
        f.invul = true;
        f.hidden = true;
    });
    send_to_client(world, client_id, server_packets::observation_mode(x, y, z));
    crate::game_loop::death::teleport_player(world, player_oid, x, y, z);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// `ObserverReturn` (0xC1) → `Player.leaveObserverMode`: back to where they
/// started, out of free-look, and (a GM excepted) visible and vulnerable
/// again.
///
/// A player who is not observing is ignored, exactly as Java's
/// `if (player.inObserverMode())` guard does — which matters because the
/// Olympiad viewer answers a *different* packet and must not be dropped by
/// this one.
pub(crate) fn handle_observer_return(world: &mut World, client_id: u32, player_oid: i32) {
    let Some(observing) = world
        .objects
        .get_component::<Observing>(&player_oid)
        .copied()
    else {
        return;
    };
    world.objects.remove_component::<Observing>(&player_oid);
    let (x, y, z) = observing.return_pos;
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    crate::game_loop::death::teleport_player(world, player_oid, x, y, z);
    send_to_client(
        world,
        client_id,
        server_packets::observation_return(x, y, z),
    );
    if !crate::game_loop::helpers::is_gm(world, player_oid) {
        crate::game_loop::helpers::update_admin_flags(world, player_oid, |f| {
            f.invul = false;
            f.hidden = false;
        });
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// Java `Player.inObserverMode()` for the plain flavour.
pub(crate) fn is_observing(world: &World, player_oid: i32) -> bool {
    world.objects.has_component::<Observing>(&player_oid)
}

/// Whether the player is a spectator, here or of the Olympiad, who may not do
/// what they asked for; they are told so.
pub(crate) fn refuse_spectator(world: &World, client_id: u32, player_oid: i32) -> bool {
    let refused = is_observing(world, player_oid)
        || crate::game_loop::olympiad::is_observing(world, player_oid);
    if refused {
        crate::game_loop::helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::OBSERVERS_CANNOT_PARTICIPATE,
            &[],
        );
    }
    refused
}

/// `BroadcastingTower.showChatWindow`: the tower's own pages under
/// `data/html/observation/`, the `-Oracle` set for a tower standing within 50
/// (2D) of one of the four Oracle spots. The port showed the generic
/// `default/` page (missing, so `npcdefault.htm`), and the `observe` links
/// were out of reach.
pub(crate) fn tower_page(world: &World, npc_oid: i32, template_id: i32, value: i32) -> String {
    const ORACLE: [(i32, i32); 4] = [
        (-79884, 86529),
        (-78858, 111_358),
        (-76973, 87136),
        (-75850, 111_968),
    ];
    let oracle =
        crate::game_loop::space::position::maybe_position(world, npc_oid).is_some_and(|p| {
            ORACLE.iter().any(|&(x, y)| {
                let (dx, dy) = (i64::from(p.x - x), i64::from(p.y - y));
                dx * dx + dy * dy <= 50 * 50
            })
        });
    match (oracle, value) {
        (true, 0) => format!("observation/{template_id}-Oracle.htm"),
        (true, v) => format!("observation/{template_id}-Oracle-{v}.htm"),
        (false, 0) => format!("observation/{template_id}.htm"),
        (false, v) => format!("observation/{template_id}-{v}.htm"),
    }
}
