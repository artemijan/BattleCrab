//! Port of `data/xml/OptionData` — `data/stats/augmentation/options/*.xml`, the
//! bonuses an augmented weapon's two option ids grant while it is equipped.
//!
//! Each `<option>` is one bonus: a list of `<effects>` (the same
//! `<effect name>` vocabulary skills use, so each one is built by the skill
//! effect builder, [`crate::data::skill_data::option_effects`]), plus
//! optional skills —
//! `passive_skill` (always on), `active_skill` (added to the skill list), and
//! the three activation kinds (`attack_skill` / `magic_skill` /
//! `critical_skill`, which Java feeds to `Player.addTriggerSkill`).
//!
//! Of the ~19 400 option ids this dist's `Variations.xml` can actually roll,
//! about 80 % are stat-only; the rest carry a skill. This loader keeps all of
//! it; what the runtime *applies* is documented in
//! [`crate::game_loop::stats::options`].

use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::skill::traits::TraitType;

pub const OPTIONS_DIR: &str = "data/stats/augmentation/options";

/// Java `OptionSkillType` — when an activation skill fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OptionSkillType {
    Attack,
    Magic,
    Critical,
}

/// Java `OptionSkillHolder` — a skill that fires on a chance when the wearer
/// attacks / casts / crits.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct OptionTrigger {
    pub skill_id: i32,
    pub skill_level: i32,
    pub chance: f64,
    pub kind: OptionSkillType,
}

/// One `<option>` (Java `Options`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct OptionEntry {
    pub id: i32,
    /// Stat contributions, already mapped to the port's stat vocabulary.
    pub effects: Vec<StatModifierEffect>,
    /// `AttackTrait` effects (340 options): `(trait, value / 100)`, merged
    /// onto the wearer's attack-trait table while the option is on.
    pub attack_traits: Vec<(TraitType, f64)>,
    /// `DefenceTrait` effects (672 options): `(trait, value / 100)`, merged
    /// like the `DefenceTrait` buff (a value ≥ 1 is an invulnerability).
    pub defence_traits: Vec<(TraitType, f64)>,
    pub passive_skills: Vec<(i32, i32)>,
    pub active_skills: Vec<(i32, i32)>,
    pub triggers: Vec<OptionTrigger>,
}

impl OptionEntry {
    /// Java `Options.hasEffects` — any `<effect>` that built something.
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
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_id = FxHashMap::default();
        let dir = format!("{file_path}{OPTIONS_DIR}");
        for file in &super::xml::xml_files_in(&dir) {
            parse_file(file, &mut by_id);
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
    pub fn empty() -> Self {
        Self::default()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, entry: OptionEntry) {
        self.by_id.insert(entry.id, entry);
    }

    /// Java `OptionData.getOptions(id)`.
    pub fn get(&self, id: i32) -> Option<&OptionEntry> {
        self.by_id.get(&id)
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

fn parse_file(path: &std::path::Path, out: &mut FxHashMap<i32, OptionEntry>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let mut reader = Reader::from_str(&text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    let mut current: Option<OptionEntry> = None;
    // `<effect name="X"><amount>N</amount><mode>DIFF</mode></effect>` — the
    // parameters are child *nodes*, so they are accumulated as text lands.
    let mut effect_name: Option<String> = None;
    let mut effect_params: FxHashMap<String, String> = FxHashMap::default();
    let mut text_target: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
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
                            num("id").map(|v| v as i32),
                            num("level").map(|v| v as i32),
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
                    // Any other child of an `<effect>` is one of its params.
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
                        for effect in crate::data::skill_data::option_effects(&name, &effect_params)
                        {
                            match effect {
                                SkillEffect::StatModifier(m) => o.effects.push(m),
                                SkillEffect::AttackTrait { traits } => {
                                    o.attack_traits.extend(traits)
                                }
                                SkillEffect::DefenceTrait { traits } => {
                                    o.defence_traits.extend(traits)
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
    use crate::model::stats::StatModifierType;

    const DIST: &str = crate::data::DIST_GAME;

    #[test]
    fn loads_the_dist_option_catalogue() {
        let data = OptionData::load_from(DIST);
        // 342 files; every `<option>` in them lands.
        assert!(data.len() > 30_000, "loaded {}", data.len());

        // Option 1 is the first line of the first file: `P. Def. + 15.45` DIFF.
        let one = data.get(1).expect("option 1");
        assert_eq!(one.effects.len(), 1);
        assert_eq!(
            one.effects[0].stat,
            crate::model::stats::Stat::PhysicalDefence
        );
        assert_eq!(one.effects[0].mode, StatModifierType::Diff);
        assert!((one.effects[0].amount - 15.45).abs() < 1e-9);

        // Skill-carrying options load their skills (14578+ are the active/passive
        // block `Variations.xml` rolls for a Lv. 46 life stone).
        let with_skills = (14578..=14738)
            .filter_map(|id| data.get(id))
            .filter(|o| !o.active_skills.is_empty() || !o.passive_skills.is_empty())
            .count();
        assert!(with_skills > 100, "skill options load: {with_skills}");
    }

    /// `StatUp` options (`o_f_75_1u_92`, STR +1) become a flat `STAT_STR` add.
    #[test]
    fn stat_up_options_add_to_the_base_stats() {
        let data = OptionData::load_from(DIST);
        let o = data.get(16377).expect("option 16377");
        assert_eq!(o.effects.len(), 1);
        assert_eq!(o.effects[0].stat, crate::model::stats::Stat::StatStr);
        assert_eq!(o.effects[0].mode, StatModifierType::Diff);
        assert_eq!(o.effects[0].amount, 1.0);
    }

    /// Round 13: option effects are built by the skill effect builder, so the
    /// names outside the stat registry land too — Java's `OptionData` builds
    /// them through the same `EffectHandler`. Before, these four kinds (about
    /// 750 options) were dropped and the augment did nothing.
    #[test]
    fn option_effects_outside_the_registry_land() {
        use crate::model::stats::Stat;
        let data = OptionData::load_from(DIST);
        let only = |id: i32| {
            let o = data.get(id).unwrap_or_else(|| panic!("option {id}"));
            o.effects
                .iter()
                .map(|e| (e.stat, e.mode, e.amount))
                .collect::<Vec<_>>()
        };
        // `CriticalDamage` PER → the multiplier, not `CRITICAL_DAMAGE_ADD`.
        assert_eq!(
            only(31240),
            vec![(Stat::CriticalDamage, StatModifierType::Per, 1.65)]
        );
        assert_eq!(
            only(31250),
            vec![(
                Stat::PhysicalSkillCriticalDamage,
                StatModifierType::Per,
                1.65
            )]
        );
        // `Speed` pumps the four speeds.
        assert_eq!(only(40143).len(), 4);
        assert!(
            only(40143)
                .iter()
                .all(|&(_, m, a)| m == StatModifierType::Diff && a == 1.0)
        );
        // `DefenceAttribute` FIRE +3.
        assert_eq!(
            only(31942),
            vec![(Stat::FireRes, StatModifierType::Diff, 3.0)]
        );
        // Round 17: `AttackTrait` lands in the option's trait list.
        assert!(only(30800).is_empty());
        assert!(!data.get(30800).unwrap().attack_traits.is_empty());
    }
}
