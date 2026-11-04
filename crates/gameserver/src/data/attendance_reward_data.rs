//! Port of `data/xml/AttendanceRewardData` — `data/AttendanceRewards.xml`,
//! the attendance check's reward per day, in file order. Java loads it only
//! with `EnableAttendanceRewards`, and skips an item it does not know.

use crate::data::item_data::ItemData;
use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const ATTENDANCE_REWARDS_FILE: &str = "data/AttendanceRewards.xml";

/// Java `AttendanceItemHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AttendanceReward {
    pub item_id: i32,
    pub count: i64,
    /// `highlight`, 0 by default; written as a byte.
    pub highlight: i32,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct AttendanceRewardData {
    rewards: Vec<AttendanceReward>,
}

impl AttendanceRewardData {
    pub fn load_from(file_path: &str, enabled: bool, items: &ItemData) -> Self {
        let mut data = Self::default();
        if !enabled {
            info!("AttendanceRewardData: Disabled.");
            return data;
        }
        if let Ok(content) =
            std::fs::read_to_string(format!("{file_path}{ATTENDANCE_REWARDS_FILE}"))
        {
            data.parse(&content, items);
        }
        info!(
            "AttendanceRewardData: Loaded {} rewards.",
            data.rewards.len()
        );
        data
    }

    fn parse(&mut self, content: &str, items: &ItemData) {
        for event in xml::events(content) {
            let e = match &event {
                Event::Start(e) | Event::Empty(e) => e,
                _ => continue,
            };
            if e.name().as_ref() != "item" {
                continue;
            }
            let (Some(item_id), Some(count)) = (xml::attr_i32(e, "id"), xml::attr_i32(e, "count"))
            else {
                continue;
            };
            if items.get(item_id).is_none() {
                info!("AttendanceRewardData: Item with id {item_id} does not exist.");
                continue;
            }
            self.rewards.push(AttendanceReward {
                item_id,
                count: i64::from(count),
                highlight: xml::attr_i32(e, "highlight").unwrap_or(0),
            });
        }
    }

    /// `getRewards()`.
    pub fn rewards(&self) -> &[AttendanceReward] {
        &self.rewards
    }

    /// `getRewardsCount()`.
    pub fn count(&self) -> i32 {
        self.rewards.len() as i32
    }

    #[cfg(test)]
    pub fn set_for_test(&mut self, rewards: Vec<AttendanceReward>) {
        self.rewards = rewards;
    }
}
