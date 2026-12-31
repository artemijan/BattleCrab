//! Vehicle (boat) packets (G24.5): `VehicleInfo` (the boat's current position)
//! and `VehicleDeparture` (a move order to the next route point, which the
//! client interpolates).

use super::opcodes;
use commons::network::Opcode;
use commons::number::ToNumber;
use data::model::boat::VehiclePathPoint;

type Point = (i32, i32, i32);

/// `VehicleInfo` — the boat's authoritative position + heading (sent on spawn
/// and on each arrival, so a late/idle client sees where it is).
#[must_use]
pub fn vehicle_info(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    opcodes::VEHICLE_INFO.ints(&[object_id, x, y, z, heading])
}

/// `VehicleStarted` — the ferry sets off (`state` 1) or stops (0).
#[must_use]
pub fn vehicle_started(object_id: i32, state: i32) -> Vec<u8> {
    opcodes::VEHICLE_START.ints(&[object_id, state])
}

/// `VehicleDeparture` — move to route point `to` at its speeds; the client
/// animates the boat there.
#[must_use]
pub fn vehicle_departure(boat: i32, to: &VehiclePathPoint) -> Vec<u8> {
    opcodes::VEHICLE_DEPARTURE.ints(&[boat, to.move_speed, to.rotation_speed, to.x, to.y, to.z])
}

/// `GetOnVehicle` — `player` boarded `boat` at seat `(x,y,z)` (relative).
#[must_use]
pub fn get_on_vehicle(player: i32, boat: i32, (x, y, z): Point) -> Vec<u8> {
    opcodes::GET_ON_VEHICLE.ints(&[player, boat, x, y, z])
}

/// `GetOffVehicle` — `player` stepped off `boat` at world point `(x,y,z)`.
#[must_use]
pub fn get_off_vehicle(player: i32, boat: i32, (x, y, z): Point) -> Vec<u8> {
    opcodes::GET_OFF_VEHICLE.ints(&[player, boat, x, y, z])
}

/// `MoveToLocationInVehicle` — `player` walks on `boat`'s deck from `origin` to
/// `dest` (both relative to the boat); the client interpolates the on-deck walk.
#[must_use]
pub fn move_to_location_in_vehicle(
    player_object_id: i32,
    boat_object_id: i32,
    dest: Point,
    origin: Point,
) -> Vec<u8> {
    opcodes::MOVE_TO_LOCATION_IN_VEHICLE.ints(&[
        player_object_id,
        boat_object_id,
        dest.0,
        dest.1,
        dest.2,
        origin.0,
        origin.1,
        origin.2,
    ])
}

/// `StopMoveInVehicle` — `player` stopped on `boat`'s deck at `(x,y,z)`
/// (relative) facing `heading`.
#[must_use]
pub fn stop_move_in_vehicle(player: i32, boat: i32, (x, y, z): Point, heading: i32) -> Vec<u8> {
    opcodes::STOP_MOVE_IN_VEHICLE.ints(&[player, boat, x, y, z, heading])
}

// ---------------------------------------------------------------------------
// Airships (Gracia): the `Ex…AirShip` family.
// ---------------------------------------------------------------------------

/// `ExAirShipInfo` (0xFE 0x61): the ship, its captain and helm, speeds and
/// fuel. A ship without a helm writes zeros for the helm and captain seats.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn ex_air_ship_info(
    object_id: i32,
    (x, y, z): Point,
    heading: i32,
    captain: i32,
    move_speed: i32,
    rotation_speed: i32,
    helm: i32,
    (fuel, max_fuel): (i32, i32),
) -> Vec<u8> {
    let mut w = 0x61_i16.writer();
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.write_i32(captain);
    w.write_i32(move_speed);
    w.write_i32(rotation_speed);
    w.write_i32(helm);
    let seats = if helm != 0 {
        [0x16e, 0, 0x6b, 0x15c, 0, 0x69]
    } else {
        [0; 6]
    };
    w.write_i32s(&seats);
    w.write_i32(fuel);
    w.write_i32(max_fuel);
    w.into_bytes()
}

/// `ExGetOnAirShip` (0xFE 0x64): `player` is aboard `ship` at `pos` on deck.
#[must_use]
pub fn ex_get_on_air_ship(player: i32, ship: i32, pos: Point) -> Vec<u8> {
    0x64_i16.ints(&[player, ship, pos.0, pos.1, pos.2])
}

/// `ExGetOffAirShip` (0xFE 0x65): `player` stepped off at `(x, y, z)`.
#[must_use]
pub fn ex_get_off_air_ship(player: i32, ship: i32, (x, y, z): Point) -> Vec<u8> {
    0x65_i16.ints(&[player, ship, x, y, z])
}

/// `ExMoveToLocationAirShip` (0xFE 0x66): the ship flies from `from` to `to`.
#[must_use]
pub fn ex_move_to_location_air_ship(ship: i32, to: Point, from: Point) -> Vec<u8> {
    let mut w = 0x66_i16.writer();
    w.write_i32(ship);
    for v in [to.0, to.1, to.2, from.0, from.1, from.2] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExStopMoveAirShip` (0xFE 0x67).
#[must_use]
pub fn ex_stop_move_air_ship(ship: i32, (x, y, z): Point, heading: i32) -> Vec<u8> {
    0x67_i16.ints(&[ship, x, y, z, heading])
}

/// `ExMoveToLocationInAirShip` (0xFE 0x6E): a passenger walks on deck to
/// `pos`.
#[must_use]
pub fn ex_move_to_location_in_air_ship(
    player: i32,
    ship: i32,
    pos: Point,
    heading: i32,
) -> Vec<u8> {
    0x6E_i16.ints(&[player, ship, pos.0, pos.1, pos.2, heading])
}

/// `ExAirShipTeleportList` (0xFE 0x9B): the captain's destinations from this
/// dock — index (from -1), fuel, and where each path ends.
#[must_use]
pub fn ex_air_ship_teleport_list(location_id: i32, entries: &[(i32, Point)]) -> Vec<u8> {
    let mut w = 0x9B_i16.writer();
    w.write_i32(location_id);
    w.write_i32(entries.len().to_i32());
    for (i, &(fuel, (x, y, z))) in entries.iter().enumerate() {
        w.write_i32(i.to_i32() - 1);
        w.write_i32(fuel);
        w.write_i32(x);
        w.write_i32(y);
        w.write_i32(z);
    }
    w.into_bytes()
}

/// `ExShuttleInfo` (0xFE 0xCB): a lift and its landings, each with its
/// doorway, whether it is open, and whether that changed this second.
#[must_use]
pub fn ex_shuttle_info(
    object_id: i32,
    (x, y, z): Point,
    heading: i32,
    id: i32,
    stops: &[(&data::shuttle_data::ShuttleStop, bool, bool)],
) -> Vec<u8> {
    let mut w = 0xCB_i16.writer();
    for v in [object_id, x, y, z, heading, id, stops.len().to_i32()] {
        w.write_i32(v);
    }
    for (stop, open, changed) in stops {
        w.write_i32(stop.id);
        for &(x, y, z) in &stop.dimensions {
            w.write_i32(x);
            w.write_i32(y);
            w.write_i32(z);
        }
        w.write_i32(i32::from(*open));
        w.write_i32(i32::from(*changed));
    }
    w.into_bytes()
}

/// `ExShuttleGetOn` (0xFE 0xCC) and `ExShuttleGetOff` (0xFE 0xCD): `player`
/// steps on at `pos` within the lift, or off at `pos` in the world.
#[must_use]
pub fn ex_shuttle_get_on_off(player: i32, shuttle: i32, (x, y, z): Point, on: bool) -> Vec<u8> {
    let opcode: i16 = if on { 0xCC } else { 0xCD };
    opcode.ints(&[player, shuttle, x, y, z])
}

/// `ExShuttleMove` (0xFE 0xCE).
#[must_use]
pub fn ex_shuttle_move(shuttle: i32, speed: i32, turn_speed: i32, (x, y, z): Point) -> Vec<u8> {
    0xCE_i16.ints(&[shuttle, speed, turn_speed, x, y, z])
}

/// `ExMoveToLocationInShuttle` (0xFE 0xCF): a rider walks about the lift.
#[must_use]
pub fn ex_move_to_location_in_shuttle(
    player: i32,
    shuttle: i32,
    to: Point,
    from: Point,
) -> Vec<u8> {
    0xCF_i16.ints(&[player, shuttle, to.0, to.1, to.2, from.0, from.1, from.2])
}

/// `ExStopMoveInShuttle` (0xFE 0xD0).
#[must_use]
pub fn ex_stop_move_in_shuttle(
    player: i32,
    shuttle: i32,
    (x, y, z): Point,
    heading: i32,
) -> Vec<u8> {
    0xD0_i16.ints(&[player, shuttle, x, y, z, heading])
}
