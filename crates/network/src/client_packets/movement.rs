//! The two movement packets: the client's move request and its periodic
//! position validation.

use commons::network::PacketReader;

/// Port of `clientpackets/MoveToLocation` (`cddddddd`). `origin_x/y/z`
/// is only used for the same-origin/target "stop" check — not stored as
/// server-trusted state, per the no-geodata scope (client position is trusted
/// only insofar as it drives where we start interpolating from; the server's
/// own `player.x/y/z` is the authoritative start point).
pub struct MoveToLocation {
    pub target_x: i32,
    pub target_y: i32,
    pub target_z: i32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub origin_z: i32,
    pub movement_mode: i32,
}

impl MoveToLocation {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let [
            target_x,
            target_y,
            target_z,
            origin_x,
            origin_y,
            origin_z,
            movement_mode,
        ] = PacketReader::new(body_after_opcode).read_i32_array()?;
        Some(Self {
            target_x,
            target_y,
            target_z,
            origin_x,
            origin_y,
            origin_z,
            movement_mode,
        })
    }
}

/// Port of `clientpackets/ValidatePosition` — the client's periodic position
/// report. The trailing vehicle id is read and discarded (no boats).
pub struct ValidatePosition {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

impl ValidatePosition {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let [x, y, z, heading, _vehicle_id] =
            PacketReader::new(body_after_opcode).read_i32_array()?;
        Some(Self { x, y, z, heading })
    }
}
