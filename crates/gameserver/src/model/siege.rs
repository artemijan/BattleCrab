//! Castle sieges — Java `model/siege/Siege`, the registration/state slice. Each
//! castle has a `Siege` holding the clans registered as attackers / defenders /
//! pending defenders and an in-progress flag. Loaded from `siege_clans` at boot.
//!
//! Scope: the registration/state slice — add/remove siege clans and the
//! start/stop transition. The siege combat this header once listed as "a later
//! milestone" landed with G24 and lives in `game_loop::siege`: control and
//! flame towers, siege flags, siege guards, the siege zone and its PvP,
//! teleport-to-siege, the scheduled window, and ownership-on-victory.

use enum_ordinalize::Ordinalize;

/// Java `Siege`'s `byte` type constants (the `siege_clans.type` column). These
/// are hand-numbered constants rather than an ordinal — `OWNER` is `-1` — so
/// the numbers live on the discriminants and `Ordinalize` derives the pair of
/// conversions from them (see `enums::Race`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn as_db, doc = "The `siege_clans.type` column value."))]
#[ordinalize(from_ordinal(pub const fn from_db, doc = "Inverse of [`SiegeClanType::as_db`] — `None` for a value no type has."))]
pub enum SiegeClanType {
    Owner = -1,
    Defender = 0,
    Attacker = 1,
    /// Java `DEFENDER_NOT_APPROVED` — a defender awaiting the owner's approval.
    DefenderPending = 2,
}

/// One `siege_clans` row.
#[derive(Debug, Clone, Copy)]
pub struct SiegeClan {
    pub clan_id: i32,
    pub kind: SiegeClanType,
}

/// A battlefield NPC spawn point — a siege guard (`castle_siege_guards`) or a
/// control/flame tower (`SiegeManager` config).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SiegeSpawn {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

/// A mercenary the castle owner has posted with a ticket (Java's
/// `castle_siege_guards` rows with `isHired = 1`, plus the ticket item lying on
/// the ground that marks the spot).
#[derive(Debug, Clone, Copy)]
pub struct Mercenary {
    pub item_id: i32,
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// The dropped ticket's object id — Java keeps the `Item` itself in
    /// `_droppedTickets` and decays it when the posting is undone. 0 for a row
    /// restored at boot before its ticket has been re-dropped.
    pub ticket_oid: i32,
}

/// A castle's siege (Java `Castle.getSiege()`).
#[derive(Debug, Clone)]
pub struct Siege {
    pub castle_id: i32,
    pub clans: Vec<SiegeClan>,
    /// Java `isInProgress()` — runtime only, not persisted in `siege_clans`.
    pub in_progress: bool,
    /// Java `_firstOwnerClanId` — the castle owner captured at siege start, so
    /// `endSiege` can tell "defender held" from "attacker captured" (0 = NPC).
    pub first_owner_clan_id: i32,
    /// Object ids of the NPCs (siege guards / towers) spawned for this siege,
    /// despawned at `endSiege`.
    pub spawned_npcs: Vec<i32>,
    /// Java `_controlTowerCount` — live control towers. Set on spawn,
    /// decremented as attackers destroy them.
    ///
    /// Two things read it. `ConditionPlayerCanResurrect` uses it to pick the
    /// *rejection message* when a normal resurrection is cast on a corpse
    /// during a siege — the revive is refused whatever the count says, so this
    /// only chooses between "the guardian tower has been destroyed…" and the
    /// generic battleground line (the Battleground Resurrection scroll 2393 and
    /// any AoE resurrection bypass the whole condition). And the castle mass
    /// gatekeeper stretches its evacuation timer from 30 s to **8 minutes**
    /// once the count hits 0, which is the real cost of losing the towers.
    ///
    /// It does **not** gate the restart-point respawn.
    pub control_tower_count: i32,
    /// Java attacker `SiegeClan.getFlag()` — HQ flags planted during the siege
    /// (owning clan id + flag npc oid). A flag is an attacker's respawn point
    /// (`getTeleToLocation(SIEGEFLAG)`) until a defender destroys it.
    pub flags: Vec<(i32, i32)>,
    /// Java `Clan._siegeKills` / `_siegeDeaths` as `clan id → (kills,
    /// deaths)`: the player kills made on this siege's field
    /// (`Player.onPlayerKill`'s siege branch), read by `/siegestatus` and
    /// zeroed when the siege ends. Java keeps the pair on the clan; a clan is
    /// on one field at a time, so they sit with the siege whose zone the kill
    /// happened in. Runtime only.
    pub kill_counts: std::collections::HashMap<i32, (i32, i32)>,
}

impl Siege {
    pub fn new(castle_id: i32) -> Self {
        Self {
            castle_id,
            clans: Vec::new(),
            in_progress: false,
            first_owner_clan_id: 0,
            spawned_npcs: Vec::new(),
            control_tower_count: 0,
            flags: Vec::new(),
            kill_counts: std::collections::HashMap::new(),
        }
    }

    /// `killerClan.addSiegeKill()` + `targetClan.addSiegeDeath()`.
    pub fn add_kill(&mut self, killer_clan_id: i32, killed_clan_id: i32) {
        self.kill_counts.entry(killer_clan_id).or_default().0 += 1;
        self.kill_counts.entry(killed_clan_id).or_default().1 += 1;
    }

    /// `Clan.getSiegeKills()`.
    pub fn kills_of(&self, clan_id: i32) -> i32 {
        self.kill_counts.get(&clan_id).map_or(0, |c| c.0)
    }

    /// `Clan.getSiegeDeaths()`.
    pub fn deaths_of(&self, clan_id: i32) -> i32 {
        self.kill_counts.get(&clan_id).map_or(0, |c| c.1)
    }

    /// `Siege.endSiege`'s `clearSiegeKills()` + `clearSiegeDeaths()` over
    /// both sides.
    pub fn clear_kill_counts(&mut self) {
        self.kill_counts.clear();
    }

    /// How many HQ flags a clan has planted (`SiegeClan.getNumFlags`).
    pub fn flag_count(&self, clan_id: i32) -> i32 {
        self.flags.iter().filter(|&&(c, _)| c == clan_id).count() as i32
    }

    /// A clan's HQ flag oid, if it has one (`getFlag(clan)` — the respawn point).
    pub fn flag_of(&self, clan_id: i32) -> Option<i32> {
        self.flags
            .iter()
            .find(|&&(c, _)| c == clan_id)
            .map(|&(_, oid)| oid)
    }

    pub fn add_flag(&mut self, clan_id: i32, npc_oid: i32) {
        self.flags.push((clan_id, npc_oid));
    }

    /// Drop a destroyed flag (`Siege.killedFlag`); returns whether one was removed.
    pub fn remove_flag(&mut self, npc_oid: i32) -> bool {
        let before = self.flags.len();
        self.flags.retain(|&(_, oid)| oid != npc_oid);
        self.flags.len() != before
    }

    /// Java `checkIsDefender(clan)` — registered as OWNER or DEFENDER. The
    /// *pending* defenders are deliberately not counted: Java's
    /// `getDefenderClans()` holds only approved ones, and an unapproved
    /// applicant is a spectator on the field, not a side.
    pub fn is_defender(&self, clan_id: i32) -> bool {
        self.clans.iter().any(|c| {
            c.clan_id == clan_id && matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender)
        })
    }

    /// Java `checkIsAttacker(clan)`.
    pub fn is_attacker(&self, clan_id: i32) -> bool {
        self.clans
            .iter()
            .any(|c| c.clan_id == clan_id && c.kind == SiegeClanType::Attacker)
    }

    /// Java `Player.getSiegeState()` for a member of `clan_id`: 1 attacker,
    /// 2 defender, 0 uninvolved.
    pub fn side_of(&self, clan_id: i32) -> u8 {
        if self.is_attacker(clan_id) {
            1
        } else if self.is_defender(clan_id) {
            2
        } else {
            0
        }
    }

    /// Any clan registered as an ATTACKER (`getAttackerClans().isEmpty()`).
    pub fn has_attackers(&self) -> bool {
        self.clans.iter().any(|c| c.kind == SiegeClanType::Attacker)
    }

    /// Whether `clan_id` is registered for this siege in any role
    /// (`SiegeManager.checkIsRegistered`, narrowed to this castle).
    pub fn is_registered(&self, clan_id: i32) -> bool {
        self.clans.iter().any(|c| c.clan_id == clan_id)
    }

    pub fn add_clan(&mut self, clan_id: i32, kind: SiegeClanType) {
        self.clans.push(SiegeClan { clan_id, kind });
    }

    /// Remove a clan from the siege; returns whether anything was removed.
    pub fn remove_clan(&mut self, clan_id: i32) -> bool {
        let before = self.clans.len();
        self.clans.retain(|c| c.clan_id != clan_id);
        self.clans.len() != before
    }

    /// A human-readable roster for the (unported) registration window.
    pub fn summary(&self) -> String {
        let count = |k: SiegeClanType| self.clans.iter().filter(|c| c.kind == k).count();
        format!(
            "attackers: {}, defenders: {}, pending defenders: {}",
            count(SiegeClanType::Attacker),
            count(SiegeClanType::Defender),
            count(SiegeClanType::DefenderPending),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `siege_clans.type` column: `OWNER` is `-1`, not an ordinal, so the
    /// numbers are pinned here — renumbering would silently re-side every
    /// registered clan in an existing database.
    #[test]
    fn siege_clan_type_db_values_round_trip() {
        let expected = [
            (SiegeClanType::Owner, -1),
            (SiegeClanType::Defender, 0),
            (SiegeClanType::Attacker, 1),
            (SiegeClanType::DefenderPending, 2),
        ];
        for (kind, db) in expected {
            assert_eq!(kind.as_db(), db, "{kind:?}");
            assert_eq!(SiegeClanType::from_db(db), Some(kind));
        }
        for db in [i32::MIN, -2, 3, i32::MAX] {
            assert_eq!(SiegeClanType::from_db(db), None, "{db}");
        }
    }
}
