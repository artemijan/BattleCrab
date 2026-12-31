use super::opcodes;
use commons::network::Opcode;
use commons::number::ToNumber;
use data::model::boat::VehiclePathPoint;

type Point = (i32, i32, i32);

#[must_use]
pub fn vehicle_info(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    opcodes::VEHICLE_INFO.ints(&[object_id, x, y, z, heading])
}

/// `state` 1 sets off, 0 stops.
#[must_use]
pub fn vehicle_started(object_id: i32, state: i32) -> Vec<u8> {
    opcodes::VEHICLE_START.ints(&[object_id, state])
}

#[must_use]
pub fn vehicle_departure(boat: i32, to: &VehiclePathPoint) -> Vec<u8> {
    opcodes::VEHICLE_DEPARTURE.ints(&[boat, to.move_speed, to.rotation_speed, to.x, to.y, to.z])
}

/// The seat `(x, y, z)` is relative to the boat.
#[must_use]
pub fn get_on_vehicle(player: i32, boat: i32, (x, y, z): Point) -> Vec<u8> {
    opcodes::GET_ON_VEHICLE.ints(&[player, boat, x, y, z])
}

/// `(x, y, z)` is a world point.
#[must_use]
pub fn get_off_vehicle(player: i32, boat: i32, (x, y, z): Point) -> Vec<u8> {
    opcodes::GET_OFF_VEHICLE.ints(&[player, boat, x, y, z])
}

/// `origin` and `dest` are relative to the boat.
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

/// `(x, y, z)` is relative to the boat.
#[must_use]
pub fn stop_move_in_vehicle(player: i32, boat: i32, (x, y, z): Point, heading: i32) -> Vec<u8> {
    opcodes::STOP_MOVE_IN_VEHICLE.ints(&[player, boat, x, y, z, heading])
}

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
    w.write_i32s(&[object_id, x, y, z, heading, captain]);
    w.write_i32s(&[move_speed, rotation_speed, helm]);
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

#[must_use]
pub fn ex_get_on_air_ship(player: i32, ship: i32, pos: Point) -> Vec<u8> {
    0x64_i16.ints(&[player, ship, pos.0, pos.1, pos.2])
}

#[must_use]
pub fn ex_get_off_air_ship(player: i32, ship: i32, (x, y, z): Point) -> Vec<u8> {
    0x65_i16.ints(&[player, ship, x, y, z])
}

#[must_use]
pub fn ex_move_to_location_air_ship(ship: i32, to: Point, from: Point) -> Vec<u8> {
    let mut w = 0x66_i16.writer();
    w.write_i32(ship);
    for v in [to.0, to.1, to.2, from.0, from.1, from.2] {
        w.write_i32(v);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_stop_move_air_ship(ship: i32, (x, y, z): Point, heading: i32) -> Vec<u8> {
    0x67_i16.ints(&[ship, x, y, z, heading])
}

#[must_use]
pub fn ex_move_to_location_in_air_ship(
    player: i32,
    ship: i32,
    pos: Point,
    heading: i32,
) -> Vec<u8> {
    0x6E_i16.ints(&[player, ship, pos.0, pos.1, pos.2, heading])
}

/// Each entry's index counts from -1.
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

/// Each landing carries its doorway, whether it is open, and whether that
/// changed this second.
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

/// `pos` is within the lift when stepping on, in the world when stepping off.
#[must_use]
pub fn ex_shuttle_get_on_off(player: i32, shuttle: i32, (x, y, z): Point, on: bool) -> Vec<u8> {
    let opcode: i16 = if on { 0xCC } else { 0xCD };
    opcode.ints(&[player, shuttle, x, y, z])
}

#[must_use]
pub fn ex_shuttle_move(shuttle: i32, speed: i32, turn_speed: i32, (x, y, z): Point) -> Vec<u8> {
    0xCE_i16.ints(&[shuttle, speed, turn_speed, x, y, z])
}

#[must_use]
pub fn ex_move_to_location_in_shuttle(
    player: i32,
    shuttle: i32,
    to: Point,
    from: Point,
) -> Vec<u8> {
    0xCF_i16.ints(&[player, shuttle, to.0, to.1, to.2, from.0, from.1, from.2])
}

#[must_use]
pub fn ex_stop_move_in_shuttle(
    player: i32,
    shuttle: i32,
    (x, y, z): Point,
    heading: i32,
) -> Vec<u8> {
    0xD0_i16.ints(&[player, shuttle, x, y, z, heading])
}
