//! `config/Siege.ini`'s scalar keys and its `Relic` list (Java
//! `SiegeManager.load`). The control and flame towers are read by
//! `data::siege_data`.
//!
//! Differences: a malformed `Relic` entry throws in Java and stops the
//! manager's load; the port warns and skips it.

use std::collections::HashMap;

use commons::config::PropertiesParser;

use crate::model::siege::SiegeSpawn;

pub const SIEGE_CONFIG_FILE: &str = "config/Siege.ini";

#[derive(Debug, Clone)]
pub struct SiegeConfig {
    /// `SiegeCycle`, weeks.
    pub siege_cycle: i32,
    /// `AttackerMaxClans`.
    pub attacker_max_clans: i32,
    /// `AttackerRespawn`, millis before a dead attacker's restart runs.
    pub attacker_respawn_delay: i32,
    /// `DefenderMaxClans`.
    pub defender_max_clans: i32,
    /// `MaxFlags`.
    pub max_flags: i32,
    /// `SiegeClanMinLevel`.
    pub siege_clan_min_level: i32,
    /// `SiegeLength`, minutes.
    pub siege_length: i32,
    /// `BloodAllianceReward`.
    pub blood_alliance_reward: i32,
    /// `Relic = castleId,npcId,x,y,z;…`: the mercenary siege's relic per
    /// castle.
    pub relics: HashMap<i32, SiegeSpawn>,
}

impl Default for SiegeConfig {
    fn default() -> Self {
        Self {
            siege_cycle: 2,
            attacker_max_clans: 500,
            attacker_respawn_delay: 0,
            defender_max_clans: 500,
            max_flags: 1,
            siege_clan_min_level: 5,
            siege_length: 120,
            blood_alliance_reward: 1,
            relics: HashMap::new(),
        }
    }
}

impl SiegeConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, SIEGE_CONFIG_FILE);
        let d = Self::default();
        Self {
            siege_cycle: p.get_int("SiegeCycle", d.siege_cycle),
            attacker_max_clans: p.get_int("AttackerMaxClans", d.attacker_max_clans),
            attacker_respawn_delay: p.get_int("AttackerRespawn", d.attacker_respawn_delay),
            defender_max_clans: p.get_int("DefenderMaxClans", d.defender_max_clans),
            max_flags: p.get_int("MaxFlags", d.max_flags),
            siege_clan_min_level: p.get_int("SiegeClanMinLevel", d.siege_clan_min_level),
            siege_length: p.get_int("SiegeLength", d.siege_length),
            blood_alliance_reward: p.get_int("BloodAllianceReward", d.blood_alliance_reward),
            relics: parse_relics(&p.get_string("Relic", "")),
        }
    }
}

/// `relics.split(";")`, each `castleId,npcId,x,y,z`; a later entry for the
/// same castle replaces the earlier one (`HashMap.put`).
fn parse_relics(value: &str) -> HashMap<i32, SiegeSpawn> {
    let mut out = HashMap::new();
    for elem in value.split(';').filter(|e| !e.is_empty()) {
        let nums: Option<Vec<i32>> = elem.split(',').map(|s| s.parse().ok()).collect();
        match nums.as_deref() {
            Some(&[castle_id, npc_id, x, y, z, ..]) => {
                out.insert(
                    castle_id,
                    SiegeSpawn {
                        npc_id,
                        x,
                        y,
                        z,
                        heading: 0,
                    },
                );
            }
            _ => tracing::warn!("{SIEGE_CONFIG_FILE}: bad Relic entry {elem:?}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = SiegeConfig::load_from(crate::data::DIST_GAME);
        assert_eq!((c.siege_cycle, c.siege_length, c.max_flags), (2, 60, 1));
        assert_eq!(c.siege_clan_min_level, 3);
        assert_eq!((c.attacker_max_clans, c.defender_max_clans), (500, 500));
        assert_eq!((c.attacker_respawn_delay, c.blood_alliance_reward), (0, 0));
        let giran = &c.relics[&3];
        assert_eq!(
            (giran.npc_id, giran.x, giran.y, giran.z),
            (36792, 117723, 145089, -2645)
        );
        assert_eq!(c.relics[&7].npc_id, 36793);
        assert_eq!(c.relics.len(), 2);
    }
}
