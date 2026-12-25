//! The alarm state of the Harnak Underground Ruins' rooms (`World::harnak_rooms`).
//! The zone's behaviour is the script `scripts::ai::areas::talking_island::harnak_ruins`; the state lives
//! here so that `World` does not name the script. A demonic room changes which
//! NPC its spawn group places (the `who_spawns` script hook).

use rustc_hash::FxHashMap;

/// Floor and room, from 0.
pub(crate) type RoomId = (usize, usize);

#[derive(Default)]
pub struct Room {
    pub(crate) points: i32,
    pub(crate) damage: i32,
    pub(crate) stage: usize,
    pub(crate) demonic: bool,
}

/// What goes on in the rooms where somebody has killed.
#[derive(Default)]
pub struct Rooms(pub(crate) FxHashMap<RoomId, Room>);
