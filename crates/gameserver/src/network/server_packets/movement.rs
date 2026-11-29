//! Movement and location packets, plus the `ActionFailed` terminator.

use commons::network::PacketWriter;

use super::opcodes;

/// Port of `serverpackets/ActionFailed.STATIC_PACKET` — the "request consumed"
/// terminator Java sends after (almost) every `Action`/movement request,
/// success or not. `castingType` is always 0 (no `SkillCastingType` bar
/// tracking yet).
/// `ActionFailed.get(castingType)`: the cast-slot variant (0 normal, 1 second).
pub fn action_failed_for(casting_type: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ACTION_FAIL);
    w.write_i32(casting_type);
    w.into_bytes()
}

pub fn action_failed() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ACTION_FAIL);
    w.write_i32(0);
    w.into_bytes()
}

/// Port of `serverpackets/ValidateLocation` — the server's "you are actually
/// here" correction to a drifted client (`ValidatePosition` reply).
pub fn validate_location(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::VALIDATE_LOCATION);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.write_u8(1); // Java's unlabelled trailing byte (0xFF in Interlude)
    w.into_bytes()
}

/// Port of `serverpackets/StopMove`.
pub fn stop_move(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::STOP_MOVE);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.into_bytes()
}

/// Port of `serverpackets/ChangeMoveType` — walk/run toggle broadcast (Java
/// `Creature.setRunning`/`setWalking`).
pub fn change_move_type(object_id: i32, running: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CHANGE_MOVE_TYPE);
    w.write_i32(object_id);
    w.write_i32(if running { 1 } else { 0 });
    w.write_i32(0); // c2
    w.into_bytes()
}

/// Port of `serverpackets/ObservationMode` — put the client into spectator mode
/// looking at `(x, y, z)`. The two trailing ints are Java's own
/// `// TODO: Find me`, sent verbatim.
pub fn observation_mode(x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::OBSERVER_START);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(0);
    w.write_i32(0xc0);
    w.into_bytes()
}

/// Port of `serverpackets/ObservationReturn` — leave spectator mode, back at
/// `(x, y, z)`.
pub fn observation_return(x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::OBSERVER_END);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// Port of `serverpackets/MoveToPawn` — "walk toward that creature, stopping
/// at `distance`" (chasing/follow movement; plain destination moves use
/// `MoveToLocation`).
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
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MOVE_TO_PAWN);
    w.write_i32(object_id);
    w.write_i32(target_object_id);
    w.write_i32(distance);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(tx);
    w.write_i32(ty);
    w.write_i32(tz);
    w.into_bytes()
}

/// Port of `serverpackets/TeleportToLocation` (fade-style, like Java's
/// constant 0).
pub fn teleport_to_location(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TELEPORT_TO_LOCATION);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(0); // fade 0, instant 1
    w.write_i32(heading);
    w.write_i32(0); // unknown
    w.into_bytes()
}

/// Port of `serverpackets/FlyToLocation`. Interlude writes eight ints and
/// stops — the `flySpeed`/`flyDelay`/`animationSpeed` tail Mobius appends is a
/// later chronicle's addition (verified against the C6/Interlude L2J server,
/// which writes `0xD4` + object id + dest + origin + type and nothing else).
pub fn fly_to_location(
    object_id: i32,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    fly_type: crate::enums::FlyType,
) -> Vec<u8> {
    fly_to_location_timed(object_id, from, to, fly_type, Default::default())
}

/// [`fly_to_location`] with the fly speed, delay and animation speed the
/// Essence packet ends with (`KnockBack`'s are the only non-zero ones).
pub fn fly_to_location_timed(
    object_id: i32,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FLY_TO_LOCATION);
    w.write_i32(object_id);
    w.write_i32(to.0);
    w.write_i32(to.1);
    w.write_i32(to.2);
    w.write_i32(from.0);
    w.write_i32(from.1);
    w.write_i32(from.2);
    w.write_i32(fly_type as i32);
    w.write_i32(timing.speed);
    w.write_i32(timing.delay);
    w.write_i32(timing.animation_speed);
    w.into_bytes()
}

/// Port of `serverpackets/ExTeleportToLocationActivate` — the "teleport
/// finished" packet `Creature.teleToLocation` sends to the player right
/// after `setXYZ`. Without it the client never leaves the black loading
/// screen (it does not act on `TeleportToLocation` alone).
pub fn ex_teleport_to_location_activate(
    object_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_TELEPORT_TO_LOCATION_ACTIVATE);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(0); // unknown (not instance id)
    w.write_i32(heading);
    w.write_i32(0); // unknown
    w.into_bytes()
}

/// Java `SayuneType.START_LOC` — the first hop, onto a junction.
pub const SAYUNE_START_LOC: i32 = 0;
/// Java `SayuneType.MULTI_WAY_LOC` — a junction offering its choices.
pub const SAYUNE_MULTI_WAY_LOC: i32 = 1;
/// Java `SayuneType.ONE_WAY_LOC` — a single hop to one point.
pub const SAYUNE_ONE_WAY_LOC: i32 = 2;

/// Port of `serverpackets/sayune/ExNotifyFlyMoveStart` — no body; tells the
/// client a Sayune jump can start here.
pub fn ex_notify_fly_move_start() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_NOTIFY_FLY_MOVE_START);
    w.into_bytes()
}

/// Port of `serverpackets/sayune/ExFlyMove` — the jumper's own Sayune flight
/// through `locations`, each `(entry id, x, y, z)`.
pub fn ex_fly_move(
    object_id: i32,
    sayune_type: i32,
    map_id: i32,
    locations: &[(i32, i32, i32, i32)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_FLY_MOVE);
    w.write_i32(object_id);
    w.write_i32(sayune_type);
    w.write_i32(0); // ??
    w.write_i32(map_id);
    w.write_i32(locations.len() as i32);
    for &(id, x, y, z) in locations {
        w.write_i32(id);
        w.write_i32(0); // ??
        w.write_i32(x);
        w.write_i32(y);
        w.write_i32(z);
    }
    w.into_bytes()
}

/// Port of `serverpackets/sayune/ExFlyMoveBroadcast` — another player's Sayune
/// jump from `current` to `target`.
pub fn ex_fly_move_broadcast(
    object_id: i32,
    sayune_type: i32,
    map_id: i32,
    target: (i32, i32, i32),
    current: (i32, i32, i32),
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_FLY_MOVE_BROADCAST);
    w.write_i32(object_id);
    w.write_i32(sayune_type);
    w.write_i32(map_id);
    w.write_i32(target.0);
    w.write_i32(target.1);
    w.write_i32(target.2);
    w.write_i32(0); // ?
    w.write_i32(current.0);
    w.write_i32(current.1);
    w.write_i32(current.2);
    w.into_bytes()
}

/// Port of `serverpackets/Ride` — mount / dismount broadcast. `ride_type` is the
/// `MountType` ordinal (0 none, 1 strider, 2 wyvern, 3 wolf); `mount_npc_id` is
/// sent as `+ 1_000_000` *unconditionally* — Java's ctor is a bare
/// `player.getMountNpcId() + 1000000`, so a dismount (npc id 0) puts 1000000 on
/// the wire, not 0. The `CharInfo` mount field, by contrast, does have Java's
/// `== 0 ? 0` guard; the two are not the same expression.
pub fn ride(
    object_id: i32,
    mounted: bool,
    ride_type: u8,
    mount_npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::RIDE);
    w.write_i32(object_id);
    w.write_i32(mounted as i32);
    w.write_i32(ride_type as i32);
    w.write_i32(mount_npc_id + 1_000_000);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// Port of `serverpackets/MoveToLocation` with an explicit destination —
/// unlike `enter_world::move_to_location` (which always sends dest==current
/// for the enter-world burst), this is the real move-start packet, broadcast
/// once to the mover *and* other known players (the client only starts
/// walking on the server's confirmation; Java's `Player.broadcastPacket`
/// includes self).
pub fn move_to_location(
    object_id: i32,
    dest_x: i32,
    dest_y: i32,
    dest_z: i32,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MOVE_TO_LOCATION);
    w.write_i32(object_id);
    w.write_i32(dest_x);
    w.write_i32(dest_y);
    w.write_i32(dest_z);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// Port of `serverpackets/ExServerPrimitive` (FE:11) — the debug drawing
/// packet (`//debug` doors/geodata/movement visualizers). `name` keys the
/// drawing client-side: re-sending the same name replaces the previous
/// geometry, which is how a drawing is moved or cleared (a single
/// zero-length black line at z −16000 is Java's "erase" idiom).
pub fn ex_server_primitive(
    name: &str,
    x: i32,
    y: i32,
    z: i32,
    lines: &[(u32, (i32, i32, i32), (i32, i32, i32))],
) -> Vec<u8> {
    ex_server_primitive_shapes(name, (x, y, z), &[], lines)
}

/// One `ExServerPrimitive` point: name, RGB colour, whether the name takes
/// the colour, and where.
pub type PrimitivePoint<'a> = (&'a str, u32, bool, (i32, i32, i32));

/// `ExServerPrimitive` with points as well as lines: Java writes every point
/// (type 1) before the lines (type 2). Lines are unnamed and uncoloured-name,
/// as every `addLine(Color, …)` call leaves them.
pub fn ex_server_primitive_shapes(
    name: &str,
    (x, y, z): (i32, i32, i32),
    points: &[PrimitivePoint<'_>],
    lines: &[(u32, (i32, i32, i32), (i32, i32, i32))],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SERVER_PRIMITIVE);
    w.write_string(name);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(65535); // display range/angle (Java constant)
    w.write_i32(65535);
    w.write_i32((points.len() + lines.len()) as i32);
    let rgb_of = |w: &mut PacketWriter, rgb: u32| {
        w.write_i32(((rgb >> 16) & 0xFF) as i32);
        w.write_i32(((rgb >> 8) & 0xFF) as i32);
        w.write_i32((rgb & 0xFF) as i32);
    };
    for &(point_name, rgb, name_colored, (px, py, pz)) in points {
        w.write_u8(1); // type: point
        w.write_string(point_name);
        rgb_of(&mut w, rgb);
        w.write_i32(i32::from(name_colored));
        w.write_i32(px);
        w.write_i32(py);
        w.write_i32(pz);
    }
    for &(rgb, (x1, y1, z1), (x2, y2, z2)) in lines {
        w.write_u8(2); // type: line
        w.write_string(""); // per-line name (unused)
        rgb_of(&mut w, rgb);
        w.write_i32(0); // name colored
        w.write_i32(x1);
        w.write_i32(y1);
        w.write_i32(z1);
        w.write_i32(x2);
        w.write_i32(y2);
        w.write_i32(z2);
    }
    w.into_bytes()
}

/// Port of `serverpackets/StartRotation` — the client-side spin `Bluff`
/// (Blinding Blow 321, Bluff 358) plays before the target snaps to its new
/// heading. `side` is 1 (clockwise) in every ported caller, `speed` 65535.
pub fn start_rotation(object_id: i32, degree: i32, side: i32, speed: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::START_ROTATING);
    w.write_i32(object_id);
    w.write_i32(degree);
    w.write_i32(side);
    w.write_i32(speed);
    w.into_bytes()
}

/// Port of `serverpackets/StopRotation` — the settle half of the pair above.
/// The trailing int is Java's own unexplained `writeInt(0)`.
pub fn stop_rotation(object_id: i32, degree: i32, speed: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::FINISH_ROTATING);
    w.write_i32(object_id);
    w.write_i32(degree);
    w.write_i32(speed);
    w.write_i32(0);
    w.into_bytes()
}
