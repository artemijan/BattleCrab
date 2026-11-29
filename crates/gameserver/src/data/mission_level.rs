//! Port of `data/xml/MissionLevel` — `data/MissionLevel.xml`, the mission
//! level seasons: the exp curve, the per-level rewards and the season in
//! play.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const MISSION_LEVEL_FILE: &str = "data/MissionLevel.xml";

/// Java `MissionLevelHolder`.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MissionLevelSeason {
    pub max_level: i32,
    /// One past the highest `baseReward` level, or `maxLevel` when that is
    /// the highest.
    pub bonus_level: i32,
    pub xp_for_level: HashMap<i32, i32>,
    pub normal_rewards: HashMap<i32, (i32, i64)>,
    pub key_rewards: HashMap<i32, (i32, i64)>,
    pub special_reward: Option<(i32, i64)>,
    pub bonus_reward: Option<(i32, i64)>,
    pub bonus_reward_by_level_up: bool,
    pub bonus_reward_is_available: bool,
}

impl MissionLevelSeason {
    /// `getXPForSpecifiedLevel`: level 0 reads level 1's row. `None` is
    /// Java's unboxing NPE.
    pub fn xp_for(&self, level: i32) -> Option<i32> {
        self.xp_for_level
            .get(&if level == 0 { 1 } else { level })
            .copied()
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MissionLevelData {
    current_season: i32,
    seasons: HashMap<i32, MissionLevelSeason>,
}

impl MissionLevelData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{MISSION_LEVEL_FILE}")) {
            data.parse(&content);
        }
        if data.current_season > 0 {
            info!("MissionLevel: Loaded {} seasons.", data.seasons.len());
        } else {
            data.seasons.clear();
        }
        data
    }

    fn parse(&mut self, content: &str) {
        let mut season: Option<(i32, MissionLevelSeason)> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let int = |k: &str| xml::attr_i32(&e, k).unwrap_or(0);
                    let reward = || (int("itemId"), xml::attr_i64(&e, "itemCount").unwrap_or(0));
                    let flag = |k: &str| {
                        xml::attr_str(&e, k).is_some_and(|v| v.eq_ignore_ascii_case("true"))
                    };
                    match e.name().as_ref() {
                        "current" => self.current_season = int("season"),
                        "missionLevel" => {
                            season = Some((
                                int("season"),
                                MissionLevelSeason {
                                    max_level: int("maxLevel"),
                                    bonus_reward_by_level_up: flag("bonusRewardByLevelUP"),
                                    bonus_reward_is_available: flag("bonusRewardIsAvailable"),
                                    ..Default::default()
                                },
                            ));
                        }
                        name => {
                            let Some((_, s)) = season.as_mut() else {
                                continue;
                            };
                            match name {
                                "exp" => {
                                    s.xp_for_level.insert(int("level"), int("amount"));
                                }
                                "baseReward" => {
                                    s.normal_rewards.insert(int("level"), reward());
                                }
                                "keyReward" => {
                                    s.key_rewards.insert(int("level"), reward());
                                }
                                "specialReward" => s.special_reward = Some(reward()),
                                "bonusReward" => s.bonus_reward = Some(reward()),
                                _ => {}
                            }
                        }
                    }
                }
                Event::End(e) if e.name().as_ref() == "missionLevel" => {
                    if let Some((id, mut s)) = season.take() {
                        let mut bonus_level = s
                            .normal_rewards
                            .keys()
                            .max()
                            .copied()
                            .unwrap_or(s.max_level);
                        if bonus_level == s.max_level {
                            bonus_level -= 1;
                        }
                        s.bonus_level = bonus_level + 1;
                        self.seasons.insert(id, s);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn current_season(&self) -> i32 {
        self.current_season
    }

    /// `getMissionBySeason(getCurrentSeason())`.
    pub fn current(&self) -> Option<&MissionLevelSeason> {
        self.seasons.get(&self.current_season)
    }

    #[cfg(test)]
    pub fn set_for_test(&mut self, current_season: i32, season: MissionLevelSeason) {
        self.current_season = current_season;
        self.seasons.insert(current_season, season);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_dist_mission_level_loads() {
        let data = MissionLevelData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.current_season(), 202304);
        let s = data.current().unwrap();
        assert_eq!(s.max_level, 30);
        assert_eq!(s.bonus_level, 30);
        assert_eq!(
            (s.xp_for(0), s.xp_for(1), s.xp_for(30)),
            (Some(20), Some(20), Some(100))
        );
        assert_eq!(s.xp_for(31), None);
        assert_eq!(s.normal_rewards.get(&1), Some(&(3031, 100)));
        assert_eq!(s.key_rewards.get(&4), Some(&(91712, 20)));
        assert_eq!(s.special_reward, Some((97357, 1)));
        assert_eq!(s.bonus_reward, Some((91641, 20)));
        assert!(s.bonus_reward_by_level_up && s.bonus_reward_is_available);
    }
}
