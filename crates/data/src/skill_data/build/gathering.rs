use super::effect::Cx;
use crate::model::skill;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx { xml_name, .. } = cx;

    Some(match xml_name.as_str() {
        "Spoil" => vec![skill::effects::SkillEffect::Spoil],
        "Sweeper" => vec![skill::effects::SkillEffect::Sweeper],
        "Plunder" => vec![skill::effects::SkillEffect::Plunder],
        "ConsumeBody" => vec![skill::effects::SkillEffect::ConsumeBody],
        "Sow" => vec![skill::effects::SkillEffect::Sow],
        "Harvesting" => vec![skill::effects::SkillEffect::Harvesting],
        _ => return None,
    })
}
