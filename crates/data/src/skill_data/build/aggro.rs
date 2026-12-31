//! Hate and target-me effects.

use super::effect::Cx;
use crate::model::skill;
use commons::number::ToNumber;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx { xml_name, .. } = cx;
    let param = |key: &str| cx.param(key);

    Some(match xml_name.as_str() {
        "TargetMe" => vec![skill::effects::SkillEffect::TargetMe],
        "TargetMeProbability" => {
            vec![skill::effects::SkillEffect::TargetMeProbability {
                chance: param("chance").unwrap_or(100.0).to_i32(),
            }]
        }
        "TargetCancel" => {
            let chance = cx.int_param("chance", 100);
            vec![skill::effects::SkillEffect::TargetCancel { chance }]
        }
        // Aggression 28/18, Judgment 401, Tribunal 400: no params.
        "GetAgro" => vec![skill::effects::SkillEffect::GetAgro],
        // Charm 15, Lure 51: `power` (default 0, Java always
        // instantiates the handler even with no param).
        "AddHate" => {
            vec![skill::effects::SkillEffect::AddHate {
                power: param("power").unwrap_or(0.0),
            }]
        }
        "DeleteHate" => {
            let chance = cx.int_param("chance", 100);
            vec![skill::effects::SkillEffect::DeleteHate { chance }]
        }
        "DeleteTopAgro" => vec![skill::effects::SkillEffect::DeleteTopAgro {
            chance: cx.int_param("chance", 100),
        }],
        "DeleteHateOfMe" => {
            let chance = cx.int_param("chance", 100);
            vec![skill::effects::SkillEffect::DeleteHateOfMe { chance }]
        }
        "RandomizeHate" => vec![skill::effects::SkillEffect::RandomizeHate {
            chance: cx.int_param("chance", 100),
        }],
        _ => return None,
    })
}
