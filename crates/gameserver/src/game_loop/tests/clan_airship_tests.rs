//! Clan airships (`ControllableAirShip`, `AirShipManager`,
//! `AirShipController`, `AirshipAction`, `MoveToLocationAirShip`,
//! `RefuelAirship`, Lekon), from Salvation's Java.

use super::*;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::space::airships::{self, AirShip};
use crate::game_loop::space::clan_airships::{self, DOCKS, LICENSE, STARSTONE};
use crate::model::boat::InVehicle;
use crate::network::server_packets::sm_ids;

pub(super) const LEADER: i32 = 3001;
const CLAN: i32 = 700;
/// Keucereus North: dock 2.
const NORTH: usize = 2;
const STONE_OID: i32 = 90_001;
const LICENSE_OID: i32 = 90_002;
pub(super) const SHIP_INFO: i16 = 0x61;
const STOP_MOVE: i16 = 0x67;
const TELEPORT_LIST: i16 = 0x9B;

pub(super) struct Fixture {
    pub(super) world: World,
    pub(super) rx: UnboundedReceiver<bytes::Bytes>,
    db: db::CmdRx,
    controller: i32,
}

pub(super) fn fixture() -> Fixture {
    let (mut world, db, _) = combat_test_world();
    world.data.zone_data = crate::data::zone_data::ZoneData::load_from(crate::data::DIST_GAME);
    for id in [DOCKS[NORTH].npc_id, 32557, 32627] {
        let t = dist::npcs().get(id).unwrap().clone();
        world.data.npc_data.insert_for_test(t);
    }
    for id in [STARSTONE, 13278, LICENSE] {
        let t = dist::items().get(id).unwrap().clone();
        world.data.item_data.insert_for_test(t);
    }
    for id in [2647, 2648] {
        let s = dist::skills().get(id, 1).unwrap().clone();
        world.data.skill_data.insert_for_test(s);
    }
    let (ox, oy, oz) = DOCKS[NORTH].oust;
    let controller =
        crate::game_loop::npc::spawn_npc_at(&mut world, DOCKS[NORTH].npc_id, ox, oy, oz, 0)
            .unwrap();
    let rx = ingame_caster(&mut world, 1, LEADER, ox, oy);
    let mut clan = test_clan(CLAN, LEADER);
    clan.members.push(clan_leader(LEADER));
    world.clans.insert(CLAN, clan);
    if let Some(p) = world.objects.get_component_mut::<Player>(&LEADER) {
        p.clan_id = CLAN;
        p.clan_leader = true;
        p.clan_privs = model::clan::ALL_CLAN_PRIVILEGES;
    }
    Fixture {
        world,
        rx,
        db,
        controller,
    }
}

fn event(f: &mut Fixture, event: &str) -> Option<String> {
    let npc = f.controller;
    clan_airships::on_controller_event(&mut f.world, NORTH, LEADER, npc, event)
}

pub(super) fn ship_state(world: &World, ship: i32) -> AirShip {
    world
        .objects
        .get_component::<AirShip>(&ship)
        .unwrap()
        .clone()
}

fn the_ship(world: &World) -> Option<i32> {
    world
        .air_ships
        .iter()
        .copied()
        .find(|s| ship_state(world, *s).owner_id != 0)
}

/// Run the world until `done` holds, collecting what the leader was sent.
fn run_until(f: &mut Fixture, mut done: impl FnMut(&World) -> bool) -> Vec<Vec<u8>> {
    let mut seen = Vec::new();
    for _ in 0..100_000 {
        if done(&f.world) {
            return seen;
        }
        advance_ticks(&mut f.world, 1);
        seen.extend(drain(&mut f.rx));
    }
    panic!("never happened");
}

fn licensed(f: &mut Fixture) {
    f.world.air_ship_licenses.insert(CLAN, 600);
}

/// Summon, and wait until the ship has docked.
pub(super) fn summoned_and_docked(f: &mut Fixture) -> i32 {
    licensed(f);
    give_item(&mut f.world, LEADER, STONE_OID, STARSTONE, 5);
    event(f, "summon");
    let ship = the_ship(&f.world).expect("summoned");
    run_until(f, |w| {
        w.air_ship_docks[NORTH].docked == Some(ship) && !airships::is_moving(w, ship)
    });
    ship
}

fn walk_on_deck(f: &mut Fixture, ship: i32, to: (i32, i32, i32)) {
    let mut w = PacketWriter::new();
    for v in [ship, to.0, to.1, to.2, 0, 0, 0] {
        w.write_i32(v);
    }
    on_packet(&mut f.world, 1, ex_packet(0x20, &w.into_bytes()));
}

fn steer(f: &mut Fixture, command: i32, p1: i32, p2: i32) {
    let mut w = PacketWriter::new();
    for v in [command, p1, p2] {
        w.write_i32(v);
    }
    on_packet(&mut f.world, 1, ex_packet(0x35, &w.into_bytes()));
}

/// Aboard, at the helm, holding it.
pub(super) fn captain(f: &mut Fixture, ship: i32) {
    event(f, "board");
    walk_on_deck(f, ship, (0x16e, 0, 0x6b));
    clan_airships::airship_action(&mut f.world, LEADER, 1);
    assert_eq!(ship_state(&f.world, ship).captain, LEADER);
}

#[test]
fn the_dock_data_passes_java_s_validity_check() {
    let f = fixture();
    for d in &DOCKS {
        let zone = f.world.data.zone_data.by_id(d.zone_id).expect("dock zone");
        let last = d.arrival.last().unwrap();
        assert!(
            zone.contains(last.x, last.y, last.z),
            "{} arrives in its dock",
            d.name
        );
        let out = d.depart.last().unwrap();
        assert!(
            !zone.contains(out.x, out.y, out.z),
            "{} departs out of it",
            d.name
        );
        assert_eq!(d.teleports.len(), d.fuel.len(), "{}", d.name);
    }
}

#[test]
fn registering_a_license() {
    let mut f = fixture();
    drain(&mut f.rx);
    event(&mut f, "register");
    let out = drain(&mut f.rx);
    let need = out
        .iter()
        .find(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p)
                    == sm_ids::AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_YOU_DON_T_HAVE_ENOUGH_S1
        })
        .expect("refused without the licence item");
    assert!(
        need.windows(4).any(|w| w == LICENSE.to_le_bytes()),
        "F56: it names the licence, not the Energy Star Stone"
    );
    assert!(!f.world.air_ship_licenses.contains_key(&CLAN));

    give_item(&mut f.world, LEADER, LICENSE_OID, LICENSE, 1);
    drain_db(&mut f.db);
    event(&mut f, "register");
    assert_eq!(f.world.air_ship_licenses.get(&CLAN), Some(&600));
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::THE_AIRSHIP_SUMMON_LICENSE_HAS_BEEN_ENTERED_YOUR_CLAN_CAN_NOW_SUMMON_THE_AIRSHIP
    ));
    assert!(drain_db(&mut f.db).iter().any(|c| matches!(
        c,
        db::DbCommand::SaveAirShip {
            owner_id: CLAN,
            fuel: 600
        }
    )));

    event(&mut f, "register");
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::THE_AIRSHIP_SUMMON_LICENSE_HAS_ALREADY_BEEN_ACQUIRED
    ));
}

#[test]
fn a_small_clan_cannot_register() {
    let mut f = fixture();
    f.world.clans.get_mut(&CLAN).unwrap().level = 4;
    give_item(&mut f.world, LEADER, LICENSE_OID, LICENSE, 1);
    drain(&mut f.rx);
    event(&mut f, "register");
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::IN_ORDER_TO_ACQUIRE_AN_AIRSHIP_THE_CLAN_S_LEVEL_MUST_BE_LEVEL_5_OR_ABOVE
    ));
}

#[test]
fn summoning_flies_in_docks_and_leaves_after_five_minutes() {
    let mut f = fixture();
    drain(&mut f.rx);
    event(&mut f, "summon");
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::AN_AIRSHIP_CANNOT_BE_SUMMONED_BECAUSE_EITHER_YOU_HAVE_NOT_REGISTERED_YOUR_AIRSHIP_LICENSE_OR_THE_AIRSHIP_HAS_NOT_YET_BEEN_SUMMONED
    ));
    let ship = summoned_and_docked(&mut f);
    assert_eq!(item_count(&f.world, LEADER, STARSTONE), 0);
    let a = ship_state(&f.world, ship);
    assert_eq!(
        (a.dock_id, a.oust),
        (DOCKS[NORTH].zone_id, DOCKS[NORTH].oust)
    );

    // Another summon at the same dock.
    drain(&mut f.rx);
    event(&mut f, "summon");
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::THE_CLAN_OWNED_AIRSHIP_ALREADY_EXISTS
    ));

    // Five minutes later the empty ship takes off, and the dock is free.
    run_until(&mut f, |w| w.air_ship_docks[NORTH].docked.is_none());
    assert!(!f.world.air_ship_docks[NORTH].busy);
    // Empty and away from a dock, it is gone at the next check.
    run_until(&mut f, |w| {
        w.air_ships.iter().all(|s| ship_state(w, *s).owner_id == 0)
    });
}

#[test]
fn taking_the_helm() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    event(&mut f, "board");
    drain(&mut f.rx);
    clan_airships::airship_action(&mut f.world, LEADER, 1);
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::YOU_CANNOT_CONTROL_BECAUSE_YOU_ARE_TOO_FAR
    ));
    assert_eq!(ship_state(&f.world, ship).captain, 0);

    walk_on_deck(&mut f, ship, (0x16e, 0, 0x6b));
    f.world
        .objects
        .get_component_mut::<Player>(&LEADER)
        .unwrap()
        .sitting = true;
    clan_airships::airship_action(&mut f.world, LEADER, 1);
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::YOU_CANNOT_CONTROL_THE_HELM_WHILE_IN_A_SITTING_POSITION
    ));
    f.world
        .objects
        .get_component_mut::<Player>(&LEADER)
        .unwrap()
        .sitting = false;

    clan_airships::airship_action(&mut f.world, LEADER, 1);
    assert_eq!(ship_state(&f.world, ship).captain, LEADER);
    let out = drain(&mut f.rx);
    let info = out
        .iter()
        .find(|p| is_ex(p, SHIP_INFO))
        .expect("ExAirShipInfo");
    assert_eq!(
        i32::from_le_bytes(info[23..27].try_into().unwrap()),
        LEADER,
        "the captain"
    );

    // "Exit Airship" from the helm only lets go of it.
    clan_airships::airship_action(&mut f.world, LEADER, 4);
    assert_eq!(ship_state(&f.world, ship).captain, 0);
    assert!(f.world.objects.has_component::<InVehicle>(&LEADER));
    // Docked, a second time gets the rider off.
    clan_airships::airship_action(&mut f.world, LEADER, 4);
    assert!(!f.world.objects.has_component::<InVehicle>(&LEADER));
}

#[test]
fn a_dock_destination_costs_fuel_and_jumps() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    drain(&mut f.rx);
    clan_airships::airship_action(&mut f.world, LEADER, 3);
    let out = drain(&mut f.rx);
    let list = out
        .iter()
        .find(|p| is_ex(p, TELEPORT_LIST))
        .expect("the destinations");
    assert_eq!(
        i32::from_le_bytes(list[3..7].try_into().unwrap()),
        100,
        "Keucereus' location id"
    );
    assert_eq!(i32::from_le_bytes(list[7..11].try_into().unwrap()), 3);

    // Seed of Destruction: entry 1 (fuel 100).
    let fuel = ship_state(&f.world, ship).fuel;
    steer(&mut f, 4, 1, 0);
    assert_eq!(ship_state(&f.world, ship).fuel, fuel - 100);
    run_until(&mut f, |w| {
        ship_state(w, ship).path.is_none() && !airships::is_moving(w, ship)
    });
    let at = maybe_position(&f.world, ship).unwrap();
    assert_eq!((at.x, at.y, at.z), (-235693, 248843, 5100));
    assert!(
        f.world.air_ship_docks[NORTH].docked.is_none(),
        "it left its dock"
    );
    let me = maybe_position(&f.world, LEADER).unwrap();
    assert_eq!((me.x, me.y), (at.x, at.y), "the captain came along");

    // Too little fuel for another.
    f.world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .unwrap()
        .fuel = 10;
    f.world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .unwrap()
        .dock_id = DOCKS[NORTH].zone_id;
    drain(&mut f.rx);
    steer(&mut f, 4, 1, 0);
    assert!(has_sm(
        &drain(&mut f.rx),
        sm_ids::YOUR_AIRSHIP_CANNOT_TELEPORT_BECAUSE_DUE_TO_LOW_FUEL
    ));
}

#[test]
fn steering_turning_and_stopping_mid_flight() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    // Docked, the helm does not steer.
    steer(&mut f, 2, 0, 0);
    assert!(!airships::is_moving(&f.world, ship));
    // Off the dock: take the first destination (no fuel), then steer.
    steer(&mut f, 4, -1, 0);
    run_until(&mut f, |w| {
        ship_state(w, ship).path.is_none() && !airships::is_moving(w, ship)
    });
    let start = maybe_position(&f.world, ship).unwrap();
    steer(&mut f, 0, start.x - 2800, start.y);
    assert!(airships::is_moving(&f.world, ship));
    advance_ticks(&mut f.world, 50); // 5 s at 280: 1400 units
    drain(&mut f.rx);
    steer(&mut f, 1, 0, 0);
    let out = drain(&mut f.rx);
    assert!(out.iter().any(|p| is_ex(p, STOP_MOVE)));
    let at = maybe_position(&f.world, ship).unwrap();
    assert!(
        (at.x - (start.x - 1400)).abs() <= 30,
        "stopped half way: {}",
        at.x
    );
    assert!(!airships::is_moving(&f.world, ship));
    // Up: 300 higher.
    steer(&mut f, 2, 0, 0);
    run_until(&mut f, |w| !airships::is_moving(w, ship));
    assert_eq!(maybe_position(&f.world, ship).unwrap().z, start.z + 300);
    // A point east of Gracia's edge is ignored.
    steer(&mut f, 0, -166000, start.y);
    assert!(!airships::is_moving(&f.world, ship));
}

#[test]
fn landing_with_riders_sets_them_down_and_keeps_the_fuel() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    steer(&mut f, 4, -1, 0);
    run_until(&mut f, |w| {
        ship_state(w, ship).path.is_none() && !airships::is_moving(w, ship)
    });
    f.world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .unwrap()
        .fuel = 321;
    drain_db(&mut f.db);
    // Fly back into the North dock.
    let land = DOCKS[NORTH].arrival[1];
    steer(&mut f, 0, land.x, land.y);
    run_until(&mut f, |w| !w.air_ships.contains(&ship));
    assert!(!f.world.objects.has_component::<InVehicle>(&LEADER));
    let me = maybe_position(&f.world, LEADER).unwrap();
    assert_eq!((me.x, me.y), (DOCKS[NORTH].oust.0, DOCKS[NORTH].oust.1));
    assert!(f.world.air_ship_docks[NORTH].docked.is_none());
    // F55: the ship's own fuel is stored, not the licence's old value.
    assert_eq!(f.world.air_ship_licenses.get(&CLAN), Some(&321));
    assert!(drain_db(&mut f.db).iter().any(|c| matches!(
        c,
        db::DbCommand::SaveAirShip {
            owner_id: CLAN,
            fuel: 321
        }
    )));
}

#[test]
fn fuel_burns_and_an_empty_tank_crawls() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    event(&mut f, "board");
    f.world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .unwrap()
        .fuel = 45;
    drain(&mut f.rx);
    let before = f.world.tick;
    let seen = run_until(&mut f, |w| ship_state(w, ship).fuel < 45);
    assert!(f.world.tick - before <= 600);
    assert_eq!(ship_state(&f.world, ship).fuel, 35);
    assert!(has_sm(
        &seen,
        sm_ids::THE_AIRSHIP_S_FUEL_EP_WILL_SOON_RUN_OUT
    ));

    let mut a = ship_state(&f.world, ship);
    assert_eq!(a.move_speed(), 280.0);
    a.fuel = 0;
    assert_eq!(
        a.move_speed(),
        280.0,
        "docked, an empty tank does not matter"
    );
    a.dock_id = 0;
    assert_eq!(a.move_speed(), 14.0);
}

#[test]
fn energy_star_stones_refuel_from_on_board() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    give_item(&mut f.world, LEADER, STONE_OID, STARSTONE, 3);
    // Not aboard: the condition refuses.
    items::handle_use_item(&mut f.world, 1, &use_item_body(STONE_OID));
    assert_eq!(item_count(&f.world, LEADER, STARSTONE), 3);

    event(&mut f, "board");
    f.world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .unwrap()
        .fuel = 500;
    drain(&mut f.rx);
    items::handle_use_item(&mut f.world, 1, &use_item_body(STONE_OID));
    advance_ticks(&mut f.world, 20);
    assert_eq!(
        ship_state(&f.world, ship).fuel,
        525,
        "the stone fuels, other skills stay barred"
    );
    assert_eq!(item_count(&f.world, LEADER, STARSTONE), 2);

    // No room for 25 more.
    f.world
        .objects
        .get_component_mut::<AirShip>(&ship)
        .unwrap()
        .fuel = 590;
    items::handle_use_item(&mut f.world, 1, &use_item_body(STONE_OID));
    advance_ticks(&mut f.world, 20);
    assert_eq!(ship_state(&f.world, ship).fuel, 590);
    assert_eq!(item_count(&f.world, LEADER, STARSTONE), 2);
}

/// Whether an html page sent to the player says `text` (UTF-16 on the wire).
fn says(out: &[Vec<u8>], text: &str) -> bool {
    let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    out.iter()
        .any(|p| p.windows(wide.len()).any(|w| w == wide.as_slice()))
}

#[test]
fn lekon_sells_the_license() {
    let mut f = fixture();
    let me = maybe_position(&f.world, LEADER).unwrap();
    let npc =
        crate::game_loop::npc::spawn_npc_at(&mut f.world, 32557, me.x, me.y, me.z, 0).unwrap();
    f.world
        .objects
        .add_components(&LEADER, crate::model::components::player::LastFolkNpc(npc));
    let licence = |f: &mut Fixture| {
        crate::game_loop::client::bypass::handle_request_bypass_to_server(
            &mut f.world,
            1,
            &bypass_body("Script Lekon licence"),
        );
        drain(&mut f.rx)
    };
    f.world.data.root = crate::data::DIST_GAME.to_string();
    drain(&mut f.rx);
    assert!(
        says(&licence(&mut f), "enough Energy Star Stones"),
        "no stones"
    );
    give_item(&mut f.world, LEADER, STONE_OID, STARSTONE, 10);
    licence(&mut f);
    assert_eq!(
        (
            item_count(&f.world, LEADER, STARSTONE),
            item_count(&f.world, LEADER, LICENSE)
        ),
        (0, 1)
    );
    assert!(says(
        &licence(&mut f),
        "already have a Airship Summon License"
    ));
    f.world
        .objects
        .get_component_mut::<Player>(&LEADER)
        .unwrap()
        .clan_leader = false;
    assert!(says(&licence(&mut f), "Only a Clan Leader"));
}

#[test]
fn nottingale_sends_those_without_a_ship_to_lekon() {
    let mut f = fixture();
    f.world.data.root = crate::data::DIST_GAME.to_string();
    let me = maybe_position(&f.world, LEADER).unwrap();
    let npc =
        crate::game_loop::npc::spawn_npc_at(&mut f.world, 32627, me.x, me.y, me.z, 0).unwrap();
    f.world
        .objects
        .add_components(&LEADER, crate::model::components::player::LastFolkNpc(npc));
    let ask = |f: &mut Fixture, page: &str| {
        crate::game_loop::client::bypass::handle_request_bypass_to_server(
            &mut f.world,
            1,
            &bypass_body(&format!("Script Nottingale {page}")),
        );
        drain(&mut f.rx)
    };
    drain(&mut f.rx);
    let out = ask(&mut f, "32627-02.html");
    assert!(says(&out, "go meet Engineer Lekon"));
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::RADAR_CONTROL)
    );

    licensed(&mut f);
    assert!(says(&ask(&mut f, "32627-02.html"), "chief enemies"));
    // While the clan's ship is out, it is Lekon again.
    clan_airships::spawn(&mut f.world, CLAN, DOCKS[NORTH].spawn);
    assert!(says(
        &ask(&mut f, "32627-02.html"),
        "go meet Engineer Lekon"
    ));
}
