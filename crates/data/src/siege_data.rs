//! Siege control/flame tower spawns, parsed from `config/Siege.ini` (Java
//! `SiegeManager.load`'s `<Castle>ControlTowerN` / `<Castle>FlameTowerN =
//! x,y,z,npcId[,hp,zoneIds]` keys), keyed by castle id. Spawned onto the
//! battlefield at siege start alongside the guards.

use rustc_hash::FxHashMap;

use commons::config::PropertiesParser;

use crate::model::siege::SiegeSpawn;
use crate::xml;
use crate::xml::attr_str;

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

fn siege_config(file_path: &str) -> PropertiesParser {
    PropertiesParser::load(format!("{file_path}{SIEGE_CONFIG_FILE}"))
}

/// Load the control + flame tower spawns per castle. Each `<Castle><Kind>Tower<N>`
/// value is `x,y,z,npcId[,…]`; we take the first four fields.
pub fn load_siege_towers(file_path: &str) -> FxHashMap<i32, Vec<SiegeSpawn>> {
    siege_towers(&siege_config(file_path))
}

fn siege_towers(p: &PropertiesParser) -> FxHashMap<i32, Vec<SiegeSpawn>> {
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
    flame_tower_zones(&siege_config(file_path))
}

fn flame_tower_zones(p: &PropertiesParser) -> FxHashMap<i32, Vec<Vec<i32>>> {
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
    let path = format!("{file_path}{SIEGE_SCHEDULE_FILE}");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return FxHashMap::default();
    };
    parse_str(&content)
}

fn parse_str(content: &str) -> FxHashMap<i32, SiegeScheduleEntry> {
    let mut out = FxHashMap::default();
    for event in xml::events_trimmed(content) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Towers are numbered from 1 without a gap: the first missing number ends
    /// the list, a broken line is skipped. What follows a flame tower's first
    /// four fields is its trap zones.
    #[test]
    fn towers_and_their_trap_zones_come_from_the_castles_keys() {
        let p = PropertiesParser::from_content(
            "Siege.ini",
            "GludioControlTower1=10,20,-30,13002\n\
             GludioControlTower2=broken\n\
             GludioControlTower3=11,21,-31,13003\n\
             GludioControlTower5=1,1,1,13002\n\
             GludioFlameTower1=40,50,60,13004,70017,70019\n\
             GludioFlameTower2=41,51,61,13004\n\
             DionFlameTower1=42,52,62,13005,70020\n",
        );
        let tower = |npc_id, x, y, z| SiegeSpawn {
            npc_id,
            x,
            y,
            z,
            heading: 0,
        };
        let towers = siege_towers(&p);
        assert_eq!(
            towers[&1],
            [
                tower(13002, 10, 20, -30),
                tower(13003, 11, 21, -31),
                tower(13004, 40, 50, 60),
                tower(13004, 41, 51, 61),
            ]
        );
        assert_eq!(towers[&2], [tower(13005, 42, 52, 62)]);
        assert!(!towers.contains_key(&3), "Giran has no keys");

        let zones = flame_tower_zones(&p);
        assert_eq!(zones[&1], [vec![70017, 70019], vec![]]);
        assert_eq!(zones[&2], [vec![70020]]);
    }

    /// `siegeEnabled` is on unless the row says otherwise, the day's case does
    /// not matter, and a row with an unknown day or no hour is skipped.
    #[test]
    fn a_schedule_row_needs_a_castle_a_day_and_an_hour() {
        let schedule = parse_str(
            r#"<list>
                <schedule castleId="1" day="Sunday" hour="16" />
                <schedule castleId="2" day="MONDAY" hour="20" siegeEnabled="false" />
                <schedule castleId="3" day="SOMEDAY" hour="20" />
                <schedule castleId="4" day="MONDAY" />
            </list>"#,
        );
        let row = |castle: i32| {
            schedule
                .get(&castle)
                .map(|e| (e.weekday, e.hour, e.enabled))
        };
        assert_eq!(row(1), Some((6, 16, true)));
        assert_eq!(row(2), Some((0, 20, false)));
        assert_eq!(row(3), None);
        assert_eq!(row(4), None);
    }
}
