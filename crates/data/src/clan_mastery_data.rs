//! Port of `data/xml/ClanMasteryData` — `data/ClanMasteryData.xml`, the
//! 16-node clan mastery tree (`<clan mastery skill1Id skill1Level …
//! clanLevel clanReputation previousMastery previousMasteryAlt>`).
//!
//! A node grants up to four clan skills. Java resolves each one through
//! `SkillData` and drops the whole node when a skill is missing; the same
//! check runs here.

use crate::SkillData;
use crate::xml;
use quick_xml::events::Event;
use std::collections::BTreeMap;
use tracing::info;

pub const CLAN_MASTERY_FILE: &str = "data/ClanMasteryData.xml";

/// Java `ClanMasteryHolder`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ClanMastery {
    pub id: i32,
    /// `(skill id, level)`, skill1 through skill4 in that order.
    pub skills: Vec<(i32, i32)>,
    pub clan_level: i32,
    pub clan_reputation: i32,
    pub previous_mastery: i32,
    pub previous_mastery_alt: i32,
}

/// Java keeps the nodes in a `FxHashMap<Integer, …>`. For ids 1–16 that
/// iterates in ascending order, which `ExPledgeMasteryInfo` writes, so a
/// `BTreeMap` keeps that order.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ClanMasteryData {
    masteries: BTreeMap<i32, ClanMastery>,
}

impl ClanMasteryData {
    pub fn load_from(file_path: &str, skills: &SkillData) -> Self {
        let full_path = format!("{file_path}{CLAN_MASTERY_FILE}");
        let content = std::fs::read_to_string(&full_path).unwrap_or_else(|e| {
            let cwd = std::env::current_dir().unwrap();
            panic!("ClanMasteryData: cannot read {full_path}: {e}, CWD: {cwd:?}")
        });
        let mut masteries = BTreeMap::new();
        'nodes: for event in xml::events(&content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "clan" {
                continue;
            }
            let Some(id) = xml::attr_i32(&e, "mastery") else {
                continue;
            };
            let mut list = Vec::new();
            for n in 1..=4 {
                let skill_id = xml::attr_i32(&e, &format!("skill{n}Id")).unwrap_or(0);
                // skill1 is mandatory; 2–4 only when their id is set.
                if n > 1 && skill_id <= 0 {
                    continue;
                }
                let level = xml::attr_i32(&e, &format!("skill{n}Level")).unwrap_or(0);
                if skills.get(skill_id, level).is_none() {
                    info!(
                        "ClanMasteryData: Could not create clan mastery, skill id {skill_id} with level {level} does not exist."
                    );
                    continue 'nodes;
                }
                list.push((skill_id, level));
            }
            masteries.insert(
                id,
                ClanMastery {
                    id,
                    skills: list,
                    clan_level: xml::attr_i32(&e, "clanLevel").unwrap_or(0),
                    clan_reputation: xml::attr_i32(&e, "clanReputation").unwrap_or(0),
                    previous_mastery: xml::attr_i32(&e, "previousMastery").unwrap_or(0),
                    previous_mastery_alt: xml::attr_i32(&e, "previousMasteryAlt").unwrap_or(0),
                },
            );
        }
        info!(
            "ClanMasteryData: Loaded {} clan masteries.",
            masteries.len()
        );
        Self { masteries }
    }

    /// Java `getMasteries()`.
    pub fn masteries(&self) -> impl Iterator<Item = &ClanMastery> {
        self.masteries.values()
    }

    /// Java `getClanMastery(id)`.
    pub fn get(&self, id: i32) -> Option<&ClanMastery> {
        self.masteries.get(&id)
    }

    pub fn len(&self) -> usize {
        self.masteries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.masteries.is_empty()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, m: ClanMastery) {
        self.masteries.insert(m.id, m);
    }
}

#[cfg(test)]
mod tests {
    use crate::dist;

    /// All 16 nodes resolve against the dist skills; node 4 has both
    /// prerequisites and four skills, node 11 a single skill.
    #[test]
    fn loads_the_dist_tree() {
        let d = &dist::game_data().clan_masteries;
        assert_eq!(d.len(), 16);
        let m4 = d.get(4).unwrap();
        assert_eq!(
            m4.skills,
            vec![(19543, 4), (19544, 4), (19545, 4), (19008, 1)]
        );
        assert_eq!((m4.clan_level, m4.clan_reputation), (11, 50_000));
        assert_eq!((m4.previous_mastery, m4.previous_mastery_alt), (9, 14));
        assert_eq!(d.get(11).unwrap().skills, vec![(19534, 2)]);
        let ids: Vec<i32> = d.masteries().map(|m| m.id).collect();
        assert_eq!(ids, (1..=16).collect::<Vec<_>>());
    }
}
