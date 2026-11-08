//! `AdminCamera` — `//cam`, `//camex` and `//cam3` send the GM a
//! `SpecialCamera` on their target.
//!
//! Java quirks kept:
//! - Any target that is not a creature, or none, is
//!   `YOUR_TARGET_CANNOT_BE_FOUND`, before the arguments are read.
//! - The line is `split(" ")` and the part count must be exact: 12 for
//!   `//cam` (whose usage names ten values and which reads only those, so the
//!   twelfth part is required and ignored), 10 for `//camex`, 12 for `//cam3`.
//!   A value that is not an `int` escapes to the handler's exception line.
//! - `//cam` goes through `SpecialCamera`'s 11-argument constructor, which
//!   passes `duration` and `range` into each other's slots, so the range typed
//!   is what the wire carries as the duration.
//! - `//camex` goes through the "talker" constructor, which writes its
//!   duration as the range and 0 as the duration.

use super::send_sys_message;
use crate::network::server_packets as sp;
use crate::network::server_packets::sm_ids;
use crate::world::World;

pub(super) fn admin_camera(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let Some(target) = crate::game_loop::combat::target::current(world, gm)
        .filter(|&t| crate::game_loop::npc::is_creature(world, t))
    else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_TARGET_CANNOT_BE_FOUND,
        );
        return;
    };
    let com: Vec<&str> = commons::util::java_split(full, " ");
    let (needed, reads, usage) = match com[0] {
        "admin_cam" => (
            12,
            10,
            "Usage: //cam force angle1 angle2 time range duration relYaw relPitch isWide relAngle",
        ),
        "admin_camex" => (
            10,
            9,
            "Usage: //camex force angle1 angle2 time duration relYaw relPitch isWide relAngle",
        ),
        "admin_cam3" => (
            12,
            11,
            "Usage: //cam3 force angle1 angle2 time range duration relYaw relPitch isWide relAngle unk",
        ),
        _ => return,
    };
    if com.len() != needed {
        send_sys_message(world, client_id, usage);
        return;
    }
    let mut v = Vec::with_capacity(reads);
    for token in &com[1..=reads] {
        let Ok(n) = token.parse::<i32>() else {
            super::handler_nfe(world, client_id, full, token);
            return;
        };
        v.push(n);
    }
    let packet = match com[0] {
        // `new SpecialCamera(creature, force, a1, a2, time, range, duration, …)`
        // → `this(…, time, duration, range, …, 0)`.
        "admin_cam" => sp::special_camera(
            target, v[0], v[1], v[2], v[3], v[5], v[4], v[6], v[7], v[8], v[9], 0,
        ),
        // `this(creature, force, a1, a2, time, duration, 0, …, 0)`.
        "admin_camex" => sp::special_camera(
            target, v[0], v[1], v[2], v[3], v[4], 0, v[5], v[6], v[7], v[8], 0,
        ),
        _ => sp::special_camera(
            target, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10],
        ),
    };
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
}
