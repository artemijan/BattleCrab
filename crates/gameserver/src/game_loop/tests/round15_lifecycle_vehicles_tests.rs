//! Round 15 parity audit: server lifecycle, login link, vehicles, schedules
//! (`docs/salvation/parity-audit-2026-12-24-round15-lifecycle-vehicles.md`).

use super::*;

use crate::game_loop::space::boats;
use data::model::boat::{RouteDef, VehiclePathPoint};
use data::model::components::space::Position;
use network::loginlink::status;
use network::server_packets::{opcodes, sm_ids};

/// `text` as the UTF-16LE bytes `write_string` puts on the wire (no
/// terminator), to look for inside a packet.
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// The `$s1` int of a one-parameter `SystemMessage` (opcode, i16 id, u8
/// count, u8 type, i32 value).
fn sm_int(p: &[u8]) -> i32 {
    i32::from_le_bytes([p[5], p[6], p[7], p[8]])
}

/// Every `SERVER_LIST_STATUS` value pushed over the login link, in order.
fn pushed_statuses(link_rx: &mut UnboundedReceiver<LoginLinkCommand>) -> Vec<i32> {
    drain_rx(link_rx)
        .into_iter()
        .filter_map(|c| match c {
            LoginLinkCommand::ServerStatus { attrs } => attrs
                .iter()
                .find(|(a, _)| *a == status::SERVER_LIST_STATUS)
                .map(|&(_, v)| v),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Shutdown
// ---------------------------------------------------------------------------

/// `Shutdown.sendServerQuit` is system message 1 with the seconds as its
/// `$s1`, at the start and at each mark; nothing more is said at 0.
#[test]
fn the_countdown_speaks_in_system_message_1_and_is_silent_at_zero() {
    let (mut world, _db, _db_rx, _link_rx) = admin_world();
    let mut rx = ingame_player(&mut world, 1, 9501, 0, 0, 0);
    drain(&mut rx);

    crate::game_loop::admin::begin_shutdown(&mut world, 12, false);
    let start: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .collect();
    assert_eq!(start.len(), 1);
    assert_eq!(
        sm_id(&start[0]),
        sm_ids::THE_SERVER_WILL_BE_COMING_DOWN_IN_S1_SEC_PLEASE_FIND_A_SAFE_PLACE_TO_LOG_OUT
    );
    assert_eq!(sm_int(&start[0]), 12);

    advance_ticks(&mut world, 125);
    let marks: Vec<i32> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .map(|p| sm_int(&p))
        .collect();
    assert_eq!(
        marks,
        vec![10, 5, 4, 3, 2, 1],
        "the marks, and no line at 0"
    );
}

/// With a minute or less to go the server is listed as down on the login
/// server; an abort lists it as it was (GM-only here), says so as an
/// announcement naming the mode, and does not open a GM-only server.
#[test]
fn the_last_minute_lists_the_server_down_and_an_abort_restores_it() {
    let (mut world, _db, _db_rx, mut link_rx) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 9502, 100);
    world.cfg.general.server_gm_only = true;
    world.login.server_status = status::STATUS_GM_ONLY;
    drain(&mut gm_rx);
    drain_rx(&mut link_rx);

    crate::game_loop::admin::begin_shutdown(&mut world, 90, true);
    assert!(
        pushed_statuses(&mut link_rx).is_empty(),
        "90 s out: still open"
    );
    advance_ticks(&mut world, 310);
    assert_eq!(pushed_statuses(&mut link_rx), vec![status::STATUS_DOWN]);
    assert_eq!(world.login.server_status, status::STATUS_DOWN);

    drain(&mut gm_rx);
    on_packet(&mut world, 1, build_admin("server_abort"));
    assert!(world.pending_shutdown.is_none());
    assert_eq!(
        pushed_statuses(&mut link_rx),
        vec![status::STATUS_GM_ONLY],
        "back to GM-only, not opened to everyone"
    );
    let said = drain(&mut gm_rx);
    assert!(
        said.iter().any(|p| p[0] == opcodes::SAY2
            && contains(
                p,
                &utf16("Server aborts restarting and continues normal operation!")
            )),
        "the abort is announced, naming the mode"
    );
}

/// A countdown started over a running one replaces it: the old one's beats
/// say nothing.
#[test]
fn a_replaced_countdown_does_not_keep_beating() {
    let (mut world, _db, _db_rx, _link_rx) = admin_world();
    let mut rx = ingame_player(&mut world, 1, 9503, 0, 0, 0);

    crate::game_loop::admin::begin_shutdown(&mut world, 35, false);
    advance_ticks(&mut world, 20);
    crate::game_loop::admin::begin_shutdown(&mut world, 300, false);
    drain(&mut rx);
    // The first countdown's 30 s mark would have fallen here.
    advance_ticks(&mut world, 100);
    assert_eq!(
        count_system_messages(&drain(&mut rx)),
        0,
        "no beat from the replaced countdown"
    );
}

// ---------------------------------------------------------------------------
// Login link
// ---------------------------------------------------------------------------

/// `AuthResponse`: the login server is told who is in game here.
#[test]
fn registration_reports_the_players_in_game() {
    let (mut world, _db, _db_rx, mut link_rx) = test_world();
    let _rx = ingame_player(&mut world, 1, 9504, 0, 0, 0);
    drain_rx(&mut link_rx);

    crate::game_loop::net::handle_login_link_event(
        &mut world,
        network::loginlink::LoginLinkEvent::Registered {
            server_id: 1,
            server_name: "Bartz".to_string(),
        },
    );
    let sent = drain_rx(&mut link_rx);
    assert!(
        sent.iter().any(
            |c| matches!(c, LoginLinkCommand::PlayerInGame { accounts } if accounts == &["bob".to_string()])
        ),
        "PlayerInGame for the account in game"
    );
}

/// `doKickPlayer` for an account that is not in game only answers
/// `PlayerLogout`; a client of that account still waiting on its auth keeps
/// waiting.
#[test]
fn a_kick_for_an_account_not_in_game_leaves_its_waiting_client() {
    let (mut world, _db, _db_rx, mut link_rx) = test_world();
    world.login.waiting.insert(
        "alice".to_string(),
        crate::game_loop::world::WaitingClient {
            client_id: 7,
            session_key: SessionKey::new(1, 2, 3, 4),
        },
    );
    crate::game_loop::net::handle_login_link_event(
        &mut world,
        network::loginlink::LoginLinkEvent::KickPlayer {
            account: "alice".to_string(),
        },
    );
    assert!(world.login.waiting.contains_key("alice"));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerLogout { .. }
    ));
}

// ---------------------------------------------------------------------------
// Ferries
// ---------------------------------------------------------------------------

fn point(x: i32, y: i32, starts_path: bool) -> VehiclePathPoint {
    VehiclePathPoint {
        x,
        y,
        z: -3600,
        move_speed: 200,
        rotation_speed: 800,
        dock: false,
        schedule: None,
        starts_path,
    }
}

fn vehicle_started_states(packets: &[Vec<u8>], boat: i32) -> Vec<i32> {
    packets
        .iter()
        .filter(|p| {
            p[0] == opcodes::VEHICLE_START && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == boat
        })
        .map(|p| i32::from_le_bytes([p[5], p[6], p[7], p[8]]))
        .collect()
}

/// `BoatAI.moveTo`: where one of the script's paths begins the stopped
/// ferry announces `VehicleStarted(1)`; between the points of a path it
/// does not.
#[test]
fn a_ferry_announces_vehicle_started_where_a_path_begins() {
    let (mut world, _db, _db_rx, _link_rx) = test_world();
    let mut rx = ingame_player(&mut world, 1, 9505, 1000, 1000, -3600);
    drain(&mut rx);
    let route = world.boat_routes.register(RouteDef {
        waypoints: vec![
            point(1200, 1000, true),
            point(1400, 1000, false),
            point(1000, 1000, false),
        ],
        schedules: vec![],
    });
    // Spawned mid-route (the last point is no dock): it sails for point 0.
    let boat = boats::spawn_boat(&mut world, route, 0);
    assert_eq!(vehicle_started_states(&drain(&mut rx), boat), vec![1]);
    // Point 0 → 1 continues the same path.
    advance_ticks(&mut world, 25);
    assert!(vehicle_started_states(&drain(&mut rx), boat).is_empty());
}

/// `Vehicle.updatePosition`: a ferry under way and its riders move along
/// the leg between waypoints, and a rider's region follows the ship.
#[test]
fn a_ferry_and_its_rider_move_along_the_leg() {
    let (mut world, _db, _db_rx, _link_rx) = test_world();
    let route = world.boat_routes.register(RouteDef {
        waypoints: vec![point(9000, 1000, true), point(1000, 1000, false)],
        schedules: vec![],
    });
    let boat = boats::spawn_boat(&mut world, route, 0);
    let _rx = ingame_player(&mut world, 1, 9506, 1000, 1000, -3600);
    world.objects.add_components(
        &9506,
        data::model::boat::InVehicle {
            boat_object_id: boat,
            seat_x: 0,
            seat_y: 0,
            seat_z: 0,
        },
    );
    // 8000 units at 200/s: 40 s. Halfway, both are near x 5000.
    advance_ticks(&mut world, 200);
    let bx = world.objects.get_component::<Position>(&boat).unwrap().x;
    let px = world.objects.get_component::<Position>(&9506).unwrap().x;
    let pz = world.objects.get_component::<Position>(&9506).unwrap().z;
    assert!((4800..=5200).contains(&bx), "the ferry is mid-leg at {bx}");
    assert_eq!(px, bx, "the rider is where the ferry is");
    assert_eq!(
        world
            .objects
            .get_component::<data::model::components::space::RegionCell>(&9506)
            .unwrap()
            .0,
        data::model::region::region_of(px, 1000, pz),
        "the rider's region went with the ship"
    );
}

/// The ferry faces its next waypoint by `calculateHeadingFrom` (+360°,
/// × 182.044444444, truncated): due south of east by a hair is 65535, not 0.
#[test]
fn a_ferry_faces_by_javas_heading_formula() {
    let (mut world, _db, _db_rx, _link_rx) = test_world();
    let route = world.boat_routes.register(RouteDef {
        waypoints: vec![point(100_000, 999, false), point(1000, 1000, false)],
        schedules: vec![],
    });
    let boat = boats::spawn_boat(&mut world, route, 0);
    let heading = world
        .objects
        .get_component::<Position>(&boat)
        .unwrap()
        .heading;
    assert_eq!(
        heading,
        data::model::movement::calculate_heading(99_000.0, -1.0)
    );
    assert_eq!(heading, 65535);
}

// ---------------------------------------------------------------------------
// PolygonTerritory, TimeUtil
// ---------------------------------------------------------------------------

/// `PolygonTerritory.getRandomPoint`: inside the polygon, the height rolled
/// in the zone's band.
#[test]
fn a_polygon_territory_point_is_inside_and_in_the_band() {
    use rand::SeedableRng;
    let mut rng = rand::rngs::StdRng::seed_from_u64(15);
    // A right triangle: half its bounding box is outside.
    let (xs, ys) = (vec![0, 1000, 0], vec![0, 0, 1000]);
    for _ in 0..50 {
        let (x, y, z) =
            crate::game_loop::npc::spawn::polygon_territory_point(&mut rng, &xs, &ys, -500, -400)
                .unwrap();
        assert!(x + y <= 1000, "({x}, {y}) is inside");
        assert!((-500..=-400).contains(&z));
    }
}

/// `TimeUtil.parseDuration`: weeks, months (30 days) and years (365) count
/// at this revision; no unit, or an unknown one, is an error.
#[test]
fn durations_parse_every_unit_java_names() {
    use commons::util::parse_duration_ms;
    assert_eq!(parse_duration_ms("20secs"), Some(20_000));
    assert_eq!(parse_duration_ms("9MIN"), Some(540_000));
    assert_eq!(parse_duration_ms("2weeks"), Some(14 * 86_400_000));
    assert_eq!(parse_duration_ms("1month"), Some(30 * 86_400_000));
    assert_eq!(parse_duration_ms("1year"), Some(365 * 86_400_000));
    assert_eq!(parse_duration_ms("15"), None);
    assert_eq!(parse_duration_ms("mins"), None);
    assert_eq!(parse_duration_ms("5fortnights"), None);
}

/// `EnterWorld` → `sendClientTracert`: the five addresses the client sent,
/// the first its own, to the login server.
#[test]
fn entering_the_world_sends_the_clients_tracert() {
    let (mut world, _db, _db_rx, mut link_rx) = test_world();
    let (out_tx, _out_rx) = tokio::sync::mpsc::unbounded_channel();
    let bundle = Player::from_char(&world.data, &dummy_char(9507, "Tracer"));
    world.clients.insert(
        1,
        ClientSession::Entering(Box::new(get_test_session(1, out_tx, bundle))),
    );
    drain_rx(&mut link_rx);
    let mut body: Vec<u8> = (1..=20).collect();
    body.extend_from_slice(&[0; 84]);
    crate::game_loop::net::send_client_tracert(&mut world, 1, &body);
    let sent = drain_rx(&mut link_rx);
    assert!(sent.iter().any(|c| matches!(
        c,
        LoginLinkCommand::PlayerTracert { account, pc_ip, hops }
            if account == "bob" && pc_ip == "1.2.3.4" && hops[3] == "17.18.19.20"
    )));
}
