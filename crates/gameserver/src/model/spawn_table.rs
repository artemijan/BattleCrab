//! Java's `SpawnTable` for the spawns made while the server runs: the
//! `new Spawn(template)` objects that `AdminSpawn`, `//circlespawn` and
//! `//recall_npc` build. Static spawn lines keep their own respawn path
//! (`Npc::spawn_ref`); these carry their `Spawn` state here.
//!
//! The behaviour lives in `game_loop::npc::spawn_table`.

use std::collections::HashMap;

/// One Java `Spawn`, reduced to the state its methods read.
#[derive(Debug, Clone)]
pub struct RuntimeSpawn {
    pub npc_id: i32,
    /// `setXYZ`.
    pub loc: (i32, i32, i32),
    pub heading: i32,
    /// `_maximumCount` (`setAmount`).
    pub amount: i32,
    /// `_respawnMinDelay` / `_respawnMaxDelay`, in ms (`setRespawnDelay`).
    pub respawn_min_ms: i64,
    pub respawn_max_ms: i64,
    /// `setInstanceId`; 0 is the open world.
    pub instance_id: i32,
    /// `_doRespawn`.
    pub do_respawn: bool,
    /// `_spawnedNpcs`, oldest first; `_currentCount` is its length.
    pub spawned: Vec<i32>,
    /// `_scheduledCount`.
    pub scheduled: i32,
}

impl RuntimeSpawn {
    /// `new Spawn(template)` then `setXYZ`, `setAmount`, `setHeading` and
    /// `setRespawnDelay(secs)`.
    pub fn new(
        npc_id: i32,
        loc: (i32, i32, i32),
        heading: i32,
        amount: i32,
        respawn_secs: i32,
    ) -> Self {
        let mut spawn = Self {
            npc_id,
            loc,
            heading,
            amount,
            respawn_min_ms: 0,
            respawn_max_ms: 0,
            instance_id: 0,
            do_respawn: true,
            spawned: Vec::new(),
            scheduled: 0,
        };
        spawn.set_respawn_delay(respawn_secs);
        spawn
    }

    /// `setRespawnDelay(delay, 0)`: non-zero delays are clamped to one second.
    pub fn set_respawn_delay(&mut self, delay_secs: i32) {
        let ms = if delay_secs != 0 {
            i64::from(delay_secs.max(1)) * 1000
        } else {
            0
        };
        self.respawn_min_ms = ms;
        self.respawn_max_ms = ms;
    }

    /// `getRespawnDelay()`: the mean of the window, in ms.
    pub fn respawn_delay_ms(&self) -> i64 {
        (self.respawn_min_ms + self.respawn_max_ms) / 2
    }
}

/// `SpawnTable`, runtime half.
#[derive(Debug, Default)]
pub struct SpawnTable {
    pub spawns: HashMap<u32, RuntimeSpawn>,
    pub next_id: u32,
    /// The datapack's `data/spawns`: the static templates' files live under
    /// it (`SpawnTemplate.file`) and `SpawnData.OTHER_XML_FOLDER` is its
    /// `Others`. `None` keeps `addNewSpawn` and `deleteSpawn` from touching
    /// disk, which is what a world built outside the game loop (tests, tools)
    /// wants.
    pub spawns_dir: Option<std::path::PathBuf>,
}

/// Marks an NPC placed by a static spawn line, so its `Npc::spawn_ref` is
/// genuine (minions and script spawns carry a placeholder `(0, 0, 0)`).
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct SpawnLineNpc;

/// Marks an NPC as spawned by the [`RuntimeSpawn`] with this id
/// (Java `Npc.getSpawn()` for a runtime spawn).
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct RuntimeSpawnRef(pub u32);
