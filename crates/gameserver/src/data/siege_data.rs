//! Siege control/flame tower spawns, parsed from `config/Siege.ini` (Java
//! `SiegeManager.load`'s `<Castle>ControlTowerN` / `<Castle>FlameTowerN =
//! x,y,z,npcId[,hp,zoneIds]` keys), keyed by castle id. Spawned onto the
//! battlefield at siege start alongside the guards.

use rustc_hash::FxHashMap;

use commons::config::PropertiesParser;

use crate::data::xml;
use crate::data::xml::attr_str;
use crate::model::siege::SiegeSpawn;

const SIEGE_CONFIG_FILE: &str = "config/Siege.ini";

/// `SiegeManager.load`'s scalar settings from `Siege.ini`, with Java's
/// defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SiegeSettings {
    /// `AttackerMaxClans`.
    pub attacker_max_clans: usize,
    /// `DefenderMaxClans`.
    pub defender_max_clans: usize,
    /// `MaxFlags`: headquarters a clan may have standing at once.
    pub max_flags: i32,
    /// `SiegeClanMinLevel`: to register, and for the leader's siege skills.
    pub siege_clan_min_level: i32,
    /// `SiegeLength`, in minutes.
    pub siege_length: i32,
    /// `BloodAllianceReward`: what an owner that holds its castle gains.
    pub blood_alliance_reward: i32,
    /// `SiegeCycle`: weeks between a castle's sieges.
    pub siege_cycle: i32,
    /// `AttackerRespawn`, in ms: how long an attacker who fell on a running
    /// siege waits before `RequestRestartPoint` moves them.
    pub attacker_respawn: i32,
}

impl Default for SiegeSettings {
    fn default() -> Self {
        Self {
            attacker_max_clans: 500,
            defender_max_clans: 500,
            max_flags: 1,
            siege_clan_min_level: 5,
            siege_length: 120,
            blood_alliance_reward: 1,
            siege_cycle: 2,
            attacker_respawn: 0,
        }
    }
}

impl SiegeSettings {
    pub fn load_from(file_path: &str) -> Self {
        let p = PropertiesParser::load(format!("{file_path}{SIEGE_CONFIG_FILE}"));
        let d = Self::default();
        let count = |key: &str, default: usize| {
            usize::try_from(p.get_int(key, default as i32)).unwrap_or(default)
        };
        Self {
            attacker_max_clans: count("AttackerMaxClans", d.attacker_max_clans),
            defender_max_clans: count("DefenderMaxClans", d.defender_max_clans),
            max_flags: p.get_int("MaxFlags", d.max_flags),
            siege_clan_min_level: p.get_int("SiegeClanMinLevel", d.siege_clan_min_level),
            siege_length: p.get_int("SiegeLength", d.siege_length),
            blood_alliance_reward: p.get_int("BloodAllianceReward", d.blood_alliance_reward),
            siege_cycle: p.get_int("SiegeCycle", d.siege_cycle),
            attacker_respawn: p.get_int("AttackerRespawn", d.attacker_respawn),
        }
    }
}

/// The nine castles, in `castle` table id order (the config keys are
/// prefixed with the castle name).
const CASTLE_NAMES: [(&str, i32); 9] = [
    ("Gludio", 1),
    ("Dion", 2),
    ("Giran", 3),
    ("Oren", 4),
    ("Aden", 5),
    ("Innadril", 6),
    ("Goddard", 7),
    ("Rune", 8),
    ("Schuttgart", 9),
];

/// Load the control + flame tower spawns per castle. Each `<Castle><Kind>Tower<N>`
/// value is `x,y,z,npcId[,…]`; we take the first four fields.
pub fn load_siege_towers(file_path: &str) -> FxHashMap<i32, Vec<SiegeSpawn>> {
    let p = PropertiesParser::load(format!("{file_path}{SIEGE_CONFIG_FILE}"));
    let mut out: FxHashMap<i32, Vec<SiegeSpawn>> = FxHashMap::default();
    for (name, castle_id) in CASTLE_NAMES {
        for kind in ["ControlTower", "FlameTower"] {
            for n in 1..20 {
                let key = format!("{name}{kind}{n}");
                if !p.contains_key(&key) {
                    break; // towers are numbered contiguously from 1
                }
                let nums: Vec<i32> = p
                    .get_string(&key, "")
                    .split(',')
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                if let [x, y, z, npc_id, ..] = nums[..] {
                    out.entry(castle_id).or_default().push(SiegeSpawn {
                        npc_id,
                        x,
                        y,
                        z,
                        heading: 0,
                    });
                }
            }
        }
    }
    out
}

/// The trap zones of each castle's flame towers, in `Siege.ini` order (the
/// `towerIndex` the chamberlain sells upgrades by): every field after the
/// first four of `<Castle>FlameTower<N>` (Java `TowerSpawn.getZoneList`).
pub fn load_flame_tower_zones(file_path: &str) -> FxHashMap<i32, Vec<Vec<i32>>> {
    let p = PropertiesParser::load(format!("{file_path}{SIEGE_CONFIG_FILE}"));
    let mut out: FxHashMap<i32, Vec<Vec<i32>>> = FxHashMap::default();
    for (name, castle_id) in CASTLE_NAMES {
        for n in 1..20 {
            let key = format!("{name}FlameTower{n}");
            if !p.contains_key(&key) {
                break;
            }
            let zones: Vec<i32> = p
                .get_string(&key, "")
                .split(',')
                .skip(4)
                .filter_map(|s| s.trim().parse().ok())
                .collect();
            out.entry(castle_id).or_default().push(zones);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gludio's first flame tower carries two trap zones, Aden's eight.
    #[test]
    fn loads_flame_tower_zones_from_dist() {
        let zones = load_flame_tower_zones(crate::data::DIST_GAME);
        assert_eq!(zones[&1], vec![vec![70017, 70019], vec![70018, 70020]]);
        assert_eq!(zones[&5][0].len(), 8);
    }

    /// The shipped `Siege.ini`, which is also Java's defaults.
    #[test]
    fn loads_siege_settings_from_dist() {
        let s = SiegeSettings::load_from(crate::data::DIST_GAME);
        assert_eq!(s, SiegeSettings::default());
        assert_eq!((s.siege_clan_min_level, s.blood_alliance_reward), (5, 1));
    }

    #[test]
    fn loads_siege_towers_from_dist() {
        let towers = load_siege_towers(crate::data::DIST_GAME);
        // Giran (castle 3) has both control (13002) and flame (13004) towers.
        let giran = towers.get(&3).expect("Giran towers");
        assert!(giran.iter().any(|s| s.npc_id == 13002), "a control tower");
        assert!(giran.iter().any(|s| s.npc_id == 13004), "a flame tower");
        // GludioControlTower1=-18325,112811,-2377,13002.
        let gludio = towers.get(&1).expect("Gludio towers");
        assert!(
            gludio
                .iter()
                .any(|s| s.npc_id == 13002 && s.x == -18325 && s.y == 112811 && s.z == -2377),
            "GludioControlTower1 parsed at its coords"
        );
    }
}

// ---------------------------------------------------------------------------
// The weekly siege calendar (`config/SiegeSchedule.xml`, Java
// `SiegeScheduleData`). G24 slice 1, PLAN_G24_SIEGE_SCHEDULE.md.
// ---------------------------------------------------------------------------

const SIEGE_SCHEDULE_FILE: &str = "config/SiegeSchedule.xml";

/// One castle's siege slot: the weekday (`Mon=0..Sun=6`), the hour of day, and
/// whether sieges are enabled for it.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct SiegeScheduleEntry {
    pub weekday: u32,
    pub hour: u32,
    pub enabled: bool,
}

/// `data/xsd`-validated `<schedule castleId day hour siegeEnabled …/>` rows.
pub fn load_siege_schedule(file_path: &str) -> FxHashMap<i32, SiegeScheduleEntry> {
    let mut out = FxHashMap::default();
    let path = format!("{file_path}{SIEGE_SCHEDULE_FILE}");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return out;
    };
    for event in xml::events_trimmed(&content) {
        match event {
            quick_xml::events::Event::Empty(e) | quick_xml::events::Event::Start(e)
                if e.name().as_ref() == "schedule" =>
            {
                let attr = |k: &str| attr_str(&e, k);
                let (Some(castle_id), Some(day), Some(hour)) = (
                    attr("castleId").and_then(|v| v.parse::<i32>().ok()),
                    attr("day").and_then(|v| weekday_from_name(&v)),
                    attr("hour").and_then(|v| v.parse::<u32>().ok()),
                ) else {
                    continue;
                };
                let enabled = attr("siegeEnabled").is_none_or(|v| v.eq_ignore_ascii_case("true"));
                out.insert(
                    castle_id,
                    SiegeScheduleEntry {
                        weekday: day,
                        hour,
                        enabled,
                    },
                );
            }
            _ => {}
        }
    }
    out
}

/// Day name → `Mon=0..Sun=6` (the convention `next_siege_millis` uses).
fn weekday_from_name(name: &str) -> Option<u32> {
    Some(match name.to_ascii_uppercase().as_str() {
        "MONDAY" => 0,
        "TUESDAY" => 1,
        "WEDNESDAY" => 2,
        "THURSDAY" => 3,
        "FRIDAY" => 4,
        "SATURDAY" => 5,
        "SUNDAY" => 6,
        _ => return None,
    })
}
