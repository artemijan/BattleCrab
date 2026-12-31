//! The main skills come only from the first agathion slot, the sub skills from
//! any of the five.

use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::item_data::ItemData;
use crate::skill_data::SkillData;
use crate::xml;

const FILE: &str = "data/AgathionData.xml";

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AgathionSkills {
    main: FxHashMap<i32, Vec<(i32, i32)>>,
    sub: FxHashMap<i32, Vec<(i32, i32)>>,
}

impl AgathionSkills {
    /// Empty for an enchant with no line.
    pub fn main_skills(&self, enchant: i32) -> &[(i32, i32)] {
        self.main.get(&enchant).map_or(&[], Vec::as_slice)
    }

    pub fn sub_skills(&self, enchant: i32) -> &[(i32, i32)] {
        self.sub.get(&enchant).map_or(&[], Vec::as_slice)
    }
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AgathionData {
    skills: FxHashMap<i32, AgathionSkills>,
}

impl AgathionData {
    pub fn load_from(file_path: &str, items: &ItemData, skills: &SkillData) -> Self {
        let mut data = Self::default();
        data.parse(
            &xml::read_or_warn("AgathionData", file_path, FILE),
            items,
            skills,
        );
        info!("AgathionData: Loaded {} agathion data.", data.skills.len());
        data
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn skills(&self, item_id: i32) -> Option<&AgathionSkills> {
        self.skills.get(&item_id)
    }

    /// An unknown item drops the line. An unknown main skill files nothing; an
    /// unknown sub skill keeps the main skills only if the id had an earlier
    /// line.
    fn parse(&mut self, content: &str, items: &ItemData, skills: &SkillData) {
        for event in xml::events(content) {
            let (Event::Start(ref e) | Event::Empty(ref e)) = event else {
                continue;
            };
            if e.name().as_ref() != "agathion" {
                continue;
            }
            let id = xml::attr_i32(e, "id").unwrap_or(0);
            if items.get(id).is_none() {
                info!("AgathionData: Could not find agathion with id {id}.");
                continue;
            }
            let enchant = xml::attr_i32(e, "enchant").unwrap_or(0);
            let list = |key: &str| -> Option<Vec<(i32, i32)>> {
                let mut out = Vec::new();
                for pair in xml::attr_str(e, key).unwrap_or_default().split(';') {
                    if pair.is_empty() {
                        continue;
                    }
                    let mut split = pair.split(',');
                    let skill_id: i32 = split.next()?.trim().parse().ok()?;
                    let level: i32 = split.next()?.trim().parse().ok()?;
                    if skills.get(skill_id, level).is_none() {
                        info!("AgathionData: Could not find agathion skill id {skill_id}.");
                        return None;
                    }
                    out.push((skill_id, level));
                }
                Some(out)
            };
            let Some(main) = list("mainSkill") else {
                continue;
            };
            let existing = self.skills.contains_key(&id);
            let mut holder = self.skills.remove(&id).unwrap_or_default();
            holder.main.insert(enchant, main);
            let Some(sub) = list("subSkill") else {
                if existing {
                    self.skills.insert(id, holder);
                }
                continue;
            };
            holder.sub.insert(enchant, sub);
            self.skills.insert(id, holder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::template::ItemTemplate;
    use crate::model::skill::Skill;

    fn parse(content: &str) -> AgathionData {
        let item = |item_id| ItemTemplate {
            item_id,
            ..ItemTemplate::for_test()
        };
        let items = ItemData::from_templates(vec![item(1), item(2)]);
        let mut skills = SkillData::empty();
        for (id, level) in [(10, 1), (10, 2), (20, 1)] {
            skills.insert_for_test(Skill {
                id,
                level,
                ..Default::default()
            });
        }
        let mut data = AgathionData::default();
        data.parse(content, &items, &skills);
        data
    }

    #[test]
    fn each_enchant_has_its_own_skills() {
        let data = parse(
            r#"<list>
            <agathion id="1" enchant="0" mainSkill="10,1;20,1" subSkill="20,1" />
            <agathion id="1" enchant="5" mainSkill="10,2" />
            <agathion id="9" enchant="0" mainSkill="10,1" />
            </list>"#,
        );
        let charm = data.skills(1).unwrap();
        assert_eq!(charm.main_skills(0), [(10, 1), (20, 1)]);
        assert_eq!(charm.sub_skills(0), [(20, 1)]);
        assert_eq!(charm.main_skills(5), [(10, 2)]);
        commons::assert_empty!(charm.sub_skills(5));
        commons::assert_empty!(charm.main_skills(4));
        assert!(data.skills(9).is_none(), "no such item");
    }

    #[test]
    fn an_unknown_skill_abandons_the_line_where_it_stands() {
        let data = parse(
            r#"<list>
            <agathion id="1" enchant="0" mainSkill="10,1" subSkill="20,1" />
            <agathion id="1" enchant="1" mainSkill="99,1" subSkill="20,1" />
            <agathion id="1" enchant="2" mainSkill="10,2" subSkill="99,1" />
            <agathion id="2" enchant="0" mainSkill="10,1" subSkill="99,1" />
            </list>"#,
        );
        let charm = data.skills(1).unwrap();
        commons::assert_empty!(charm.main_skills(1));
        commons::assert_empty!(charm.sub_skills(1));
        assert_eq!(charm.main_skills(2), [(10, 2)]);
        commons::assert_empty!(charm.sub_skills(2));
        assert!(data.skills(2).is_none(), "its first line was the bad one");
    }
}
