//! The clan airship in flight and at its helm, against Salvation's Java —
//! `ControllableAirShipStat.getMoveSpeed` read on every movement update, and
//! `Vehicle.deleteMe`'s `stopMove` (`AirShip.stopMove` → `ExStopMoveAirShip`).

use super::clan_airship_tests::{
    LEADER, SHIP_INFO, captain, fixture, ship_state, summoned_and_docked,
};
use super::*;
use crate::game_loop::space::airships;
use crate::game_loop::space::clan_airships;
use commons::number::ToNumber;

const CLAN: i32 = 700;
/// Open sky over Gracia, away from every dock zone.
const AT: (i32, i32, i32) = (-220_000, 240_000, 3000);
const STOP_MOVE: i16 = 0x67;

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
    let expect = (left / 280.0 * 10.0).ceil().to_u64();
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

/// `Action` on the helm stands for the ship: `onActionRequest` runs (the
/// spawn protection ends) and the click is answered with `ActionFailed`.
#[test]
fn clicking_the_helm_is_an_action_request() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    let helm = ship_state(&f.world, ship).helm_id;
    let until = f.world.tick + 1000;
    f.world.player_mut(LEADER).spawn_protect_end_tick = until;
    drain(&mut f.rx);
    handle_action(&mut f.world, 1, &action_body(helm, 0));
    assert!(!crate::game_loop::combat::spawn_protection::is_protected(
        &f.world, LEADER
    ));
    let failed = server_packets::action_failed();
    assert!(drain(&mut f.rx).contains(&failed), "ActionFailed");
}

/// `ControllableAirShip.sendInfo`: whoever comes to see a steered ship gets
/// its captain drawn aboard after the ship itself.
#[test]
fn the_captain_is_drawn_after_his_ship() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    let (x, y, _) = crate::game_loop::space::position::pos_of(&f.world, ship).unwrap();
    let mut viewer = ingame_caster(&mut f.world, 2, 3002, x, y);
    drain(&mut viewer);
    crate::game_loop::space::visibility::on_enter_world(&f.world, 2, 3002);
    let out = drain(&mut viewer);
    let aboard = airships::rider_packet(&f.world, LEADER).unwrap();
    let info = out
        .iter()
        .position(|p| is_ex(p, SHIP_INFO))
        .expect("ExAirShipInfo");
    assert!(
        out.iter().skip(info + 1).any(|p| *p == aboard),
        "the captain's sendInfo follows the ship's"
    );
}
