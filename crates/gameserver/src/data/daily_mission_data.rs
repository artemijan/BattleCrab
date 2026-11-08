//! Port of `data/xml/DailyMissionData` — `data/DailyMission.xml`, the
//! daily mission window's rows and the handler each one runs.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const DAILY_MISSION_FILE: &str = "data/DailyMission.xml";

/// `AbstractDailyMissionHandler.MISSION_LEVEL_POINTS`.
pub const MISSION_LEVEL_POINTS: i32 = 97224;
/// `AbstractDailyMissionHandler.CLAN_EXP`.
pub const CLAN_EXP: i32 = 94481;

/// The `DailyMissionMasterHandler` handlers a row of the dist names. Java's
/// `quest`, `siege`, `boss`, `fishing`, `purge` and `useitem` handlers are
/// registered too, but no row uses them, and they are not ported.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MissionHandler {
    /// `minLevel`, `dualclass`.
    Level {
        min_level: i32,
        dual_class: bool,
    },
    LoginWeekend,
    LoginMonth,
    /// `winOnly`.
    Olympiad {
        win_only: bool,
    },
    /// `minLevel` (0 = any), `maxLevel`, `ids`. `startHour` / `endHour` are
    /// not ported: no row sets them, so Java's window test always passes.
    Monster {
        min_level: i32,
        max_level: i32,
        ids: Vec<i32>,
    },
    /// No row sets `kind`, so Java registers no listener: inert.
    Spirit,
    JoinClan,
    EnchantHenna,
    /// A raid boss killed inside an instance.
    Boss,
    /// A won catch; `minLevel`, `maxLevel` bound the player.
    Fishing {
        min_level: i32,
        max_level: i32,
    },
    /// Each subjugation gacha reward; `minLevel`, `maxLevel`.
    Purge {
        min_level: i32,
        max_level: i32,
    },
    /// A quest finished as `QuestType.DAILY`.
    Quest,
    /// Opens for the online members of every clan in a starting castle
    /// siege; `minLevel`, `maxLevel`.
    Siege {
        min_level: i32,
        max_level: i32,
    },
    /// An item whose handler's `onItemUse` returned true; `minLevel`,
    /// `maxLevel`, `itemIds` (an empty list never counts). No row uses it.
    UseItem {
        min_level: i32,
        max_level: i32,
        item_ids: Vec<i32>,
    },
}

/// Java `DailyMissionDataHolder`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DailyMission {
    pub id: i32,
    pub rewards: Vec<(i32, i64)>,
    pub class_restriction: Vec<i32>,
    pub required_completions: i32,
    pub daily_reset: bool,
    pub is_one_time: bool,
    pub main_class_only: bool,
    pub dual_class_only: bool,
    pub displayed_when_not_available: bool,
    /// The handler's `level` param, -1 when absent (no row sets it).
    pub level_param: i32,
    pub handler: Option<MissionHandler>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct DailyMissionData {
    /// `_dailyMissionData`: grouped by id, ids in first-seen order (the
    /// `LinkedHashMap` it is flattened from).
    missions: Vec<DailyMission>,
}

impl DailyMissionData {
    /// The mission-level-points rewards are dropped when no season is set,
    /// as Java's parse does.
    pub fn load_from(file_path: &str, mission_season: i32) -> Self {
        let mut groups: Vec<(i32, Vec<DailyMission>)> = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{DAILY_MISSION_FILE}")) {
            for m in parse(&content, mission_season) {
                match groups.iter_mut().find(|(id, _)| *id == m.id) {
                    Some((_, list)) => list.push(m),
                    None => groups.push((m.id, vec![m])),
                }
            }
        }
        info!("DailyMissionData: Loaded {} one day rewards.", groups.len());
        Self {
            missions: groups.into_iter().flat_map(|(_, l)| l).collect(),
        }
    }

    /// `isAvailable`.
    pub fn is_available(&self) -> bool {
        !self.missions.is_empty()
    }

    pub fn all(&self) -> &[DailyMission] {
        &self.missions
    }

    /// `getDailyMissionData(id)`.
    pub fn by_id(&self, id: i32) -> impl Iterator<Item = &DailyMission> {
        self.missions.iter().filter(move |m| m.id == id)
    }

    #[cfg(test)]
    pub fn from_missions(missions: Vec<DailyMission>) -> Self {
        Self { missions }
    }
}

fn parse(content: &str, mission_season: i32) -> Vec<DailyMission> {
    let mut out = Vec::new();
    let mut cur: Option<DailyMission> = None;
    let mut handler_name: Option<String> = None;
    let mut params: HashMap<String, String> = HashMap::new();
    let mut text_for: Option<String> = None;
    for event in xml::events_trimmed(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let int = |k: &str| xml::attr_i32(&e, k);
                let flag = |k: &str, d: bool| {
                    xml::attr_str(&e, k).map_or(d, |v| v.eq_ignore_ascii_case("true"))
                };
                match e.name().as_ref() {
                    "reward" => {
                        handler_name = None;
                        params.clear();
                        cur = Some(DailyMission {
                            id: int("id").unwrap_or(0),
                            rewards: Vec::new(),
                            class_restriction: Vec::new(),
                            required_completions: int("requiredCompletion").unwrap_or(0),
                            daily_reset: flag("dailyReset", true),
                            is_one_time: flag("isOneTime", true),
                            main_class_only: flag("isMainClassOnly", true),
                            dual_class_only: flag("isDualClassOnly", false),
                            displayed_when_not_available: flag("isDisplayedWhenNotAvailable", true),
                            level_param: -1,
                            handler: None,
                        });
                    }
                    "handler" => handler_name = xml::attr_str(&e, "name"),
                    "param" => text_for = xml::attr_str(&e, "name"),
                    "classId" => text_for = Some("\0classId".into()),
                    "item" => {
                        if let Some(m) = cur.as_mut() {
                            let id = int("id").unwrap_or(0);
                            if id != MISSION_LEVEL_POINTS || mission_season > 0 {
                                m.rewards.push((id, i64::from(int("count").unwrap_or(0))));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                if let (Some(key), Some(m)) = (text_for.take(), cur.as_mut()) {
                    let value = t.into_inner().trim().to_string();
                    if key == "\0classId" {
                        if let Ok(class_id) = value.parse() {
                            m.class_restriction.push(class_id);
                        }
                    } else {
                        params.insert(key, value);
                    }
                }
            }
            Event::End(e) if e.name().as_ref() == "reward" => {
                if let Some(mut m) = cur.take() {
                    m.level_param = param_i32(&params, "level", -1);
                    m.handler = handler_name.take().and_then(|name| {
                        let h = build_handler(&name, &params);
                        if h.is_none() {
                            warn!("DailyMissionData: no handler {name} for mission {}", m.id);
                        }
                        h
                    });
                    out.push(m);
                }
            }
            _ => {}
        }
    }
    out
}

fn param_i32(params: &HashMap<String, String>, key: &str, default: i32) -> i32 {
    params
        .get(key)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn param_bool(params: &HashMap<String, String>, key: &str) -> bool {
    params
        .get(key)
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

fn build_handler(name: &str, params: &HashMap<String, String>) -> Option<MissionHandler> {
    Some(match name {
        "level" => MissionHandler::Level {
            min_level: param_i32(params, "minLevel", 0),
            dual_class: param_bool(params, "dualclass"),
        },
        "loginweekend" => MissionHandler::LoginWeekend,
        "loginmonth" => MissionHandler::LoginMonth,
        "olympiad" => MissionHandler::Olympiad {
            win_only: param_bool(params, "winOnly"),
        },
        "monster" => {
            let mut ids: Vec<i32> = Vec::new();
            for id in params
                .get("ids")
                .map(String::as_str)
                .unwrap_or("")
                .split(',')
                .filter_map(|s| s.trim().parse().ok())
            {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            MissionHandler::Monster {
                min_level: param_i32(params, "minLevel", 0),
                max_level: param_i32(params, "maxLevel", i32::MAX),
                ids,
            }
        }
        "spirit" => MissionHandler::Spirit,
        "joinclan" => MissionHandler::JoinClan,
        "enchanthenna" => MissionHandler::EnchantHenna,
        "boss" => MissionHandler::Boss,
        "fishing" => MissionHandler::Fishing {
            min_level: param_i32(params, "minLevel", 0),
            max_level: param_i32(params, "maxLevel", i32::MAX),
        },
        "purge" => MissionHandler::Purge {
            min_level: param_i32(params, "minLevel", 0),
            max_level: param_i32(params, "maxLevel", i32::MAX),
        },
        "quest" => MissionHandler::Quest,
        "siege" => MissionHandler::Siege {
            min_level: param_i32(params, "minLevel", 0),
            max_level: param_i32(params, "maxLevel", i32::MAX),
        },
        "useitem" => {
            let mut item_ids: Vec<i32> = Vec::new();
            for id in params
                .get("itemIds")
                .map(String::as_str)
                .unwrap_or("")
                .split(',')
                .filter_map(|s| s.trim().parse().ok())
            {
                if !item_ids.contains(&id) {
                    item_ids.push(id);
                }
            }
            MissionHandler::UseItem {
                min_level: param_i32(params, "minLevel", 0),
                max_level: param_i32(params, "maxLevel", i32::MAX),
                item_ids,
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_dist_daily_missions_load() {
        let data = DailyMissionData::load_from(crate::data::DIST_GAME, 202304);
        assert_eq!(data.all().len(), 76);
        assert!(data.all().iter().all(|m| m.handler.is_some()));
        let first = &data.all()[0];
        assert_eq!(first.id, 2005);
        assert_eq!(first.required_completions, 1000);
        assert!(first.daily_reset && !first.is_one_time);
        assert_eq!(
            first.handler,
            Some(MissionHandler::Monster {
                min_level: 20,
                max_level: 75,
                ids: Vec::new()
            })
        );
        assert_eq!(
            first.rewards,
            vec![
                (90907, 35),
                (3031, 150),
                (91912, 35),
                (MISSION_LEVEL_POINTS, 50)
            ]
        );
        let level20 = data.by_id(4001).next().unwrap();
        assert_eq!(
            level20.handler,
            Some(MissionHandler::Level {
                min_level: 20,
                dual_class: false
            })
        );
        assert!(!level20.daily_reset && level20.is_one_time);
        // The rows without `dailyReset` sit inside a comment.
        assert!(data.by_id(1535).next().is_none());
        let with_ids = data.all().iter().find_map(|m| match &m.handler {
            Some(MissionHandler::Monster { ids, .. }) if !ids.is_empty() => Some(ids.len()),
            _ => None,
        });
        assert!(with_ids.is_some());
    }

    #[test]
    fn mission_points_are_dropped_without_a_season() {
        let data = DailyMissionData::load_from(crate::data::DIST_GAME, 0);
        assert!(
            data.all()
                .iter()
                .all(|m| m.rewards.iter().all(|r| r.0 != MISSION_LEVEL_POINTS))
        );
    }
}
