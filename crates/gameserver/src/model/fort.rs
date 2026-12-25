//! A fortress: Java `model/siege/Fort`, with what `FortSiege` and
//! `CombatFlag` keep while its siege runs. The registered clans live in the
//! siege map beside the castles' (`World::sieges`, keyed by residence id).

use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

use super::castle::CastleFunc;
use super::siege::SiegeSpawn;
use crate::world::World;

/// `Fort.getFortState()`: nothing said to the envoys yet.
pub const STATE_UNDECIDED: i32 = 0;
/// The owner sent the envoys away.
pub const STATE_INDEPENDENT: i32 = 1;
/// The owner signed with a castle ([`Fort::castle_id`]).
pub const STATE_CONTRACTED: i32 = 2;

/// `FortSiege.isInProgress()`: the fort's entry in the shared siege map
/// (`World::sieges`, keyed by residence id) is running.
pub(crate) fn is_under_siege(world: &World, fort_id: i32) -> bool {
    world.sieges.get(&fort_id).is_some_and(|s| s.in_progress)
}

/// The combat flag (`FortSiegeManager.isCombat`).
pub const COMBAT_FLAG: i32 = 9819;

/// One `fort_siege_guards` row.
#[derive(Debug, Clone, Copy)]
pub struct FortGuard {
    pub spawn: SiegeSpawn,
    /// Seconds; 0 never comes back.
    pub respawn_delay: i32,
}

/// Java `CombatFlag`: one of the flags that appear when every barracks is
/// taken.
#[derive(Debug, Clone, Copy, Default)]
pub struct CombatFlag {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// The flag lying on the ground, 0 for none.
    pub ground_oid: i32,
    /// Who carries it, 0 for nobody.
    pub carrier: i32,
}

/// What an NPC of a fortress is there for, which decides when it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortRole {
    Resident,
    /// The peaceful commander of the archers, the guards and the support unit.
    NpcCommander,
    Merchant,
    Envoy,
    /// The garrison of a siege.
    Guard,
    /// `<Name>CommanderN` of `FortSiege.ini`, to be killed in a siege.
    Commander(i32),
}

/// One NPC of a fortress, so it comes back when its corpse is gone.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FortNpc {
    pub fort_id: i32,
    pub role: FortRole,
    pub spawn: SiegeSpawn,
    /// Seconds; 0 never comes back.
    pub respawn_delay: i32,
    /// `FortCommander._canTalk`: the tick from which a hit makes them shout.
    pub quiet_until: u64,
}

/// The `fort_spawnlist` rows of one fortress by `spawnType`.
#[derive(Debug, Clone, Default)]
pub struct FortSpawns {
    /// 0: always there.
    pub residents: Vec<SiegeSpawn>,
    /// 1: the NPC commanders, gone during a siege.
    pub commanders: Vec<SiegeSpawn>,
    /// 2: the suspicious merchant, gone ten minutes before a siege.
    pub merchants: Vec<SiegeSpawn>,
    /// 3: the castles' envoys, there once the fortress is taken, each with its
    /// castle.
    pub envoys: Vec<(SiegeSpawn, i32)>,
    /// `fort_siege_guards`.
    pub guards: Vec<FortGuard>,
}

#[derive(Debug, Clone, Default)]
pub struct Fort {
    pub id: i32,
    pub name: String,
    /// Epoch milliseconds, 0 for none.
    pub siege_date: i64,
    /// When the owner took it, epoch milliseconds, 0 for nobody.
    pub last_owned_time: i64,
    /// The owning clan, 0 for the rebel army.
    pub owner_id: i32,
    /// 0 a small fortress (three barracks), 1 a big one (five).
    pub fort_type: i32,
    /// [`STATE_UNDECIDED`] and its siblings.
    pub state: i32,
    /// The castle it is contracted to.
    pub castle_id: i32,
    pub supply_level: i32,
    pub functions: BTreeMap<i32, CastleFunc>,
    /// `fort_doorupgrade`: HP added to a door.
    pub door_hp: FxHashMap<i32, i32>,
    pub spawns: FortSpawns,

    /// The NPCs standing now.
    pub npcs: Vec<(i32, FortRole)>,
    /// `_isSuspiciousMerchantSpawned`.
    pub merchant_there: bool,
    pub flags: Vec<CombatFlag>,

    /// The last number [`Fort::arm`] gave.
    pub task_seq: u64,
    /// `_siegeStartTask`: a countdown runs. The scheduler has no cancel, so a
    /// task carries its number and does nothing once it is no longer this one.
    pub start_task: Option<u64>,
    /// `_siegeEnd`.
    pub end_task: Option<u64>,
    /// `_siegeRestore`: the barracks come back unless all fall first.
    pub restore_task: Option<u64>,
    pub merchant_task: Option<u64>,
    /// `_fortUpdater`: both its tasks, until the owner changes.
    pub owner_task: Option<u64>,
    /// The envoys leave.
    pub envoy_task: Option<u64>,
    /// The tick of the next periodic update, 0 for none.
    pub next_update_tick: u64,
}

impl Fort {
    /// A number for a task about to be scheduled.
    pub fn arm(&mut self) -> u64 {
        self.task_seq += 1;
        self.task_seq
    }

    /// The NPCs standing now whose role `wanted` accepts.
    pub fn standing(&self, wanted: impl Fn(FortRole) -> bool) -> Vec<i32> {
        self.npcs
            .iter()
            .filter(|&&(_, role)| wanted(role))
            .map(|&(oid, _)| oid)
            .collect()
    }

    /// The siege commanders still alive, by their number.
    pub fn commanders(&self) -> Vec<i32> {
        self.npcs
            .iter()
            .filter_map(|&(_, role)| match role {
                FortRole::Commander(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    /// `Fort.getFortSize()`.
    pub fn size(&self) -> i32 {
        if self.fort_type == 0 { 3 } else { 5 }
    }

    /// `Fort.getOwnedTime()`, in seconds.
    pub fn owned_seconds(&self, now_millis: i64) -> i32 {
        if self.last_owned_time == 0 {
            0
        } else {
            ((now_millis - self.last_owned_time) / 1000) as i32
        }
    }

    /// `Fort.getCastleIdByAmbassador(npcId)`.
    pub fn castle_of_envoy(&self, npc_id: i32) -> Option<i32> {
        self.spawns
            .envoys
            .iter()
            .find(|(s, _)| s.npc_id == npc_id)
            .map(|&(_, castle)| castle)
    }

    /// `Fort.isBorderFortress()`: envoys of more than one castle come here.
    pub fn is_border(&self) -> bool {
        let first = self.spawns.envoys.first().map(|e| e.1);
        self.spawns.envoys.iter().any(|e| Some(e.1) != first)
    }
}
