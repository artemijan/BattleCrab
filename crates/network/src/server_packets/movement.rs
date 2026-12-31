//! Movement and location packets, plus the `ActionFailed` terminator.

use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;
use data::model::skill::effects::FlyTiming;

/// Port of `serverpackets/ActionFailed.STATIC_PACKET` — the "request consumed"
/// terminator Java sends after (almost) every `Action`/movement request,
/// success or not. `castingType` 0; [`action_failed_bar`] for the others.
#[must_use]
pub fn action_failed() -> Vec<u8> {
    action_failed_bar(0)
}

/// `ActionFailed.get(SkillCastingType)`: the terminator for one casting bar
/// (`getClientBarId()`: NORMAL 0, `NORMAL_SECOND` 1, …).
#[must_use]
pub fn action_failed_bar(casting_bar_id: i32) -> Vec<u8> {
    opcodes::ACTION_FAIL.ints(&[casting_bar_id])
}

/// Port of `serverpackets/ValidateLocation` — the server's "you are actually
/// here" correction to a drifted client (`ValidatePosition` reply).
#[must_use]
pub fn validate_location(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    opcodes::VALIDATE_LOCATION.packet(&[
        I32(object_id),
        I32(x),
        I32(y),
        I32(z),
        I32(heading),
        U8(1), // Java's unlabelled trailing byte (0xFF in Interlude)
    ])
}

/// Port of `serverpackets/StopMove`.
#[must_use]
pub fn stop_move(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    opcodes::STOP_MOVE.ints(&[object_id, x, y, z, heading])
}

/// Port of `serverpackets/ChangeMoveType` — walk/run toggle broadcast (Java
/// `Creature.setRunning`/`setWalking`).
#[must_use]
pub fn change_move_type(object_id: i32, running: bool) -> Vec<u8> {
    // The last one is Java's "c2".
    opcodes::CHANGE_MOVE_TYPE.ints(&[object_id, i32::from(running), 0])
}

/// Port of `serverpackets/ObservationMode` — put the client into spectator mode
/// looking at `(x, y, z)`. The two trailing ints are Java's own
/// `// TODO: Find me`, sent verbatim.
#[must_use]
pub fn observation_mode(x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::OBSERVER_START.ints(&[x, y, z, 0, 0xc0])
}

/// Port of `serverpackets/ObservationReturn` — leave spectator mode, back at
/// `(x, y, z)`.
#[must_use]
pub fn observation_return(x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::OBSERVER_END.ints(&[x, y, z])
}

/// Port of `serverpackets/MoveToPawn` — "walk toward that creature, stopping
/// at `distance`" (chasing/follow movement; plain destination moves use
/// `MoveToLocation`).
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

/// Port of `serverpackets/TeleportToLocation` (fade-style, like Java's
/// constant 0).
#[must_use]
pub fn teleport_to_location(object_id: i32, x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    const FADE: i32 = 0; // instant is 1
    const TELEPORT_TYPE: i32 = 0; // the client's `TeleportType`
    opcodes::TELEPORT_TO_LOCATION.ints(&[object_id, x, y, z, FADE, heading, TELEPORT_TYPE])
}

/// Port of `serverpackets/FlyToLocation` with a zero `flySpeed`/`flyDelay`/
/// `animationSpeed` tail; [`fly_to_location_timed`] takes the three.
#[must_use]
pub fn fly_to_location(
    object_id: i32,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    fly_type: data::enums::FlyType,
) -> Vec<u8> {
    fly_to_location_timed(object_id, from, to, fly_type, FlyTiming::default())
}

/// [`fly_to_location`] with its trailing fly speed, delay and animation
/// speed.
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

/// Port of `serverpackets/ExTeleportToLocationActivate` — the "teleport
/// finished" packet `Creature.teleToLocation` sends to the player right
/// after `setXYZ`. Without it the client never leaves the black loading
/// screen (it does not act on `TeleportToLocation` alone).
///
/// Only the object id is sent, which our client compares with its own. Java
/// repeats the whole `TeleportToLocation` body; nothing reads the rest.
#[must_use]
pub fn ex_teleport_to_location_activate(object_id: i32) -> Vec<u8> {
    opcodes::EX_TELEPORT_TO_LOCATION_ACTIVATE.ints(&[object_id])
}

/// Java `SayuneType.START_LOC` — the first hop, onto a junction.
pub const SAYUNE_START_LOC: i32 = 0;
/// Java `SayuneType.MULTI_WAY_LOC` — a junction offering its choices.
pub const SAYUNE_MULTI_WAY_LOC: i32 = 1;
/// Java `SayuneType.ONE_WAY_LOC` — a single hop to one point.
pub const SAYUNE_ONE_WAY_LOC: i32 = 2;

/// Port of `serverpackets/sayune/ExNotifyFlyMoveStart` — no body; tells the
/// client a Sayune jump can start here.
#[must_use]
pub fn ex_notify_fly_move_start() -> Vec<u8> {
    opcodes::EX_NOTIFY_FLY_MOVE_START.packet(&[])
}

/// Port of `serverpackets/sayune/ExFlyMove` — the jumper's own Sayune flight
/// through `locations`, each `(entry id, x, y, z)`.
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
    w.write_i32(0); // height (the client only logs it)
    w.write_i32(map_id);
    w.write_i32(locations.len().to_i32());
    for &(id, x, y, z) in locations {
        w.write_i32(id);
        w.write_i32(0); // unused: stored with the point, never read back
        w.write_i32(x);
        w.write_i32(y);
        w.write_i32(z);
    }
    w.into_bytes()
}

/// Port of `serverpackets/sayune/ExFlyMoveBroadcast` — another player's Sayune
/// jump from `current` to `target`.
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
        0, // ?
        current.0,
        current.1,
        current.2,
    ])
}

/// Port of `serverpackets/Ride` — mount / dismount broadcast. `ride_type` is the
/// `MountType` ordinal (0 none, 1 strider, 2 wyvern, 3 wolf); `mount_npc_id` is
/// sent as `+ 1_000_000` *unconditionally* — Java's ctor is a bare
/// `player.getMountNpcId() + 1000000`, so a dismount (npc id 0) puts 1000000 on
/// the wire, not 0. The `CharInfo` mount field, by contrast, does have Java's
/// `== 0 ? 0` guard; the two are not the same expression.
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

/// Port of `serverpackets/MoveToLocation` with an explicit destination —
/// unlike `enter_world::move_to_location` (which always sends dest==current
/// for the enter-world burst), this is the real move-start packet, broadcast
/// once to the mover *and* other known players (the client only starts
/// walking on the server's confirmation; Java's `Player.broadcastPacket`
/// includes self).
#[must_use]
pub fn move_to_location(object_id: i32, dest: (i32, i32, i32), from: (i32, i32, i32)) -> Vec<u8> {
    opcodes::MOVE_TO_LOCATION.ints(&[object_id, dest.0, dest.1, dest.2, from.0, from.1, from.2])
}

/// Port of `serverpackets/ExServerPrimitive` (FE:11) — the debug drawing
/// packet (`//debug` doors/geodata/movement visualizers). `name` keys the
/// drawing client-side: re-sending the same name replaces the previous
/// geometry, which is how a drawing is moved or cleared (a single
/// zero-length black line at z −16000 is Java's "erase" idiom).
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

/// One labelled point of an [`ex_server_primitive_with_points`] drawing
/// (Java `ExServerPrimitive.addPoint`).
pub struct PrimitivePoint<'a> {
    pub name: &'a str,
    pub rgb: u32,
    pub name_colored: bool,
    pub at: (i32, i32, i32),
}

/// [`ex_server_primitive`] with points as well as lines: Java writes every
/// point (type 1) before every line (type 2).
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
    w.write_i32(65535); // display range/angle (Java constant)
    w.write_i32(65535);
    w.write_i32((points.len() + lines.len()).to_i32());
    let rgb_of = |w: &mut PacketWriter, rgb: u32| {
        let [blue, green, red, _] = rgb.to_le_bytes();
        w.write_i32s(&[red, green, blue].map(i32::from));
    };
    for p in points {
        w.write_u8(1); // type: point
        w.write_string(p.name);
        rgb_of(&mut w, p.rgb);
        w.write_i32(i32::from(p.name_colored));
        w.write_i32(p.at.0);
        w.write_i32(p.at.1);
        w.write_i32(p.at.2);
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
#[must_use]
pub fn start_rotation(object_id: i32, degree: i32, side: i32, speed: i32) -> Vec<u8> {
    opcodes::START_ROTATING.ints(&[object_id, degree, side, speed])
}

/// Port of `serverpackets/StopRotation` — the settle half of the pair above.
/// The trailing int is Java's own unexplained `writeInt(0)`.
#[must_use]
pub fn stop_rotation(object_id: i32, degree: i32, speed: i32) -> Vec<u8> {
    opcodes::FINISH_ROTATING.ints(&[object_id, degree, speed, 0])
}
