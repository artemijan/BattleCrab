use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;
use data::model::skill::effects::FlyTiming;

/// Ends a request: send it after almost every action or movement request,
/// success or not.
#[must_use]
pub fn action_failed() -> Vec<u8> {
    action_failed_bar(0)
}

/// `casting_bar_id`: 0 the normal bar, 1 the second, …
#[must_use]
pub fn action_failed_bar(casting_bar_id: i32) -> Vec<u8> {
    opcodes::ACTION_FAIL.ints(&[casting_bar_id])
}

#[must_use]
pub fn validate_location(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    opcodes::VALIDATE_LOCATION.packet(&[
        I32(object_id),
        I32(x),
        I32(y),
        I32(z),
        I32(heading),
        U8(1),
    ])
}

#[must_use]
pub fn stop_move(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    opcodes::STOP_MOVE.ints(&[object_id, x, y, z, heading])
}

#[must_use]
pub fn change_move_type(object_id: i32, running: bool) -> Vec<u8> {
    opcodes::CHANGE_MOVE_TYPE.ints(&[object_id, i32::from(running), 0])
}

/// Port of `serverpackets/ObservationMode` — put the client into spectator mode
/// looking at `(x, y, z)`. The two trailing ints are Java's own
/// `// TODO: Find me`, sent verbatim.
#[must_use]
pub fn observation_mode(x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::OBSERVER_START.ints(&[x, y, z, 0, 0xc0])
}

#[must_use]
pub fn observation_return(x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::OBSERVER_END.ints(&[x, y, z])
}

#[must_use]
pub fn move_to_pawn(
    object_id: i32,
    target_object_id: i32,
    distance: i32,
    x: i32,
    y: i32,
    z: i32,
    tx: i32,
    ty: i32,
    tz: i32,
) -> Vec<u8> {
    opcodes::MOVE_TO_PAWN.ints(&[object_id, target_object_id, distance, x, y, z, tx, ty, tz])
}

#[must_use]
pub fn teleport_to_location(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    const FADE: i32 = 0; // 0 fades; 1 would be instant.
    const TELEPORT_TYPE: i32 = 0;
    opcodes::TELEPORT_TO_LOCATION.ints(&[object_id, x, y, z, FADE, heading, TELEPORT_TYPE])
}

#[must_use]
pub fn fly_to_location(
    object_id: i32,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    fly_type: data::enums::FlyType,
) -> Vec<u8> {
    fly_to_location_timed(object_id, from, to, fly_type, FlyTiming::default())
}

#[must_use]
pub fn fly_to_location_timed(
    object_id: i32,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) -> Vec<u8> {
    opcodes::FLY_TO_LOCATION.ints(&[
        object_id,
        to.0,
        to.1,
        to.2,
        from.0,
        from.1,
        from.2,
        fly_type as i32,
        timing.speed,
        timing.delay,
        timing.animation_speed,
    ])
}

/// The client stays on the black loading screen until it gets this;
/// `TeleportToLocation` alone is not enough.
#[must_use]
pub fn ex_teleport_to_location_activate(object_id: i32) -> Vec<u8> {
    opcodes::EX_TELEPORT_TO_LOCATION_ACTIVATE.ints(&[object_id])
}

pub const SAYUNE_START_LOC: i32 = 0;
pub const SAYUNE_MULTI_WAY_LOC: i32 = 1;
pub const SAYUNE_ONE_WAY_LOC: i32 = 2;

#[must_use]
pub fn ex_notify_fly_move_start() -> Vec<u8> {
    opcodes::EX_NOTIFY_FLY_MOVE_START.packet(&[])
}

/// `locations` holds `(entry id, x, y, z)`.
#[must_use]
pub fn ex_fly_move(
    object_id: i32,
    sayune_type: i32,
    map_id: i32,
    locations: &[(i32, i32, i32, i32)],
) -> Vec<u8> {
    let mut w = opcodes::EX_FLY_MOVE.writer();
    w.write_i32(object_id);
    w.write_i32(sayune_type);
    w.write_i32(0);
    w.write_i32(map_id);
    w.write_i32(locations.len().to_i32());
    for &(id, x, y, z) in locations {
        w.write_i32(id);
        w.write_i32(0);
        w.write_i32(x);
        w.write_i32(y);
        w.write_i32(z);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_fly_move_broadcast(
    object_id: i32,
    sayune_type: i32,
    map_id: i32,
    target: (i32, i32, i32),
    current: (i32, i32, i32),
) -> Vec<u8> {
    opcodes::EX_FLY_MOVE_BROADCAST.ints(&[
        object_id,
        sayune_type,
        map_id,
        target.0,
        target.1,
        target.2,
        0,
        current.0,
        current.1,
        current.2,
    ])
}

/// `ride_type`: 0 none, 1 strider, 2 wyvern, 3 wolf. `mount_npc_id` goes out as
/// `+ 1000000` even on dismount (0), unlike the mount field of `CharInfo`,
/// which stays 0.
#[must_use]
pub fn ride(
    object_id: i32,
    mounted: bool,
    ride_type: u8,
    mount_npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<u8> {
    opcodes::RIDE.ints(&[
        object_id,
        i32::from(mounted),
        i32::from(ride_type),
        mount_npc_id + 1_000_000,
        x,
        y,
        z,
    ])
}

/// Broadcast to the mover too: its client only starts walking on this.
#[must_use]
pub fn move_to_location(object_id: i32, dest: (i32, i32, i32), from: (i32, i32, i32)) -> Vec<u8> {
    opcodes::MOVE_TO_LOCATION.ints(&[object_id, dest.0, dest.1, dest.2, from.0, from.1, from.2])
}

/// The client keys a drawing by `name`: resending it replaces the geometry, so
/// one zero-length black line at z -16000 erases it.
#[must_use]
pub fn ex_server_primitive(
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    lines: &[(u32, (i32, i32, i32), (i32, i32, i32))],
) -> Vec<u8> {
    ex_server_primitive_with_points(name, x, y, z, &[], lines)
}

pub struct PrimitivePoint<'a> {
    pub name: &'a str,
    pub rgb: u32,
    pub name_colored: bool,
    pub at: (i32, i32, i32),
}

/// All points must be written before all lines.
#[must_use]
pub fn ex_server_primitive_with_points(
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    points: &[PrimitivePoint<'_>],
    lines: &[(u32, (i32, i32, i32), (i32, i32, i32))],
) -> Vec<u8> {
    let mut w = opcodes::EX_SERVER_PRIMITIVE.writer();
    w.write_string(name);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(65535);
    w.write_i32(65535);
    w.write_i32((points.len() + lines.len()).to_i32());
    let rgb_of = |w: &mut PacketWriter, rgb: u32| {
        let [blue, green, red, _] = rgb.to_le_bytes();
        w.write_i32s(&[red, green, blue].map(i32::from));
    };
    for p in points {
        w.write_u8(1);
        w.write_string(p.name);
        rgb_of(&mut w, p.rgb);
        w.write_i32(i32::from(p.name_colored));
        w.write_i32(p.at.0);
        w.write_i32(p.at.1);
        w.write_i32(p.at.2);
    }
    for &(rgb, (x1, y1, z1), (x2, y2, z2)) in lines {
        w.write_u8(2);
        w.write_string("");
        rgb_of(&mut w, rgb);
        w.write_i32(0);
        w.write_i32s(&[x1, y1, z1, x2, y2, z2]);
    }
    w.into_bytes()
}

/// `side` 1 is clockwise; `speed` is 65535.
#[must_use]
pub fn start_rotation(object_id: i32, degree: i32, side: i32, speed: i32) -> Vec<u8> {
    opcodes::START_ROTATING.ints(&[object_id, degree, side, speed])
}

#[must_use]
pub fn stop_rotation(object_id: i32, degree: i32, speed: i32) -> Vec<u8> {
    opcodes::FINISH_ROTATING.ints(&[object_id, degree, speed, 0])
}
