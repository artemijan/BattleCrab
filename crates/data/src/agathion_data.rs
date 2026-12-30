//! Port of `data/xml/AgathionData` — `data/AgathionData.xml`: the skills an
//! agathion charm grants while it is worn, per enchant level.
//!
//! `<agathion id enchant mainSkill subSkill/>` — `mainSkill` and `subSkill` are
//! `id,level;id,level…` lists. The main skills come only from the first
//! agathion slot; the sub skills from any of the five (see
//! `game_loop::items::agathion`).

use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::item_data::ItemData;
use crate::skill_data::SkillData;
use crate::xml;

const FILE: &str = "data/AgathionData.xml";

/// Java `AgathionSkillHolder` — enchant level → the `(skill_id, level)` list.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AgathionSkills {
    main: FxHashMap<i32, Vec<(i32, i32)>>,
    sub: FxHashMap<i32, Vec<(i32, i32)>>,
}

impl AgathionSkills {
    /// `getMainSkills(enchantLevel)`: empty for an enchant with no line.
    pub fn main_skills(&self, enchant: i32) -> &[(i32, i32)] {
        self.main.get(&enchant).map_or(&[], Vec::as_slice)
    }

    /// `getSubSkills(enchantLevel)`.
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
        match std::fs::read_to_string(format!("{file_path}{FILE}")) {
            Ok(content) => data.parse(&content, items, skills),
            Err(e) => tracing::warn!("AgathionData: cannot read {FILE}: {e}"),
        }
        info!("AgathionData: Loaded {} agathion data.", data.skills.len());
        data
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self::default()
    }

    /// `getSkills(agathionId)`.
    pub fn skills(&self, item_id: i32) -> Option<&AgathionSkills> {
        self.skills.get(&item_id)
    }

    /// One `<agathion>` line at a time, as Java's `parseDocument` does.
    ///
    /// Java's two `return`s are kept as written. An unknown item drops the
    /// line. An unknown skill abandons the line where it stands: a bad main
    /// skill files nothing, but a bad sub skill comes after the main list has
    /// already been `put` into the id's existing map (Java mutates the
    /// holder's map in place), so it keeps that enchant's main skills when the
    /// id had an earlier line and loses them when this was its first. Every
    /// skill on this dist exists, so neither path is taken.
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

    /// Charms 1 and 2 are items; the skills are 10 (levels 1 and 2) and 20.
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
        assert!(charm.sub_skills(5).is_empty());
        // An enchant with no line grants nothing, not the step below.
        assert!(charm.main_skills(4).is_empty());
        assert!(data.skills(9).is_none(), "no such item");
    }

    /// Java's two `return`s: a bad main skill files nothing, a bad sub skill
    /// keeps the main list only for a charm that already had a line.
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
        assert!(charm.main_skills(1).is_empty());
        assert!(charm.sub_skills(1).is_empty());
        assert_eq!(charm.main_skills(2), [(10, 2)]);
        assert!(charm.sub_skills(2).is_empty());
        assert!(data.skills(2).is_none(), "its first line was the bad one");
    }
}
