use super::super::value_at;
use super::effect::Cx;
use crate::model::skill;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx {
        xml_name,
        params,
        level,
        ..
    } = cx;

    Some(match xml_name.as_str() {
        "DefenceTrait" | "AttackTrait" => {
            // Trait name -> percent; a defence value of 100% or more means
            // invulnerable.
            let traits: Vec<(skill::traits::TraitType, f64)> = params
                .keys()
                .filter_map(|key| {
                    let raw = value_at(params, key, level)?;
                    let pct: f64 = raw.parse().ok()?;
                    Some((skill::traits::TraitType::from_xml(key), pct / 100.0))
                })
                .collect();
            vec![if xml_name == "DefenceTrait" {
                skill::effects::SkillEffect::DefenceTrait { traits }
            } else {
                skill::effects::SkillEffect::AttackTrait { traits }
            }]
        }
        _ => return None,
    })
}
