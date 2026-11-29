//! Fortresses — Java `mechanics/siege/Fort` with its `FortSiege`, the slice
//! the Orc Fortress uses. The `fort` table holds Essence's one fortress,
//! 122; its battle lives in [`crate::game_loop::siege::orc_fortress`].

/// One `fort` row with its siege's runtime state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fort {
    pub id: i32,
    pub name: String,
    /// `fort.owner`, 0 for none.
    pub owner_clan_id: i32,
    /// `fort.siegeDate`, epoch ms (`Fort._siegeDate`).
    pub siege_date: i64,
    /// `fort.lastOwnedTime`, epoch ms: when the owner took it, 0 for none.
    pub last_owned_time: i64,
    /// `fort.fortType`: 0 for a small fortress.
    pub fort_type: i32,
    /// `FortSiege._isInProgress`.
    pub in_progress: bool,
    /// `FortSiege._isInPreparation`: the last 20 minutes before the start.
    pub in_preparation: bool,
    /// `FortSiege._hasSpawnedPreparationNpcs`.
    pub preparation_spawned: bool,
    /// `FortSiege._flagCount`.
    pub flag_count: i32,
    /// When the running siege's end task fires, epoch ms (`_siegeEnd`).
    pub siege_end: i64,
    /// Bumped by the start and the end; a scheduled step carrying an older
    /// value is stale.
    pub seq: u64,
    /// Bumped whenever the owner's timers (`FortUpdater`) start or stop; a
    /// timer carrying an older value is cancelled.
    pub updater_seq: u64,
    /// Each Combat Flag's `GREG_SPAWN` item variable, the Greg group it came
    /// from, by the flag's object id on the ground or in a bag.
    pub flag_groups: std::collections::HashMap<i32, String>,
    /// `FortSiege._attackerClans`: the clan ids, in the order added. Filled
    /// from [`Self::registered`] only by the siege's start (`loadSiegeClan`).
    pub attackers: Vec<i32>,
    /// This fortress's `fortsiege_clans` rows, as the table holds them —
    /// what `loadSiegeClan` and `FortSiegeManager.checkIsRegistered` read.
    pub registered: Vec<i32>,
    /// The attackers' headquarters, `(clan_id, flag oid)` (each attacking
    /// `SiegeClan`'s flags). A flag whose clan left the list stays standing.
    pub flags: Vec<(i32, i32)>,
    /// `FortSiege._siegeStartTask`: 0 for null, else the handle of the task
    /// it holds (see `ScheduledTask::OrcFortressCountdown`).
    pub start_task: u64,
    /// The last handle given out.
    pub start_task_handles: u64,
}

impl Fort {
    /// `Fort.getFortSize`: the barracks, 3 for a small fortress, else 5.
    pub fn fort_size(&self) -> i32 {
        if self.fort_type == 0 { 3 } else { 5 }
    }

    /// `Fort.getOwnedTime`: seconds since the owner took it, 0 when never
    /// owned.
    pub fn owned_time(&self, now_ms: i64) -> i32 {
        if self.last_owned_time == 0 {
            0
        } else {
            ((now_ms - self.last_owned_time) / 1000) as i32
        }
    }
}
