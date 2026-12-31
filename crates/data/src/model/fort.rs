use commons::number::ToNumber;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

use super::castle::CastleFunc;
use super::siege::SiegeSpawn;

pub const STATE_UNDECIDED: i32 = 0;
pub const STATE_INDEPENDENT: i32 = 1;
pub const STATE_CONTRACTED: i32 = 2;

pub const COMBAT_FLAG: i32 = 9819;

#[derive(Debug, Clone, Copy)]
pub struct FortGuard {
    pub spawn: SiegeSpawn,
    /// Seconds; 0 never comes back.
    pub respawn_delay: i32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CombatFlag {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub ground_oid: i32,
    pub carrier: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortRole {
    Resident,
    NpcCommander,
    Merchant,
    Envoy,
    Guard,
    /// The `N` of `<Name>CommanderN` in `FortSiege.ini`.
    Commander(i32),
}

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FortNpc {
    pub fort_id: i32,
    pub role: FortRole,
    pub spawn: SiegeSpawn,
    /// Seconds; 0 never comes back.
    pub respawn_delay: i32,
    /// A hit makes them shout only from this tick on.
    pub quiet_until: u64,
}

#[derive(Debug, Clone, Default)]
pub struct FortSpawns {
    /// `spawnType` 0: always there.
    pub residents: Vec<SiegeSpawn>,
    /// `spawnType` 1: gone during a siege.
    pub commanders: Vec<SiegeSpawn>,
    /// `spawnType` 2: gone from ten minutes before a siege.
    pub merchants: Vec<SiegeSpawn>,
    /// `spawnType` 3: there once the fortress is taken, each with its castle.
    pub envoys: Vec<(SiegeSpawn, i32)>,
    pub guards: Vec<FortGuard>,
}

#[derive(Debug, Clone, Default)]
pub struct Fort {
    pub id: i32,
    pub name: String,
    /// Epoch milliseconds, 0 for none.
    pub siege_date: i64,
    /// Epoch milliseconds, 0 for nobody.
    pub last_owned_time: i64,
    /// 0 = the rebel army.
    pub owner_id: i32,
    /// 0 = a small fortress (three barracks), 1 = a big one (five).
    pub fort_type: i32,
    pub state: i32,
    pub castle_id: i32,
    pub supply_level: i32,
    pub functions: BTreeMap<i32, CastleFunc>,
    /// HP added to a door by its upgrade.
    pub door_hp: FxHashMap<i32, i32>,
    pub spawns: FortSpawns,

    pub npcs: Vec<(i32, FortRole)>,
    pub merchant_there: bool,
    pub flags: Vec<CombatFlag>,

    pub task_seq: u64,
    /// The scheduler has no cancel, so a task carries its number and does
    /// nothing once it is no longer the one here.
    pub start_task: Option<u64>,
    pub end_task: Option<u64>,
    /// The barracks come back when this fires, unless all fall first.
    pub restore_task: Option<u64>,
    pub merchant_task: Option<u64>,
    pub owner_task: Option<u64>,
    pub envoy_task: Option<u64>,
    pub next_update_tick: u64,
}

impl Fort {
    pub fn arm(&mut self) -> u64 {
        self.task_seq += 1;
        self.task_seq
    }

    pub fn standing(&self, wanted: impl Fn(FortRole) -> bool) -> Vec<i32> {
        self.npcs
            .iter()
            .filter(|&&(_, role)| wanted(role))
            .map(|&(oid, _)| oid)
            .collect()
    }

    #[must_use]
    pub fn commanders(&self) -> Vec<i32> {
        self.npcs
            .iter()
            .filter_map(|&(_, role)| match role {
                FortRole::Commander(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    #[must_use]
    pub fn size(&self) -> i32 {
        if self.fort_type == 0 { 3 } else { 5 }
    }

    #[must_use]
    pub fn owned_seconds(&self, now_millis: i64) -> i32 {
        if self.last_owned_time == 0 {
            0
        } else {
            ((now_millis - self.last_owned_time) / 1000).to_i32()
        }
    }

    #[must_use]
    pub fn castle_of_envoy(&self, npc_id: i32) -> Option<i32> {
        self.spawns
            .envoys
            .iter()
            .find(|(s, _)| s.npc_id == npc_id)
            .map(|&(_, castle)| castle)
    }

    #[must_use]
    pub fn is_border(&self) -> bool {
        let first = self.spawns.envoys.first().map(|e| e.1);
        self.spawns.envoys.iter().any(|e| Some(e.1) != first)
    }
}
