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
    #[must_use]
    pub fn load_from(file_path: &str, skills: &SkillData) -> Self {
        Self::parse_str(
            &xml::read_required("ClanMasteryData", file_path, CLAN_MASTERY_FILE),
            skills,
        )
    }

    fn parse_str(content: &str, skills: &SkillData) -> Self {
        let mut masteries = BTreeMap::new();
        'nodes: for event in xml::events(content) {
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
    #[must_use]
    pub fn get(&self, id: i32) -> Option<&ClanMastery> {
        self.masteries.get(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.masteries.len()
    }

    #[must_use]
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
    use super::*;
    use crate::model::skill::Skill;

    /// One missing skill drops the whole node; skills 2 to 4 are optional, and
    /// the nodes come out by id.
    #[test]
    fn a_node_needs_all_the_skills_it_names() {
        let mut skills = SkillData::empty();
        for id in [10, 20] {
            skills.insert_for_test(Skill {
                id,
                level: 1,
                ..Default::default()
            });
        }
        let d = ClanMasteryData::parse_str(
            r#"<list>
            <clan mastery="3" skill1Id="10" skill1Level="1" skill3Id="20" skill3Level="1"
                clanLevel="5" previousMastery="1" previousMasteryAlt="2" />
            <clan mastery="1" skill1Id="20" skill1Level="1" skill2Id="0" />
            <clan mastery="2" skill1Id="10" skill1Level="1" skill2Id="99" skill2Level="1" />
            <clan mastery="4" clanLevel="5" />
            </list>"#,
            &skills,
        );
        let ids: Vec<i32> = d.masteries().map(|m| m.id).collect();
        assert_eq!(ids, [1, 3], "2 names a missing skill, 4 none at all");
        let node = d.get(3).unwrap();
        assert_eq!(node.skills, [(10, 1), (20, 1)]);
        assert_eq!((node.previous_mastery, node.previous_mastery_alt), (1, 2));
        assert_eq!(d.get(1).unwrap().skills, [(20, 1)]);
    }
}
