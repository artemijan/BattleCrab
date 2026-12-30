//! The arenas of Krateis' Cube (`data/KrateisCube.xml`) and of the Underground
//! Coliseum (`data/UndergroundColiseum.xml`): who may enter each, where they
//! stand, which doors move and what is paid.

use crate::xml;
use crate::xml::attr_str;
use quick_xml::events::{BytesStart, Event};
use tracing::{info, warn};

const KRATEIS_FILE: &str = "data/KrateisCube.xml";
const COLISEUM_FILE: &str = "data/UndergroundColiseum.xml";

/// `KrateisReward` / `UCReward`. The id −100 is PA points, −200 clan
/// reputation and −300 fame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ArenaReward {
    pub item_id: i32,
    pub amount: i64,
    pub use_modifier: bool,
}

/// `KrateiArena`'s template half.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct KrateisArena {
    pub id: i32,
    /// The Match Manager in the waiting room.
    pub manager: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub min_players: usize,
    pub max_players: usize,
    pub doors_a: Vec<i32>,
    pub doors_b: Vec<i32>,
    pub wait: Vec<(i32, i32, i32)>,
    pub battle: Vec<(i32, i32, i32)>,
    pub watchers: Vec<(i32, i32, i32)>,
    pub buffs: Vec<(i32, i32)>,
    pub rewards: Vec<ArenaReward>,
    pub min_points: i32,
    pub point_per_player: i32,
    pub point_per_mob: i32,
    pub exp_modifier: i64,
    pub sp_modifier: i64,
    pub door_rotation_secs: u64,
    pub watcher_rotation_secs: u64,
    pub respawn_secs: i32,
}

/// `UCPoint`: a room of the Underground Coliseum and the doors out of it.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ColiseumRoom {
    pub doors: Vec<i32>,
    pub at: (i32, i32, i32),
}

/// `UCArena`'s template half.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ColiseumArena {
    pub id: i32,
    pub min_level: i32,
    pub max_level: i32,
    /// The Entrance Manager.
    pub curator: i32,
    /// `(npc id, place)`, the blue team's first.
    pub towers: Vec<(i32, (i32, i32, i32))>,
    pub rooms: Vec<ColiseumRoom>,
    pub rewards: Vec<ArenaReward>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ArenaEventsData {
    pub krateis: Vec<KrateisArena>,
    pub coliseum: Vec<ColiseumArena>,
}

fn num<T: std::str::FromStr + Default>(e: &BytesStart, key: &str) -> T {
    attr_str(e, key)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_default()
}

fn place(e: &BytesStart) -> (i32, i32, i32) {
    (num(e, "x"), num(e, "y"), num(e, "z"))
}

fn list(e: &BytesStart, key: &str) -> Vec<i32> {
    attr_str(e, key)
        .unwrap_or_default()
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect()
}

fn reward(e: &BytesStart) -> ArenaReward {
    ArenaReward {
        item_id: num(e, "id"),
        amount: num(e, "amount"),
        // The datapack spells it so.
        use_modifier: attr_str(e, "useModifers").as_deref() == Some("true"),
    }
}

impl ArenaEventsData {
    pub fn load_from(file_path: &str) -> Self {
        let read = |file: &str| {
            let path = format!("{file_path}{file}");
            std::fs::read_to_string(&path)
                .inspect_err(|e| warn!("ArenaEventsData: cannot read {path}: {e}"))
                .unwrap_or_default()
        };
        let data = Self {
            krateis: parse_krateis(&read(KRATEIS_FILE)),
            coliseum: parse_coliseum(&read(COLISEUM_FILE)),
        };
        info!(
            "ArenaEventsData: Loaded {} Krateis' Cube and {} Underground Coliseum arenas.",
            data.krateis.len(),
            data.coliseum.len()
        );
        data
    }
}

fn parse_krateis(content: &str) -> Vec<KrateisArena> {
    let mut arenas: Vec<KrateisArena> = Vec::new();
    let mut section = String::new();
    for event in xml::events(content) {
        let (Event::Start(e) | Event::Empty(e)) = event else {
            continue;
        };
        let name = e.name().as_ref().to_string();
        if name == "arena" {
            arenas.push(KrateisArena {
                id: num(&e, "id"),
                manager: num(&e, "manager"),
                min_level: num(&e, "minLevel"),
                max_level: num(&e, "maxLevel"),
                min_players: num(&e, "minPlayers"),
                max_players: num(&e, "maxPlayers"),
                ..Default::default()
            });
            continue;
        }
        let Some(arena) = arenas.last_mut() else {
            continue;
        };
        match name.as_str() {
            "doorA" => arena.doors_a = list(&e, "list"),
            "doorB" => arena.doors_b = list(&e, "list"),
            "point" => match section.as_str() {
                "waitLocations" => arena.wait.push(place(&e)),
                "battleLocations" => arena.battle.push(place(&e)),
                "watcherLocations" => arena.watchers.push(place(&e)),
                _ => {}
            },
            "skill" => arena.buffs.push((num(&e, "id"), num(&e, "level"))),
            "item" => arena.rewards.push(reward(&e)),
            "set" => match attr_str(&e, "name").as_deref() {
                Some("minPoints") => arena.min_points = num(&e, "value"),
                Some("pointPerPlayer") => arena.point_per_player = num(&e, "value"),
                Some("pointPerMob") => arena.point_per_mob = num(&e, "value"),
                Some("expModifier") => arena.exp_modifier = num(&e, "value"),
                Some("spModifier") => arena.sp_modifier = num(&e, "value"),
                Some("doorRotationTime") => arena.door_rotation_secs = num(&e, "value"),
                Some("watcherRotationTime") => arena.watcher_rotation_secs = num(&e, "value"),
                Some("respawnTime") => arena.respawn_secs = num(&e, "value"),
                _ => {}
            },
            _ => section = name,
        }
    }
    arenas
}

fn parse_coliseum(content: &str) -> Vec<ColiseumArena> {
    let mut arenas: Vec<ColiseumArena> = Vec::new();
    for event in xml::events(content) {
        let (Event::Start(e) | Event::Empty(e)) = event else {
            continue;
        };
        let name = e.name().as_ref().to_string();
        if name == "arena" {
            arenas.push(ColiseumArena {
                id: num(&e, "id"),
                min_level: num(&e, "minLvl"),
                max_level: num(&e, "maxLvl"),
                curator: num(&e, "curator"),
                ..Default::default()
            });
            continue;
        }
        let Some(arena) = arenas.last_mut() else {
            continue;
        };
        match name.as_str() {
            "tower" => arena.towers.push((num(&e, "id"), place(&e))),
            "spawn" => arena.rooms.push(ColiseumRoom {
                doors: list(&e, "doors"),
                at: place(&e),
            }),
            "item" => arena.rewards.push(reward(&e)),
            _ => {}
        }
    }
    arenas
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `<point>` belongs to the last list opened, and every child to the
    /// last arena.
    #[test]
    fn points_go_to_the_list_they_stand_in() {
        let arenas = parse_krateis(
            r#"<list>
            <arena id="1">
                <doorA list="5, 6" />
                <waitLocations><point x="1" y="0" z="0" /></waitLocations>
                <battleLocations>
                    <point x="2" y="0" z="0" /><point x="3" y="0" z="0" />
                </battleLocations>
                <watcherLocations><point x="4" y="0" z="0" /></watcherLocations>
                <otherLocations><point x="5" y="0" z="0" /></otherLocations>
            </arena>
            <arena id="2">
                <battleLocations><point x="6" y="0" z="0" /></battleLocations>
            </arena>
            </list>"#,
        );
        assert_eq!(arenas.len(), 2);
        assert_eq!(arenas[0].doors_a, [5, 6]);
        assert_eq!(arenas[0].wait, [(1, 0, 0)]);
        assert_eq!(arenas[0].battle, [(2, 0, 0), (3, 0, 0)]);
        assert_eq!(arenas[0].watchers, [(4, 0, 0)]);
        assert_eq!(arenas[1].battle, [(6, 0, 0)]);
        assert!(arenas[1].wait.is_empty());
    }
}
