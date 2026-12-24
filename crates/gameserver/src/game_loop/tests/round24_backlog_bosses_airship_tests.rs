//! Round 24 backlog: the clan airship's flight against Salvation's Java —
//! `ControllableAirShipStat.getMoveSpeed` read on every movement update, and
//! `Vehicle.deleteMe`'s `stopMove` (`AirShip.stopMove` → `ExStopMoveAirShip`).

use super::*;
use crate::game_loop::space::airships::{self, AirShip};
use crate::game_loop::space::clan_airships;

const LEADER: i32 = 3001;
const CLAN: i32 = 700;
/// Open sky over Gracia, away from every dock zone.
const AT: (i32, i32, i32) = (-220_000, 240_000, 3000);
const STOP_MOVE: i16 = 0x67;

fn ship_state(world: &World, ship: i32) -> AirShip {
    world
        .objects
        .get_component::<AirShip>(&ship)
        .unwrap()
        .clone()
}

/// A clan airship with `fuel` and the leader aboard (an empty ship away from
/// a dock is gone at its first check), flying 28000 west (100 s at 280).
fn flying(fuel: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, _db, _) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, LEADER, AT.0, AT.1);
    world.air_ship_licenses.insert(CLAN, fuel);
    let ship = clan_airships::spawn(&mut world, CLAN, AT).unwrap();
    airships::add_passenger(&mut world, LEADER, ship);
    airships::fly_to(&mut world, ship, (AT.0 - 28_000, AT.1, AT.2));
    assert_eq!(ship_state(&world, ship).travel_ticks, 1000);
    (world, rx, ship)
}

#[test]
fn a_tank_running_dry_mid_flight_slows_the_rest_of_the_way() {
    let (mut world, _rx, ship) = flying(10);
    advance_ticks(&mut world, 100); // 10 s: 2800 units
    clan_airships::handle_consume_fuel(&mut world, ship);
    let a = ship_state(&world, ship);
    assert_eq!(a.fuel, 0);
    assert!((a.from.0 - (AT.0 - 2800)).abs() <= 30, "from {}", a.from.0);
    // The remaining 25200 at 5% of 280 (14 a second): 1800 s.
    assert!(
        (17_900..=18_100).contains(&a.travel_ticks),
        "{}",
        a.travel_ticks
    );
    // The old arrival is void: 90 s later it is nowhere near the end.
    advance_ticks(&mut world, 900);
    assert!(airships::is_moving(&world, ship));
    let at = airships::current_position(&world, ship).unwrap();
    assert!((at.0 - (AT.0 - 2800 - 1260)).abs() <= 30, "at {}", at.0);

    // Refuelled from on board: full speed again.
    clan_airships::refuel(&mut world, LEADER, 100);
    let a = ship_state(&world, ship);
    let left = f64::from(a.moving_to.unwrap().0 - a.from.0).abs();
    let expect = (left / 280.0 * 10.0).ceil() as u64;
    assert!(a.travel_ticks.abs_diff(expect) <= 1, "{}", a.travel_ticks);
}

#[test]
fn a_ship_deleted_mid_flight_stops_where_it_is() {
    let (mut world, mut rx, ship) = flying(600);
    advance_ticks(&mut world, 100);
    drain(&mut rx);
    airships::delete_ship(&mut world, ship);
    let out = drain(&mut rx);
    let stop = out
        .iter()
        .find(|p| is_ex(p, STOP_MOVE))
        .expect("ExStopMoveAirShip");
    let x = i32::from_le_bytes(stop[7..11].try_into().unwrap());
    assert!((x - (AT.0 - 2800)).abs() <= 30, "stopped at {x}");
    assert!(!world.air_ships.contains(&ship));
}
