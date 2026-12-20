//! `config/FortSiege.ini` (Java `FortSiegeManager.load`): the siege settings
//! and, per fortress, the barracks commanders and the combat flags.

use commons::config::PropertiesParser;

use crate::model::siege::SiegeSpawn;

const FORT_SIEGE_CONFIG_FILE: &str = "config/FortSiege.ini";

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FortSiegeData {
    /// `JustToTerritory`.
    pub just_to_territory: bool,
    pub attacker_max_clans: usize,
    pub max_flags: i32,
    pub siege_clan_min_level: i32,
    /// Minutes.
    pub siege_length: i32,
    /// Minutes to take every barracks once the first falls.
    pub count_down_length: i32,
    /// Minutes from a siege's end to the merchant's return.
    pub merchant_respawn_delay: i32,
    /// `(<Name>CommanderN | <Name>FlagN, value)`.
    entries: Vec<(String, Vec<i32>)>,
}

/// The names `fort.sql` gives, without spaces, as the keys spell them.
const FORT_NAMES: [&str; 20] = [
    "Shanty",
    "Southern",
    "Hive",
    "Valley",
    "Ivory",
    "Narsell",
    "Bayou",
    "WhiteSands",
    "Borderland",
    "Swamp",
    "Archaic",
    "Floran",
    "Tanor",
    "Dragonspine",
    "Antharas",
    "Western",
    "Hunters",
    "Aaru",
    "Demon",
    "Monastic",
];

impl FortSiegeData {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load(format!("{root}{FORT_SIEGE_CONFIG_FILE}"));
        let mut entries = Vec::new();
        for name in FORT_NAMES {
            for key in (1..5)
                .map(|n| format!("{name}Commander{n}"))
                .chain((1..4).map(|n| format!("{name}Flag{n}")))
                .filter(|key| p.contains_key(key))
            {
                let numbers: Vec<i32> = p
                    .get_string(&key, "")
                    .split(',')
                    .filter_map(|v| v.trim().parse().ok())
                    .collect();
                if numbers.len() >= 4 {
                    entries.push((key, numbers));
                }
            }
        }
        Self {
            just_to_territory: p.get_bool("JustToTerritory", true),
            attacker_max_clans: p.get_int("AttackerMaxClans", 500) as usize,
            max_flags: p.get_int("MaxFlags", 1),
            siege_clan_min_level: p.get_int("SiegeClanMinLevel", 4),
            siege_length: p.get_int("SiegeLength", 60),
            count_down_length: p.get_int("CountDownLength", 10),
            merchant_respawn_delay: p.get_int("SuspiciousMerchantRespawnDelay", 180),
            entries,
        }
    }

    fn entry(&self, fort_name: &str, what: &str, n: i32) -> Option<&[i32]> {
        let key = format!("{}{what}{n}", fort_name.replace(' ', ""));
        self.entries
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_slice())
    }

    /// `getCommanderSpawnList`: the commanders with their number (1 archers,
    /// 2 guards, 3 support unit, 4 the general).
    pub fn commanders(&self, fort_name: &str) -> Vec<(SiegeSpawn, i32)> {
        let mut out = Vec::new();
        for n in 1..5 {
            let Some(&[x, y, z, heading, npc_id, ..]) = self.entry(fort_name, "Commander", n)
            else {
                break;
            };
            out.push((
                SiegeSpawn {
                    npc_id,
                    x,
                    y,
                    z,
                    heading,
                },
                n,
            ));
        }
        out
    }

    /// `getFlagList`: where the combat flags appear.
    pub fn flags(&self, fort_name: &str) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::new();
        for n in 1..4 {
            let Some(&[x, y, z, ..]) = self.entry(fort_name, "Flag", n) else {
                break;
            };
            out.push((x, y, z));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fortress_has_its_commanders_and_flags() {
        let data = FortSiegeData::load_from(crate::data::DIST_GAME);
        assert_eq!((data.siege_length, data.merchant_respawn_delay), (60, 180));
        assert_eq!((data.siege_clan_min_level, data.max_flags), (4, 1));
        for (name, barracks) in [("Shanty", 3), ("Southern", 4), ("White Sands", 3)] {
            let commanders = data.commanders(name);
            assert_eq!(commanders.len(), barracks, "{name}");
            assert_eq!(commanders[0].1, 1);
            assert_eq!(data.flags(name).len(), 3, "{name}");
        }
        assert!(data.commanders("Nowhere").is_empty());
    }
}
