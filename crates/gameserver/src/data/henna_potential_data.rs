//! Port of `data/xml/HennaPatternPotentialData`
//! (`data/stats/hennaPatternPotential.xml`): the fee of each daily enchant
//! step and the exp it may grant, the items that reset the daily count, the
//! exp each potential level needs, and the sixteen potentials, four to a
//! slot, each a skill whose level is the slot's active step.

use std::collections::{BTreeMap, HashMap};

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::xml;

pub const HENNA_POTENTIAL_FILE: &str = "data/stats/hennaPatternPotential.xml";

/// `DyePotentialFee`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DyePotentialFee {
    /// `<requiredItem id count>`: any one of them pays the step.
    pub items: Vec<(i32, i64)>,
    /// The last `<requiredItem>`'s `adenaFee`.
    pub adena_fee: i64,
    pub daily_count: i32,
    /// `<enchantExp count chance>`: exp gained → percent. Java's
    /// `HashMap<Integer, Double>` walks its small keys in order.
    pub enchant_exp: BTreeMap<i32, f64>,
}

/// `DyePotential`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DyePotential {
    pub id: i32,
    pub slot_id: i32,
    pub skill_id: i32,
    pub max_skill_level: i32,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HennaPotentialData {
    fees: HashMap<i32, DyePotentialFee>,
    /// `<resetCount>`: the items that refill the daily count, file order.
    pub enchant_reset: Vec<(i32, i64)>,
    exp_table: HashMap<i32, i32>,
    /// `MAX_POTEN_LEVEL` / `MAX_POTEN_EXP`: the highest level and exp listed.
    pub max_poten_level: i32,
    pub max_poten_exp: i32,
    potentials: HashMap<i32, DyePotential>,
}

impl HennaPotentialData {
    /// Reset items missing from `item_data` are skipped, as Java logs and
    /// skips them.
    pub fn load_from(file_path: &str, item_data: &ItemData) -> Self {
        let mut data = Self::default();
        let Ok(content) = std::fs::read_to_string(format!("{file_path}{HENNA_POTENTIAL_FILE}"))
        else {
            return data;
        };
        let mut fee: Option<(i32, DyePotentialFee)> = None;
        let mut in_daily_count = false;
        for event in xml::events(&content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "fee" => {
                    fee = Some((xml::attr_i32(&e, "step").unwrap_or(0), Default::default()));
                }
                Event::End(e) if e.name().as_ref() == "fee" => {
                    if let Some((step, f)) = fee.take() {
                        data.fees.insert(step, f);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "requiredItem" => {
                    if let (Some((_, f)), Some(id)) = (fee.as_mut(), xml::attr_i32(&e, "id")) {
                        let count = xml::attr_str(&e, "count")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(1);
                        f.adena_fee = xml::attr_str(&e, "adenaFee")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0);
                        f.items.push((id, count));
                    }
                }
                Event::Start(e) if e.name().as_ref() == "dailyCount" => in_daily_count = true,
                Event::Text(t) if in_daily_count => {
                    in_daily_count = false;
                    if let Some((_, f)) = fee.as_mut() {
                        f.daily_count = t.into_inner().trim().parse().unwrap_or(0);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "enchantExp" => {
                    if let (Some((_, f)), Some(count), Some(chance)) = (
                        fee.as_mut(),
                        xml::attr_i32(&e, "count"),
                        xml::attr_str(&e, "chance").and_then(|s| s.parse().ok()),
                    ) {
                        f.enchant_exp.insert(count, chance);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "reset" => {
                    if let (Some(id), Some(count)) =
                        (xml::attr_i32(&e, "itemid"), xml::attr_i32(&e, "count"))
                        && item_data.get(id).is_some()
                    {
                        data.enchant_reset.push((id, count as i64));
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "hiddenPower" => {
                    if let (Some(level), Some(exp)) =
                        (xml::attr_i32(&e, "level"), xml::attr_i32(&e, "exp"))
                    {
                        data.exp_table.insert(level, exp);
                        data.max_poten_level = data.max_poten_level.max(level);
                        data.max_poten_exp = data.max_poten_exp.max(exp);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "poten" => {
                    if let (Some(id), Some(slot_id), Some(max_skill_level), Some(skill_id)) = (
                        xml::attr_i32(&e, "id"),
                        xml::attr_i32(&e, "slotId"),
                        xml::attr_i32(&e, "maxSkillLevel"),
                        xml::attr_i32(&e, "skillId"),
                    ) {
                        data.potentials.insert(
                            id,
                            DyePotential {
                                id,
                                slot_id,
                                skill_id,
                                max_skill_level,
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        info!(
            "HennaPatternPotentialData: Loaded {} dye potentials.",
            data.potentials.len()
        );
        data
    }

    /// `getFee`.
    pub fn fee(&self, step: i32) -> Option<&DyePotentialFee> {
        self.fees.get(&step)
    }

    /// `getMaxPotenEnchantStep`: the number of fee steps.
    pub fn max_poten_enchant_step(&self) -> i32 {
        self.fees.len() as i32
    }

    /// `getExpForLevel`. Java unboxes a missing level and throws; 0 here.
    pub fn exp_for_level(&self, level: i32) -> i32 {
        self.exp_table.get(&level).copied().unwrap_or(0)
    }

    /// `getPotential`.
    pub fn potential(&self, poten_id: i32) -> Option<&DyePotential> {
        self.potentials.get(&poten_id)
    }

    /// `getPotentialSkill`: the potential's skill id at `level` when it
    /// belongs to `slot_id`. Whether that level exists is the skill data's.
    pub fn potential_skill(&self, poten_id: i32, slot_id: i32, level: i32) -> Option<(i32, i32)> {
        let p = self.potentials.get(&poten_id)?;
        (p.slot_id == slot_id && (1..=p.max_skill_level).contains(&level))
            .then_some((p.skill_id, level))
    }

    /// `getSkillIdsBySlotId`.
    pub fn skill_ids_by_slot(&self, slot_id: i32) -> impl Iterator<Item = i32> + '_ {
        self.potentials
            .values()
            .filter(move |p| p.slot_id == slot_id)
            .map(|p| p.skill_id)
    }

    /// `applyDyePotenSkills`' grants: each slot's chosen potential at its
    /// active step, when the skill data has that level.
    pub fn granted_skills(
        &self,
        skills: &crate::data::SkillData,
        potentials: &crate::model::components::skills::HennaPotentials,
    ) -> Vec<(i32, i32)> {
        potentials
            .0
            .iter()
            .zip(1..)
            .filter_map(|(p, slot)| {
                let step = p.active_step(self.max_poten_exp);
                if p.poten_id <= 0 || step <= 0 {
                    return None;
                }
                let (id, level) = self.potential_skill(p.poten_id, slot, step)?;
                skills.get(id, level).map(|_| (id, level))
            })
            .collect()
    }

    /// Whether a potential grants skill `id` — such a skill is session-only
    /// (`applyDyePotenSkills` adds it with `addSkill(skill, false)`).
    pub fn is_potential_skill(&self, id: i32) -> bool {
        self.potentials.values().any(|p| p.skill_id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let items = crate::data::item_data::ItemData::load_from(crate::data::DIST_GAME);
        let d = HennaPotentialData::load_from(crate::data::DIST_GAME, &items);
        let fee = d.fee(1).expect("step 1");
        assert_eq!(fee.items, vec![(97147, 1)]);
        assert_eq!((fee.adena_fee, fee.daily_count), (10000, 20));
        assert_eq!(
            fee.enchant_exp
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect::<Vec<_>>(),
            vec![(1, 60.0), (2, 23.0), (3, 11.0), (4, 4.0), (5, 2.0)]
        );
        assert_eq!(d.max_poten_enchant_step(), 1);
        assert_eq!(
            d.enchant_reset,
            vec![(91663, 1000), (101504, 1), (100971, 1)]
        );
        assert_eq!((d.max_poten_level, d.max_poten_exp), (30, 2500));
        assert_eq!((d.exp_for_level(1), d.exp_for_level(29)), (20, 2300));
        assert_eq!(d.potential_skill(1, 1, 3), Some((83001, 3)));
        assert_eq!(d.potential_skill(1, 2, 3), None, "potential 1 is slot 1's");
        let mut slot4: Vec<i32> = d.skill_ids_by_slot(4).collect();
        slot4.sort_unstable();
        assert_eq!(slot4, vec![83012, 83013, 83014, 83015, 83016]);
    }
}
