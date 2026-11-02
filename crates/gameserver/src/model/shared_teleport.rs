//! Port of `managers/SharedTeleportManager` and `SharedTeleportHolder`: the
//! locations shared through chat, each good for five teleports.

use std::collections::HashMap;

/// `SharedTeleportManager.TELEPORT_COUNT`.
const TELEPORT_COUNT: i32 = 5;

/// Java `SharedTeleportHolder`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedTeleport {
    pub id: i32,
    pub name: String,
    count: i32,
    pub location: (i32, i32, i32),
}

impl SharedTeleport {
    /// `getCount`: never below 0.
    pub fn count(&self) -> i32 {
        self.count.max(0)
    }

    pub fn decrement_count(&mut self) {
        self.count -= 1;
    }
}

/// Java `SharedTeleportManager`. Nothing is ever removed.
#[derive(Debug, Default)]
pub struct SharedTeleports {
    teleports: HashMap<i32, SharedTeleport>,
    last_id: i32,
}

impl SharedTeleports {
    pub fn get(&self, id: i32) -> Option<&SharedTeleport> {
        self.teleports.get(&id)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut SharedTeleport> {
        self.teleports.get_mut(&id)
    }

    /// `nextId(creature)`: a new entry at the creature's position.
    pub fn next_id(&mut self, name: &str, location: (i32, i32, i32)) -> i32 {
        self.last_id += 1;
        let id = self.last_id;
        self.teleports.insert(
            id,
            SharedTeleport {
                id,
                name: name.to_string(),
                count: TELEPORT_COUNT,
                location,
            },
        );
        id
    }
}
