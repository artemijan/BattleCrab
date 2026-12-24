//! Vehicle (boat) packets (G24.5): `VehicleInfo` (the boat's current position)
//! and `VehicleDeparture` (a move order to the next route point, which the
//! client interpolates).

use commons::network::PacketWriter;

use super::opcodes;

/// `VehicleInfo` — the boat's authoritative position + heading (sent on spawn
/// and on each arrival, so a late/idle client sees where it is).
pub fn vehicle_info(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::VEHICLE_INFO);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.into_bytes()
}

/// `VehicleStarted` — the ferry sets off (`state` 1) or stops (0).
pub fn vehicle_started(object_id: i32, state: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::VEHICLE_START);
    w.write_i32(object_id);
    w.write_i32(state);
    w.into_bytes()
}

/// `VehicleDeparture` — move to `(x, y, z)` at `move_speed`/`rotation_speed`;
/// the client animates the boat there.
pub fn vehicle_departure(
    object_id: i32,
    move_speed: i32,
    rotation_speed: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::VEHICLE_DEPARTURE);
    w.write_i32(object_id);
    w.write_i32(move_speed);
    w.write_i32(rotation_speed);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// `GetOnVehicle` — `player` boarded `boat` at seat `(x,y,z)` (relative).
pub fn get_on_vehicle(
    player_object_id: i32,
    boat_object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GET_ON_VEHICLE);
    w.write_i32(player_object_id);
    w.write_i32(boat_object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// `GetOffVehicle` — `player` stepped off `boat` at world point `(x,y,z)`.
pub fn get_off_vehicle(
    player_object_id: i32,
    boat_object_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GET_OFF_VEHICLE);
    w.write_i32(player_object_id);
    w.write_i32(boat_object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// `MoveToLocationInVehicle` — `player` walks on `boat`'s deck from `origin` to
/// `dest` (both relative to the boat); the client interpolates the on-deck walk.
pub fn move_to_location_in_vehicle(
    player_object_id: i32,
    boat_object_id: i32,
    dest: (i32, i32, i32),
    origin: (i32, i32, i32),
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MOVE_TO_LOCATION_IN_VEHICLE);
    w.write_i32(player_object_id);
    w.write_i32(boat_object_id);
    w.write_i32(dest.0);
    w.write_i32(dest.1);
    w.write_i32(dest.2);
    w.write_i32(origin.0);
    w.write_i32(origin.1);
    w.write_i32(origin.2);
    w.into_bytes()
}

/// `StopMoveInVehicle` — `player` stopped on `boat`'s deck at `(x,y,z)`
/// (relative) facing `heading`.
pub fn stop_move_in_vehicle(
    player_object_id: i32,
    boat_object_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::STOP_MOVE_IN_VEHICLE);
    w.write_i32(player_object_id);
    w.write_i32(boat_object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.into_bytes()
}

// ---------------------------------------------------------------------------
// Airships (Gracia): the `Ex…AirShip` family.
// ---------------------------------------------------------------------------

/// `ExAirShipInfo` (0xFE 0x61): the ship, its captain and helm, speeds and
/// fuel. A ship without a helm writes zeros for the helm and captain seats.
#[allow(clippy::too_many_arguments)]
pub fn ex_air_ship_info(
    object_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
    captain: i32,
    move_speed: i32,
    rotation_speed: i32,
    helm: i32,
    (fuel, max_fuel): (i32, i32),
) -> Vec<u8> {
    let mut w = super::ex(0x61);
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
    for v in seats {
        w.write_i32(v);
    }
    w.write_i32(fuel);
    w.write_i32(max_fuel);
    w.into_bytes()
}

/// `ExGetOnAirShip` (0xFE 0x64): `player` is aboard `ship` at `pos` on deck.
pub fn ex_get_on_air_ship(player: i32, ship: i32, pos: (i32, i32, i32)) -> Vec<u8> {
    let mut w = super::ex(0x64);
    w.write_i32(player);
    w.write_i32(ship);
    w.write_i32(pos.0);
    w.write_i32(pos.1);
    w.write_i32(pos.2);
    w.into_bytes()
}

/// `ExGetOffAirShip` (0xFE 0x65): `player` stepped off at `(x, y, z)`.
pub fn ex_get_off_air_ship(player: i32, ship: i32, (x, y, z): (i32, i32, i32)) -> Vec<u8> {
    let mut w = super::ex(0x65);
    w.write_i32(player);
    w.write_i32(ship);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// `ExMoveToLocationAirShip` (0xFE 0x66): the ship flies from `from` to `to`.
pub fn ex_move_to_location_air_ship(
    ship: i32,
    to: (i32, i32, i32),
    from: (i32, i32, i32),
) -> Vec<u8> {
    let mut w = super::ex(0x66);
    w.write_i32(ship);
    for v in [to.0, to.1, to.2, from.0, from.1, from.2] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExStopMoveAirShip` (0xFE 0x67).
pub fn ex_stop_move_air_ship(ship: i32, (x, y, z): (i32, i32, i32), heading: i32) -> Vec<u8> {
    let mut w = super::ex(0x67);
    w.write_i32(ship);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.into_bytes()
}

/// `ExMoveToLocationInAirShip` (0xFE 0x6E): a passenger walks on deck to
/// `pos`.
pub fn ex_move_to_location_in_air_ship(
    player: i32,
    ship: i32,
    pos: (i32, i32, i32),
    heading: i32,
) -> Vec<u8> {
    let mut w = super::ex(0x6E);
    w.write_i32(player);
    w.write_i32(ship);
    w.write_i32(pos.0);
    w.write_i32(pos.1);
    w.write_i32(pos.2);
    w.write_i32(heading);
    w.into_bytes()
}

/// `ExAirShipTeleportList` (0xFE 0x9B): the captain's destinations from this
/// dock — index (from -1), fuel, and where each path ends.
pub fn ex_air_ship_teleport_list(location_id: i32, entries: &[(i32, (i32, i32, i32))]) -> Vec<u8> {
    let mut w = super::ex(0x9B);
    w.write_i32(location_id);
    w.write_i32(entries.len() as i32);
    for (i, &(fuel, (x, y, z))) in entries.iter().enumerate() {
        w.write_i32(i as i32 - 1);
        w.write_i32(fuel);
        w.write_i32(x);
        w.write_i32(y);
        w.write_i32(z);
    }
    w.into_bytes()
}

/// `ExShuttleInfo` (0xFE 0xCB): a lift and its landings, each with its
/// doorway, whether it is open, and whether that changed this second.
pub fn ex_shuttle_info(
    object_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
    id: i32,
    stops: &[(&crate::data::shuttle_data::ShuttleStop, bool, bool)],
) -> Vec<u8> {
    let mut w = super::ex(0xCB);
    for v in [object_id, x, y, z, heading, id, stops.len() as i32] {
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
pub fn ex_shuttle_get_on_off(
    player: i32,
    shuttle: i32,
    (x, y, z): (i32, i32, i32),
    on: bool,
) -> Vec<u8> {
    let mut w = super::ex(if on { 0xCC } else { 0xCD });
    for v in [player, shuttle, x, y, z] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExShuttleMove` (0xFE 0xCE).
pub fn ex_shuttle_move(
    shuttle: i32,
    move_speed: i32,
    rotation_speed: i32,
    (x, y, z): (i32, i32, i32),
) -> Vec<u8> {
    let mut w = super::ex(0xCE);
    for v in [shuttle, move_speed, rotation_speed, x, y, z] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExMoveToLocationInShuttle` (0xFE 0xCF): a rider walks about the lift.
pub fn ex_move_to_location_in_shuttle(
    player: i32,
    shuttle: i32,
    to: (i32, i32, i32),
    from: (i32, i32, i32),
) -> Vec<u8> {
    let mut w = super::ex(0xCF);
    for v in [player, shuttle, to.0, to.1, to.2, from.0, from.1, from.2] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExStopMoveInShuttle` (0xFE 0xD0).
pub fn ex_stop_move_in_shuttle(
    player: i32,
    shuttle: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) -> Vec<u8> {
    let mut w = super::ex(0xD0);
    for v in [player, shuttle, x, y, z, heading] {
        w.write_i32(v);
    }
    w.into_bytes()
}
