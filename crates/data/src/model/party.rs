use commons::number::ToNumber;
use rustc_hash::FxHashSet;
use std::collections::BTreeMap;

use enum_ordinalize::Ordinalize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn id, doc = "Java `getId()` — the client id, which is the ordinal."))]
#[ordinalize(from_ordinal(pub const fn from_id, doc = "Inverse of [`LootRule::id`] — `None` for an id no rule has."))]
pub enum LootRule {
    FindersKeepers = 0,
    Random = 1,
    RandomIncludingSpoil = 2,
    ByTurn = 3,
    ByTurnIncludingSpoil = 4,
}

impl LootRule {
    #[must_use]
    pub fn sys_string_id(self) -> i32 {
        match self {
            Self::FindersKeepers => 487,
            Self::Random => 488,
            Self::RandomIncludingSpoil => 798,
            Self::ByTurn => 799,
            Self::ByTurnIncludingSpoil => 800,
        }
    }

    #[must_use]
    pub fn is_random(self) -> bool {
        matches!(self, Self::Random | Self::RandomIncludingSpoil)
    }
    #[must_use]
    pub fn is_by_turn(self) -> bool {
        matches!(self, Self::ByTurn | Self::ByTurnIncludingSpoil)
    }

    #[must_use]
    pub fn includes_spoil(self) -> bool {
        matches!(
            self,
            Self::RandomIncludingSpoil | Self::ByTurnIncludingSpoil
        )
    }
}

/// Every other member must agree to the new loot rule within 15 s.
#[derive(Debug, Clone)]
pub struct LootChangeRequest {
    pub rule: LootRule,
    pub answers: FxHashSet<i32>,
}

/// Members are player object ids, leader first.
#[derive(Debug, Clone)]
pub struct Party {
    pub members: Vec<i32>,
    pub distribution: LootRule,
    pub pending_invitation: bool,
    pub pending_invite_expiry_tick: u64,
    pub item_last_loot: usize,
    pub loot_change: Option<LootChangeRequest>,
    /// A scheduled task with a stale seq does nothing; bumping it on disband
    /// kills every outstanding task.
    pub seq: u64,
    /// Sign id (1..=4) to the creature wearing it; a `BTreeMap` keeps the apply
    /// order reproducible.
    pub tactical_signs: BTreeMap<i32, i32>,
}

impl Party {
    #[must_use]
    pub fn new(leader: i32, distribution: LootRule, seq: u64) -> Self {
        Self {
            members: vec![leader],
            distribution,
            pending_invitation: false,
            pending_invite_expiry_tick: 0,
            item_last_loot: 0,
            loot_change: None,
            seq,
            tactical_signs: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn leader(&self) -> i32 {
        self.members[0]
    }

    #[must_use]
    pub fn is_leader(&self, object_id: i32) -> bool {
        self.leader() == object_id
    }

    #[must_use]
    pub fn contains(&self, object_id: i32) -> bool {
        self.members.contains(&object_id)
    }
}

/// Party-size XP/SP bonus, indexed by member count - 1, capped.
pub const BONUS_EXP_SP: [f64; 9] = [1.0, 1.3, 1.35, 1.4, 1.55, 1.6, 1.7, 1.8, 2.0];

#[must_use]
pub fn base_exp_sp_bonus(members_count: usize) -> f64 {
    if members_count < 2 {
        return 1.0;
    }
    BONUS_EXP_SP[(members_count - 1).min(BONUS_EXP_SP.len() - 1)]
}

#[must_use]
pub fn exp_sp_bonus(members_count: usize, party_rate: f64) -> f64 {
    if members_count < 2 {
        base_exp_sp_bonus(members_count)
    } else {
        base_exp_sp_bonus(members_count) * party_rate
    }
}

/// `gaps` are inclusive `(from, to)` level gaps paired with `percents`; a gap
/// outside every range keeps nothing.
#[must_use]
pub fn highfive_cutoff_percent(
    level_diff: i32,
    gaps: &[(i32, i32)],
    percents: &[i32],
) -> Option<i32> {
    gaps.iter()
        .zip(percents)
        .find(|((from, to), _)| level_diff >= *from && level_diff <= *to)
        .map(|(_, &p)| p)
}

/// Takes `(object_id, level)` pairs and returns the ids that share the split.
#[must_use]
pub fn valid_members(
    members: &[(i32, i32)],
    top_level: i32,
    method: &str,
    cutoff_level: i32,
    cutoff_percent: f64,
) -> Vec<i32> {
    match method {
        "level" => members
            .iter()
            .filter(|(_, lvl)| top_level - lvl <= cutoff_level)
            .map(|&(id, _)| id)
            .collect(),
        "percentage" => {
            let sq_sum: i64 = members
                .iter()
                .map(|&(_, l)| i64::from(l) * i64::from(l))
                .sum();
            members
                .iter()
                .filter(|&&(_, l)| {
                    i64::from(l) * i64::from(l) * 100 >= sq_sum * cutoff_percent.to_i64()
                })
                .map(|&(id, _)| id)
                .collect()
        }
        "auto" => {
            let n = members.len().to_i64();
            if n < 2 {
                return members.iter().map(|&(id, _)| id).collect();
            }
            let sq_sum: i64 = members
                .iter()
                .map(|&(_, l)| i64::from(l) * i64::from(l))
                .sum();
            members
                .iter()
                .filter(|&&(_, l)| i64::from(l) * i64::from(l) >= sq_sum / (n * n))
                .map(|&(id, _)| id)
                .collect()
        }
        _ => members.iter().map(|&(id, _)| id).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonus_ladder_matches_java() {
        assert_eq!(base_exp_sp_bonus(1), 1.0);
        assert_eq!(base_exp_sp_bonus(2), 1.3);
        assert_eq!(base_exp_sp_bonus(9), 2.0);
        assert_eq!(base_exp_sp_bonus(20), 2.0, "capped at the table end");
        assert_eq!(exp_sp_bonus(1, 70.0), 1.0, "solo never gets the party rate");
        assert_eq!(exp_sp_bonus(2, 70.0), 1.3 * 70.0);
    }

    #[test]
    fn highfive_gaps_match_dist_config() {
        let gaps = [(0, 9), (10, 14), (15, 99)];
        let pct = [100, 30, 0];
        assert_eq!(highfive_cutoff_percent(0, &gaps, &pct), Some(100));
        assert_eq!(highfive_cutoff_percent(9, &gaps, &pct), Some(100));
        assert_eq!(highfive_cutoff_percent(10, &gaps, &pct), Some(30));
        assert_eq!(highfive_cutoff_percent(14, &gaps, &pct), Some(30));
        assert_eq!(highfive_cutoff_percent(15, &gaps, &pct), Some(0));
        assert_eq!(
            highfive_cutoff_percent(-1, &gaps, &pct),
            None,
            "below every range"
        );
    }

    #[test]
    fn valid_members_level_method() {
        let members = [(1, 20), (2, 10), (3, 4)];
        assert_eq!(valid_members(&members, 20, "level", 15, 3.0), vec![1, 2]);
        assert_eq!(
            valid_members(&members, 20, "highfive", 15, 3.0),
            vec![1, 2, 3]
        );
        assert_eq!(valid_members(&members, 20, "none", 15, 3.0), vec![1, 2, 3]);
    }
}
