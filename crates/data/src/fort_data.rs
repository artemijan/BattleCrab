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
        Self::parse(&PropertiesParser::load(format!(
            "{root}{FORT_SIEGE_CONFIG_FILE}"
        )))
    }

    fn parse(p: &PropertiesParser) -> Self {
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

    /// The numbered keys are read up to the first gap, and a fortress is asked
    /// for by the name with its spaces.
    #[test]
    fn commanders_and_flags_stop_at_the_first_missing_number() {
        let data = FortSiegeData::parse(&PropertiesParser::from_content(
            "FortSiege.ini",
            "ShantyCommander1 = 1,2,3,4,501\n\
             ShantyCommander2 = 5,6,7,8,502\n\
             ShantyCommander4 = 9,9,9,9,504\n\
             ShantyFlag1 = 1,2,3,900\n\
             ShantyFlag2 = 4,5,6\n\
             WhiteSandsCommander1 = 1,1,1,1,600\n",
        ));
        let shanty = data.commanders("Shanty");
        assert_eq!(shanty.len(), 2, "3 is missing, so 4 is not reached");
        assert_eq!(
            shanty[1],
            (
                SiegeSpawn {
                    npc_id: 502,
                    x: 5,
                    y: 6,
                    z: 7,
                    heading: 8,
                },
                2
            )
        );
        assert_eq!(data.flags("Shanty"), [(1, 2, 3)], "a flag needs an item");
        assert_eq!(data.commanders("White Sands")[0].0.npc_id, 600);
        assert!(data.commanders("Nowhere").is_empty());
    }
}
