//! Port of `data/xml/NewQuestData` — `data/NewQuestData.xml`, the Essence
//! quest window's table. Each `<quest id type name startNpcId endNpcId
//! startItemId>` carries `<param name>` children grouped under `<locations>`,
//! `<conditions>`, `<rewards>` (plus `<items><item id count/>`) and
//! `<goals>`; Java folds every param into one `StatSet` regardless of group.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const NEW_QUEST_DATA_FILE: &str = "data/NewQuestData.xml";

/// Java `NewQuestLocation`: teleport list ids, 0 when absent.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewQuestLocation {
    pub start_location_id: i32,
    pub end_location_id: i32,
    pub quest_location_id: i32,
}

/// Java `NewQuestCondition`.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewQuestCondition {
    /// -1 when absent.
    pub min_level: i32,
    /// `ExperienceData.getMaxLevel()` when absent.
    pub max_level: i32,
    pub previous_quest_ids: Vec<i32>,
    pub allowed_class_ids: Vec<i32>,
    pub one_of_pre_quests: bool,
    pub specific_start: bool,
}

/// Java `NewQuestGoal`: item and count are -1 when absent.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewQuestGoal {
    pub item_id: i32,
    pub count: i32,
    pub message: String,
}

/// Java `NewQuestReward`: exp, sp and level are -1 when absent.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewQuestReward {
    pub exp: i64,
    pub sp: i64,
    pub level: i32,
    pub items: Vec<(i32, i64)>,
}

/// Java `NewQuest`.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewQuest {
    pub id: i32,
    pub quest_type: i32,
    pub name: String,
    pub start_npc_id: i32,
    pub end_npc_id: i32,
    pub start_item_id: i32,
    pub location: NewQuestLocation,
    pub conditions: NewQuestCondition,
    pub goal: NewQuestGoal,
    pub rewards: NewQuestReward,
}

/// Java `NewQuestData`: a `LinkedHashMap`, so [`NewQuestData::quests`] runs in
/// file order — `Player.sendQuestList` offers the first eligible quest.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct NewQuestData {
    quests: Vec<NewQuest>,
    by_id: HashMap<i32, usize>,
}

fn ids(value: &str) -> Vec<i32> {
    if value.is_empty() {
        return Vec::new();
    }
    value
        .split(';')
        .filter_map(|s| s.trim().parse().ok())
        .collect()
}

fn build(
    attrs: &HashMap<String, String>,
    params: &HashMap<String, String>,
    items: Vec<(i32, i64)>,
    default_max_level: i32,
) -> NewQuest {
    let attr_int = |k: &str, d: i32| {
        attrs
            .get(k)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(d)
    };
    let int = |k: &str, d: i32| params.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let long = |k: &str| params.get(k).and_then(|v| v.parse().ok()).unwrap_or(-1);
    let boolean = |k: &str| {
        params
            .get(k)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    };
    let string = |k: &str| params.get(k).cloned().unwrap_or_default();
    NewQuest {
        id: attr_int("id", -1),
        quest_type: attr_int("type", -1),
        name: attrs.get("name").cloned().unwrap_or_default(),
        start_npc_id: attr_int("startNpcId", -1),
        end_npc_id: attr_int("endNpcId", -1),
        start_item_id: attr_int("startItemId", -1),
        location: NewQuestLocation {
            start_location_id: int("startLocationId", 0),
            end_location_id: int("endLocationId", 0),
            quest_location_id: int("questLocationId", 0),
        },
        conditions: NewQuestCondition {
            min_level: int("minLevel", -1),
            max_level: int("maxLevel", default_max_level),
            previous_quest_ids: ids(&string("preQuestId")),
            allowed_class_ids: ids(&string("classIds")),
            one_of_pre_quests: boolean("oneOfPreQuests"),
            specific_start: boolean("specificStart"),
        },
        goal: NewQuestGoal {
            item_id: int("goalItemId", -1),
            count: int("goalCount", -1),
            message: string("goalString"),
        },
        rewards: NewQuestReward {
            exp: long("rewardExp"),
            sp: long("rewardSp"),
            level: int("rewardLevel", -1),
            items,
        },
    }
}

impl NewQuestData {
    /// `NewQuestData.load`. `default_max_level` is
    /// `ExperienceData.getMaxLevel()`, the `maxLevel` fallback.
    pub fn load_from(file_path: &str, default_max_level: i32) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{NEW_QUEST_DATA_FILE}")) {
            let mut attrs: HashMap<String, String> = HashMap::new();
            let mut params: HashMap<String, String> = HashMap::new();
            let mut items: Vec<(i32, i64)> = Vec::new();
            let mut param: Option<String> = None;
            for event in xml::events_trimmed(&content) {
                match event {
                    Event::Start(e) if e.name().as_ref() == "quest" => {
                        attrs = [
                            "id",
                            "type",
                            "name",
                            "startNpcId",
                            "endNpcId",
                            "startItemId",
                        ]
                        .into_iter()
                        .filter_map(|k| Some((k.to_string(), xml::attr_str(&e, k)?)))
                        .collect();
                        params.clear();
                        items.clear();
                    }
                    Event::Start(e) if e.name().as_ref() == "param" => {
                        param = xml::attr_str(&e, "name");
                    }
                    Event::Text(t) => {
                        if let Some(name) = param.take() {
                            params.insert(name, t.into_inner().trim().to_string());
                        }
                    }
                    Event::End(e) if e.name().as_ref() == "param" => param = None,
                    Event::Empty(e) | Event::Start(e) if e.name().as_ref() == "item" => {
                        let id = xml::attr_str(&e, "id").and_then(|v| v.trim().parse().ok());
                        let count = xml::attr_str(&e, "count").and_then(|v| v.trim().parse().ok());
                        if let (Some(id), Some(count)) = (id, count) {
                            items.push((id, count));
                        }
                    }
                    Event::End(e) if e.name().as_ref() == "quest" => {
                        let quest = build(
                            &attrs,
                            &params,
                            std::mem::take(&mut items),
                            default_max_level,
                        );
                        match data.by_id.get(&quest.id) {
                            // `LinkedHashMap.put` on a known key keeps its slot.
                            Some(&i) => data.quests[i] = quest,
                            None => {
                                data.by_id.insert(quest.id, data.quests.len());
                                data.quests.push(quest);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        info!("NewQuestData: Loaded {} new quest data.", data.quests.len());
        data
    }

    /// `getQuestById`.
    pub fn get(&self, id: i32) -> Option<&NewQuest> {
        self.by_id.get(&id).map(|&i| &self.quests[i])
    }

    /// `getQuests`, in file order.
    pub fn quests(&self) -> &[NewQuest] {
        &self.quests
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_table_loads_in_file_order() {
        let data = NewQuestData::load_from(crate::data::DIST_GAME, 100);
        assert_eq!(data.quests().len(), 383);
        assert_eq!(data.quests()[0].id, 10001);

        let q = data.get(10001).unwrap();
        assert_eq!(q.quest_type, 1);
        assert_eq!(q.name, "Sedrick's Best Pupil");
        assert_eq!((q.start_npc_id, q.end_npc_id), (-1, 30008));
        assert_eq!(q.location.end_location_id, 485);
        assert_eq!(q.location.quest_location_id, 485);
        assert_eq!(q.location.start_location_id, 0);
        assert_eq!(
            q.conditions.allowed_class_ids,
            vec![0, 1, 4, 7, 2, 3, 5, 6, 8, 9]
        );
        assert!(q.conditions.previous_quest_ids.is_empty());
        assert_eq!((q.conditions.min_level, q.conditions.max_level), (-1, 100));
        assert_eq!((q.goal.item_id, q.goal.count), (-1, 1));
        assert_eq!(q.goal.message, "Grand Master Roien");
        assert_eq!((q.rewards.exp, q.rewards.sp, q.rewards.level), (-1, -1, -1));

        let q = data.get(10002).unwrap();
        assert_eq!(q.conditions.previous_quest_ids, vec![10001]);
        assert_eq!(q.rewards.items, vec![(91927, 500)]);
    }
}
