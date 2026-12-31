//! `PVP.ini` — the flag timers, the reputation bounds, and the anti-feed
//! block.
//!
//! Three of this file's keys were already read elsewhere and stay where they
//! are (`VampiricAttackAffectsPvP` / `MpVampiricAttackAffectsPvP` in
//! `character`, `MinimumPKRequiredToDrop` in `rates`) — moving them would be
//! churn for its own sake. What this module adds is the block that was
//! hardcoded to the shipped values.
//!
//! **The anti-feed keys are parsed and inert, deliberately.**
//! `AntiFeedEnable = False` on this dist, and Java's `AntiFeedManager` checks
//! it first in every entry point, so the whole manager is dead weight here —
//! the dualbox, disconnected-as-dualbox and interval keys below only ever
//! matter once it is switched on. They are carried so the values are visible
//! and so turning the flag on is a code change in one place rather than a
//! hunt; the manager itself is not ported.

use commons::ini_settings;

pub const PVP_CONFIG_FILE: &str = "config/PVP.ini";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "the on/off keys of PVP.ini")]
pub struct PvpConfig {
    /// `PvPVsNormalTime` (ms) — how long the flag lasts after a hostile action
    /// toward a **clean** target.
    pub pvp_normal_time_ms: i32,
    /// `PvPVsPvPTime` (ms) — the shorter flag when the target is already a PK
    /// or flagged (`checkIfPvP`).
    pub pvp_pvp_time_ms: i32,
    /// `MaxReputation` — the ceiling `Player.setReputation` clamps to (500).
    pub max_reputation: i32,
    /// `ReputationIncrease` — what killing a PK within ±10 levels pays back
    /// (100).
    pub reputation_increase: i32,
    /// `CanGMDropEquipment` (Java `KARMA_DROP_GM`) — whether a GM's corpse
    /// drops like anyone else's. False here, so a GM never drops.
    pub karma_drop_gm: bool,
    /// `AntiFeedEnable` — the master switch for everything below. **False**;
    /// see the module note.
    pub antifeed_enable: bool,
    pub antifeed_dualbox: bool,
    pub antifeed_disconnected_as_dualbox: bool,
    /// `AntiFeedInterval` (ms).
    pub antifeed_interval_ms: i32,
}

impl PvpConfig {
    /// The flag duration in 100 ms ticks, which is what the `PvP` flag task
    /// counts in.
    #[must_use]
    pub fn normal_ticks(&self) -> u64 {
        crate::model::ticks::ms_to_ticks(self.pvp_normal_time_ms)
    }
    #[must_use]
    pub fn pvp_ticks(&self) -> u64 {
        crate::model::ticks::ms_to_ticks(self.pvp_pvp_time_ms)
    }
}

// The dist's own values, so a test world matches production without reading
// the file.
ini_settings!(PvpConfig, PVP_CONFIG_FILE, {
    pvp_normal_time_ms: get_int("PvPVsNormalTime", 120_000),
    pvp_pvp_time_ms: get_int("PvPVsPvPTime", 60_000),
    max_reputation: get_int("MaxReputation", 500),
    reputation_increase: get_int("ReputationIncrease", 100),
    karma_drop_gm: get_bool("CanGMDropEquipment", false),
    antifeed_enable: get_bool("AntiFeedEnable", false),
    antifeed_dualbox: get_bool("AntiFeedDualbox", true),
    antifeed_disconnected_as_dualbox: get_bool("AntiFeedDisconnectedAsDualbox", true),
    antifeed_interval_ms: get_int("AntiFeedInterval", 120),
});
