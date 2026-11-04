//! Port of `data/xml/LuckyGameData` — `data/LuckyGameData.xml`, the
//! fortune-reading game's reward tables by index (2 the normal game, 102
//! the luxury one).

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const LUCKY_GAME_FILE: &str = "data/LuckyGameData.xml";

/// An `ItemChanceHolder`: item, count, chance in percent.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ChanceReward {
    pub item_id: i32,
    pub count: i64,
    pub chance: f64,
}

/// An `ItemPointHolder`: item, count, and the server-wide game number that
/// wins it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PointReward {
    pub item_id: i32,
    pub count: i64,
    pub points: i32,
}

/// Java `LuckyGameDataHolder`.
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LuckyGame {
    pub index: i32,
    pub turning_point: i32,
    pub common: Vec<ChanceReward>,
    pub unique: Vec<PointReward>,
    pub modify: Vec<ChanceReward>,
    pub min_modify_game: i32,
    pub max_modify_game: i32,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct LuckyGameData {
    games: HashMap<i32, LuckyGame>,
}

impl LuckyGameData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{LUCKY_GAME_FILE}")) {
            data.parse(&content);
        }
        info!(
            "LuckyGameData: Loaded {} lucky game data.",
            data.games.len()
        );
        data
    }

    pub(crate) fn parse(&mut self, content: &str) {
        #[derive(PartialEq)]
        enum Section {
            None,
            Common,
            Unique,
            Modify,
        }
        let mut current: Option<LuckyGame> = None;
        let mut section = Section::None;
        for event in xml::events(content) {
            let is_start = matches!(event, Event::Start(_));
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => match e.name().as_ref() {
                    "luckygame" => {
                        current = Some(LuckyGame {
                            index: xml::attr_i32(e, "index").unwrap_or(0),
                            turning_point: xml::attr_i32(e, "turning_point").unwrap_or(0),
                            ..Default::default()
                        });
                    }
                    "common_reward" if is_start => section = Section::Common,
                    "unique_reward" if is_start => section = Section::Unique,
                    "modify_reward" => {
                        if let Some(g) = current.as_mut() {
                            g.min_modify_game = xml::attr_i32(e, "min_game").unwrap_or(0);
                            g.max_modify_game = xml::attr_i32(e, "max_game").unwrap_or(0);
                        }
                        if is_start {
                            section = Section::Modify;
                        }
                    }
                    "item" => {
                        let Some(g) = current.as_mut() else {
                            continue;
                        };
                        let item_id = xml::attr_i32(e, "id").unwrap_or(0);
                        let count = xml::attr_i64(e, "count").unwrap_or(0);
                        let chance = || xml::attr_f64(e, "chance").unwrap_or(0.0);
                        match section {
                            Section::Common => g.common.push(ChanceReward {
                                item_id,
                                count,
                                chance: chance(),
                            }),
                            Section::Modify => g.modify.push(ChanceReward {
                                item_id,
                                count,
                                chance: chance(),
                            }),
                            Section::Unique => g.unique.push(PointReward {
                                item_id,
                                count,
                                points: xml::attr_i32(e, "points").unwrap_or(0),
                            }),
                            Section::None => {}
                        }
                    }
                    _ => {}
                },
                Event::End(ref e) => match e.name().as_ref() {
                    "common_reward" | "unique_reward" | "modify_reward" => {
                        section = Section::None;
                    }
                    "luckygame" => {
                        if let Some(g) = current.take() {
                            self.games.insert(g.index, g);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// `getLuckyGameDataByIndex`.
    pub fn get(&self, index: i32) -> Option<&LuckyGame> {
        self.games.get(&index)
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }
}
