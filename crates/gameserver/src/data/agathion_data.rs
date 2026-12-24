//! Port of `data/xml/AgathionData` — `data/AgathionData.xml`: the skills an
//! agathion charm grants while it is worn, per enchant level.
//!
//! `<agathion id enchant mainSkill subSkill/>` — `mainSkill` and `subSkill` are
//! `id,level;id,level…` lists. The main skills come only from the first
//! agathion slot; the sub skills from any of the five (see
//! [`crate::game_loop::items::agathion`]).

use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::skill_data::SkillData;
use crate::data::xml;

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

    #[test]
    fn the_dist_files_every_charm_and_enchant() {
        let dist = crate::data::DIST_GAME;
        let d = AgathionData::load_from(
            dist,
            crate::data::dist::items(),
            crate::data::dist::skills(),
        );
        assert_eq!(d.skills.len(), 380);
        // Virgo Agathion Charm: the main skill steps every few enchants, the
        // sub skill every enchant.
        let virgo = d.skills(48048).unwrap();
        assert_eq!(virgo.main_skills(0), &[(35057, 1)]);
        assert_eq!(virgo.sub_skills(0), &[(35045, 1)]);
        assert_eq!(virgo.main_skills(10), &[(35057, 4)]);
        assert_eq!(virgo.sub_skills(10), &[(35045, 11)]);
        assert!(virgo.main_skills(11).is_empty());
        assert!(d.skills(57).is_none());
    }
}
