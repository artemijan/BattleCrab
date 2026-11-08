//! The shuttle packets (`serverpackets/shuttle`). `ExValidateLocationInShuttle`
//! is not here: nothing in Java sends it.

use super::{ex, opcodes};

/// `ExShuttleInfo`: the shuttle, its position, heading and id, then each
/// stop's id, dimension points and door state.
pub fn ex_shuttle_info(
    object_id: i32,
    (x, y, z, heading): (i32, i32, i32, i32),
    id: i32,
    stops: &[(i32, &[(i32, i32, i32)], bool, bool)],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHUTTLE_INFO);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.write_i32(id);
    w.write_i32(stops.len() as i32);
    for &(stop_id, dimensions, open, changed) in stops {
        w.write_i32(stop_id);
        for &(dx, dy, dz) in dimensions {
            w.write_i32(dx);
            w.write_i32(dy);
            w.write_i32(dz);
        }
        w.write_i32(i32::from(open));
        w.write_i32(i32::from(changed));
    }
    w.into_bytes()
}

/// `ExShuttleGetOn`: the rider, the shuttle and the seat.
pub fn ex_shuttle_get_on(player: i32, shuttle: i32, (x, y, z): (i32, i32, i32)) -> Vec<u8> {
    let mut w = ex(opcodes::EX_GETON_SHUTTLE);
    for v in [player, shuttle, x, y, z] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExShuttleGetOff`: the rider, the shuttle and where they step off.
pub fn ex_shuttle_get_off(player: i32, shuttle: i32, (x, y, z): (i32, i32, i32)) -> Vec<u8> {
    let mut w = ex(opcodes::EX_GETOFF_SHUTTLE);
    for v in [player, shuttle, x, y, z] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExShuttleMove`: the shuttle, its speeds and its destination.
pub fn ex_shuttle_move(
    shuttle: i32,
    move_speed: i32,
    rotation_speed: i32,
    (x, y, z): (i32, i32, i32),
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_SHUTTLE_MOVE);
    for v in [shuttle, move_speed, rotation_speed, x, y, z] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExMoveToLocationInShuttle`: the rider walks from `from` to the seat.
pub fn ex_move_to_location_in_shuttle(
    player: i32,
    shuttle: i32,
    (tx, ty, tz): (i32, i32, i32),
    (fx, fy, fz): (i32, i32, i32),
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MOVE_TO_LOCATION_IN_SHUTTLE);
    for v in [player, shuttle, tx, ty, tz, fx, fy, fz] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExStopMoveInShuttle`: the rider stopped at the seat, facing `heading`.
pub fn ex_stop_move_in_shuttle(
    player: i32,
    shuttle: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_STOP_MOVE_LOCATION_IN_SHUTTLE);
    for v in [player, shuttle, x, y, z, heading] {
        w.write_i32(v);
    }
    w.into_bytes()
}
