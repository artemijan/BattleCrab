//! The state lives here so that `World` does not name the Harnak ruins script.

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

#[derive(Default)]
pub struct Rooms(pub(crate) FxHashMap<RoomId, Room>);
