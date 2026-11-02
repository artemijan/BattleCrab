//! Port of `data/xml/ClanRewardData` — `config/ClanReward.xml`: the clan
//! bonus levels, each a threshold and the skill it grants, for members online
//! (`<membersOnline><players size level>`) and for hunting
//! (`<huntingBonus><hunting points level>`).

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const CLAN_REWARD_FILE: &str = "config/ClanReward.xml";

/// Java `ClanRewardType`: the client id is the ordinal, and the claimed-reward
/// mask bit is `1 << clientId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanRewardType {
    MembersOnline,
    HuntingMonsters,
}

impl ClanRewardType {
    pub const ALL: [ClanRewardType; 2] = [Self::MembersOnline, Self::HuntingMonsters];

    pub fn client_id(self) -> usize {
        self as usize
    }

    pub fn mask(self) -> i32 {
        1 << self.client_id()
    }

    /// `getDefaultMask` — every type claimed.
    pub fn default_mask() -> i32 {
        Self::ALL.iter().fold(0, |m, t| m | t.mask())
    }

    /// The clan variable `getAvailableBonus` reads: yesterday's total.
    pub fn previous_points_var(self) -> &'static str {
        match self {
            Self::MembersOnline => "PREVIOUS_MAX_ONLINE_PLAYERS",
            Self::HuntingMonsters => "PREVIOUS_HUNTING_POINTS",
        }
    }
}

/// Java `ClanRewardBonus`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClanRewardBonus {
    pub level: i32,
    pub required_amount: i32,
    /// `(skill id, level)`; the last `<skill>` child wins.
    pub skill: Option<(i32, i32)>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClanRewardData {
    members_online: Vec<ClanRewardBonus>,
    hunting: Vec<ClanRewardBonus>,
}

impl ClanRewardData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{CLAN_REWARD_FILE}")) {
            let mut section = "";
            let mut current: Option<ClanRewardBonus> = None;
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) => match e.name().as_ref() {
                        "membersOnline" => section = "membersOnline",
                        "huntingBonus" => section = "huntingBonus",
                        tag @ ("players" | "hunting") => {
                            let amount = if tag == "players" { "size" } else { "points" };
                            let int = |key: &str| {
                                xml::attr_str(&e, key).and_then(|v| v.trim().parse().ok())
                            };
                            if let (Some(required_amount), Some(level)) =
                                (int(amount), int("level"))
                            {
                                current = Some(ClanRewardBonus {
                                    level,
                                    required_amount,
                                    skill: None,
                                });
                            }
                        }
                        _ => {}
                    },
                    Event::Empty(e) if e.name().as_ref() == "skill" => {
                        let int =
                            |key: &str| xml::attr_str(&e, key).and_then(|v| v.trim().parse().ok());
                        if let (Some(bonus), Some(id), Some(level)) =
                            (current.as_mut(), int("id"), int("level"))
                        {
                            bonus.skill = Some((id, level));
                        }
                    }
                    Event::End(e) => match e.name().as_ref() {
                        "players" if section == "membersOnline" => {
                            data.members_online.extend(current.take());
                        }
                        "hunting" if section == "huntingBonus" => {
                            data.hunting.extend(current.take());
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        info!(
            "ClanRewardData: Loaded {} rewards for members online.",
            data.members_online.len()
        );
        info!(
            "ClanRewardData: Loaded {} rewards for hunting monsters.",
            data.hunting.len()
        );
        data
    }

    /// `getClanRewardBonuses(type)`, in file order.
    pub fn bonuses(&self, kind: ClanRewardType) -> &[ClanRewardBonus] {
        match kind {
            ClanRewardType::MembersOnline => &self.members_online,
            ClanRewardType::HuntingMonsters => &self.hunting,
        }
    }

    /// `getHighestReward(type)` — the highest level; the first of equals.
    pub fn highest(&self, kind: ClanRewardType) -> Option<&ClanRewardBonus> {
        let mut best: Option<&ClanRewardBonus> = None;
        for b in self.bonuses(kind) {
            if best.is_none_or(|s| s.level < b.level) {
                best = Some(b);
            }
        }
        best
    }

    /// `ClanRewardType.getAvailableBonus` for a clan holding `points`: the
    /// highest level whose threshold it meets.
    pub fn available(&self, kind: ClanRewardType, points: i32) -> Option<&ClanRewardBonus> {
        let mut best: Option<&ClanRewardBonus> = None;
        for b in self.bonuses(kind) {
            if b.required_amount <= points && best.is_none_or(|s| s.level < b.level) {
                best = Some(b);
            }
        }
        best
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, kind: ClanRewardType, bonus: ClanRewardBonus) {
        match kind {
            ClanRewardType::MembersOnline => self.members_online.push(bonus),
            ClanRewardType::HuntingMonsters => self.hunting.push(bonus),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_clan_rewards() {
        let data = ClanRewardData::load_from(crate::data::DIST_GAME);
        let online = data.bonuses(ClanRewardType::MembersOnline);
        assert_eq!(online.len(), 4);
        assert_eq!(
            online[0],
            ClanRewardBonus {
                level: 1,
                required_amount: 7,
                skill: Some((51016, 1)),
            }
        );
        let top = data.highest(ClanRewardType::HuntingMonsters).unwrap();
        assert_eq!(
            (top.level, top.required_amount, top.skill),
            (4, 13_068_000, Some((51023, 1)))
        );
        assert_eq!(
            data.available(ClanRewardType::HuntingMonsters, 6_534_000)
                .map(|b| b.level),
            Some(2)
        );
        assert!(data.available(ClanRewardType::MembersOnline, 6).is_none());
    }
}
