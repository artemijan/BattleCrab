//! Spoil, sweep, sow and harvest.

use super::effect::Cx;
use crate::model::skill;

pub(super) fn build(cx: &Cx<'_>) -> Option<Vec<skill::effects::SkillEffect>> {
    let &Cx { xml_name, .. } = cx;

    Some(match xml_name.as_str() {
        // Spoil (254/…): mark the mob spoiled. No params — the
        // landing roll and target checks live in the effect handler.
        "Spoil" => vec![skill::effects::SkillEffect::Spoil],
        // Sweeper (42/474): claim the dead mob's spoil loot.
        "Sweeper" => vec![skill::effects::SkillEffect::Sweeper],
        "Plunder" => vec![skill::effects::SkillEffect::Plunder],
        // ConsumeBody (paired with Sweeper on 42): decay the corpse.
        "ConsumeBody" => vec![skill::effects::SkillEffect::ConsumeBody],
        // Sow (2097): the manor sow, cast via a Seed item.
        "Sow" => vec![skill::effects::SkillEffect::Sow],
        // Harvesting (2098): claim a sown corpse's crop.
        "Harvesting" => vec![skill::effects::SkillEffect::Harvesting],
        _ => return None,
    })
}
