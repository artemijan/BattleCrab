use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::skill::traits::TraitType;

pub const OPTIONS_DIR: &str = "data/stats/augmentation/options";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OptionSkillType {
    Attack,
    Magic,
    Critical,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct OptionTrigger {
    pub skill_id: i32,
    pub skill_level: i32,
    pub chance: f64,
    pub kind: OptionSkillType,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct OptionEntry {
    pub id: i32,
    pub effects: Vec<StatModifierEffect>,
    /// `(trait, value / 100)`.
    pub attack_traits: Vec<(TraitType, f64)>,
    /// `(trait, value / 100)`; 1 or more is an invulnerability.
    pub defence_traits: Vec<(TraitType, f64)>,
    pub passive_skills: Vec<(i32, i32)>,
    pub active_skills: Vec<(i32, i32)>,
    pub triggers: Vec<OptionTrigger>,
}

impl OptionEntry {
    #[must_use]
    pub fn has_effects(&self) -> bool {
        !self.effects.is_empty()
            || !self.attack_traits.is_empty()
            || !self.defence_traits.is_empty()
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct OptionData {
    by_id: FxHashMap<i32, OptionEntry>,
}

impl OptionData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_id = FxHashMap::default();
        let dir = format!("{file_path}{OPTIONS_DIR}");
        for file in &super::xml::xml_files_in(&dir) {
            if let Ok(text) = std::fs::read_to_string(file) {
                parse_str(&text, &mut by_id);
            }
        }
        let with_skills = by_id
            .values()
            .filter(|o| {
                !o.passive_skills.is_empty()
                    || !o.active_skills.is_empty()
                    || !o.triggers.is_empty()
            })
            .count();
        info!(
            "OptionData: Loaded {} options ({with_skills} carrying skills).",
            by_id.len()
        );
        Self { by_id }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, entry: OptionEntry) {
        self.by_id.insert(entry.id, entry);
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&OptionEntry> {
        self.by_id.get(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

fn parse_str(text: &str, out: &mut FxHashMap<i32, OptionEntry>) {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    let mut current: Option<OptionEntry> = None;
    let mut effect_name: Option<String> = None;
    let mut effect_params: FxHashMap<String, String> = FxHashMap::default();
    let mut text_target: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                let attr = |key: &str| super::xml::attr_str(&e, key);
                let num = |key: &str| attr(key).and_then(|v| v.parse::<f64>().ok());
                match e.name().as_ref() {
                    "option" => {
                        current =
                            attr("id")
                                .and_then(|v| v.parse::<i32>().ok())
                                .map(|id| OptionEntry {
                                    id,
                                    ..Default::default()
                                });
                    }
                    "effect" => {
                        effect_name = attr("name");
                        effect_params.clear();
                    }
                    tag @ ("passive_skill" | "active_skill" | "attack_skill" | "magic_skill"
                    | "critical_skill") => {
                        if let (Some(o), Some(id), Some(level)) = (
                            current.as_mut(),
                            num("id").map(commons::number::ToNumber::to_i32),
                            num("level").map(commons::number::ToNumber::to_i32),
                        ) {
                            match tag {
                                "passive_skill" => o.passive_skills.push((id, level)),
                                "active_skill" => o.active_skills.push((id, level)),
                                _ => o.triggers.push(OptionTrigger {
                                    skill_id: id,
                                    skill_level: level,
                                    chance: num("chance").unwrap_or(0.0),
                                    kind: match tag {
                                        "attack_skill" => OptionSkillType::Attack,
                                        "magic_skill" => OptionSkillType::Magic,
                                        _ => OptionSkillType::Critical,
                                    },
                                }),
                            }
                        }
                    }
                    tag if effect_name.is_some() => text_target = Some(tag.to_string()),
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                let value = t.into_inner().trim().to_string();
                if let Some(key) = text_target.take() {
                    effect_params.insert(key, value);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                "effect" => {
                    if let (Some(o), Some(name)) = (current.as_mut(), effect_name.take()) {
                        for effect in crate::skill_data::option_effects(&name, &effect_params) {
                            match effect {
                                SkillEffect::StatModifier(m) => o.effects.push(m),
                                SkillEffect::AttackTrait { traits } => {
                                    o.attack_traits.extend(traits);
                                }
                                SkillEffect::DefenceTrait { traits } => {
                                    o.defence_traits.extend(traits);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                "option" => {
                    if let Some(o) = current.take() {
                        out.insert(o.id, o);
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::stats::{Stat, StatModifierType};
    use StatModifierType::{Diff, Per};

    fn options(xml: &str) -> OptionData {
        let mut by_id = FxHashMap::default();
        parse_str(xml, &mut by_id);
        OptionData { by_id }
    }

    fn with_effect(name: &str, params: &str) -> OptionEntry {
        let effect = format!(r#"<effect name="{name}">{params}</effect>"#);
        let data = options(&format!(
            r#"<option id="1"><effects>{effect}</effects></option>"#
        ));
        data.by_id[&1].clone()
    }

    fn stats(o: &OptionEntry) -> Vec<(Stat, StatModifierType, f64)> {
        o.effects
            .iter()
            .map(|e| (e.stat, e.mode, e.amount))
            .collect()
    }

    #[test]
    fn an_option_sorts_its_skills_by_tag() {
        let data = options(
            r#"<list>
                <option id="1">
                    <passive_skill id="10" level="1" />
                    <active_skill id="11" level="2" />
                    <active_skill id="12" />
                    <attack_skill id="13" level="3" chance="2.5" />
                    <magic_skill id="14" level="4" />
                    <critical_skill id="15" level="5" chance="7" />
                </option>
                <option id="2"></option>
            </list>"#,
        );
        assert_eq!(data.len(), 2);
        let o = data.get(1).expect("option 1");
        assert_eq!(o.passive_skills, [(10, 1)]);
        assert_eq!(o.active_skills, [(11, 2)]);
        let triggers: Vec<_> = o
            .triggers
            .iter()
            .map(|t| (t.kind, t.skill_id, t.skill_level, t.chance))
            .collect();
        assert_eq!(
            triggers,
            [
                (OptionSkillType::Attack, 13, 3, 2.5),
                (OptionSkillType::Magic, 14, 4, 0.0),
                (OptionSkillType::Critical, 15, 5, 7.0),
            ]
        );
        assert!(!o.has_effects());
        commons::assert_empty!(data.get(2).expect("option 2").active_skills);
    }

    #[test]
    fn stat_up_options_add_to_the_base_stats() {
        let o = with_effect(
            "StatUp",
            "<amount>1.0</amount><mode>DIFF</mode><stat>STR</stat>",
        );
        assert_eq!(stats(&o), [(Stat::StatStr, Diff, 1.0)]);
        assert!(o.has_effects());
    }

    #[test]
    fn option_effects_outside_the_registry_land() {
        let per = "<amount>1.65</amount><mode>PER</mode>";
        assert_eq!(
            stats(&with_effect("CriticalDamage", per)),
            [(Stat::CriticalDamage, Per, 1.65)]
        );
        assert_eq!(
            stats(&with_effect("CriticalDamage", "<amount>5</amount>")),
            [(Stat::CriticalDamageAdd, Diff, 5.0)],
            "no mode is a flat add"
        );
        assert_eq!(
            stats(&with_effect("PhysicalSkillCriticalDamage", per)),
            [(Stat::PhysicalSkillCriticalDamage, Per, 1.65)]
        );
        assert_eq!(
            stats(&with_effect("Speed", "<amount>1</amount><mode>DIFF</mode>")),
            [
                (Stat::RunSpeed, Diff, 1.0),
                (Stat::WalkSpeed, Diff, 1.0),
                (Stat::SwimRunSpeed, Diff, 1.0),
                (Stat::SwimWalkSpeed, Diff, 1.0),
            ]
        );
        assert_eq!(
            stats(&with_effect(
                "DefenceAttribute",
                "<amount>3</amount><attribute>FIRE</attribute>"
            )),
            [(Stat::FireRes, Diff, 3.0)]
        );

        let attack = with_effect("AttackTrait", "<SLEEP>20</SLEEP>");
        assert_eq!(attack.attack_traits, [(TraitType::Sleep, 0.2)]);
        assert!(attack.effects.is_empty() && attack.defence_traits.is_empty());
        assert!(attack.has_effects());
        let defence = with_effect("DefenceTrait", "<HOLD>100</HOLD>");
        assert_eq!(defence.defence_traits, [(TraitType::Hold, 1.0)]);
        commons::assert_empty!(defence.attack_traits);
    }
}
