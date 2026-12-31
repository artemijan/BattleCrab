use rustc_hash::FxHashMap;

use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;

use super::npc_data::NpcData;
use super::skill_data::SkillData;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AiSkillScope {
    Buff,
    Debuff,
    Negative,
    Attack,
    Immobilize,
    Heal,
    Res,
    /// "Chance of trouble": mutes, blocks and debuffs worth using on a casting
    /// target.
    Cot,
    Universal,
    LongRange,
    ShortRange,
    General,
    Suicide,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcAiSkills {
    buckets: FxHashMap<AiSkillScope, Vec<(i32, i32)>>,
}

impl NpcAiSkills {
    pub fn get(&self, scope: AiSkillScope) -> &[(i32, i32)] {
        self.buckets.get(&scope).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buckets.is_empty()
    }

    fn push(&mut self, scope: AiSkillScope, skill: (i32, i32)) {
        self.buckets.entry(scope).or_default().push(skill);
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcAiSkillIndex {
    by_npc: FxHashMap<i32, NpcAiSkills>,
}

impl NpcAiSkillIndex {
    pub fn build(npc_data: &NpcData, skill_data: &SkillData) -> Self {
        let mut by_npc = FxHashMap::default();
        for template in npc_data.all() {
            let mut ai = NpcAiSkills::default();
            for &(skill_id, level) in &template.skill_list {
                let Some(skill) = skill_data.get(skill_id, level) else {
                    continue;
                };
                if skill.operate_type == OperateType::Passive {
                    continue;
                }
                for scope in classify(skill) {
                    ai.push(scope, (skill_id, level));
                }
            }
            if !ai.is_empty() {
                by_npc.insert(template.id, ai);
            }
        }
        Self { by_npc }
    }

    #[must_use]
    pub fn get(&self, npc_id: i32) -> Option<&NpcAiSkills> {
        self.by_npc.get(&npc_id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_npc.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_npc.is_empty()
    }
}

/// The first matching arm wins: reordering the ladder changes which bucket a
/// skill lands in.
fn classify(skill: &crate::model::skill::Skill) -> Vec<AiSkillScope> {
    use AiSkillScope as S;

    if skill.is_suicide_attack {
        return vec![S::Suicide];
    }
    let mut scopes = vec![S::General];

    let range_scope = if skill.cast_range <= 150 {
        S::ShortRange
    } else {
        S::LongRange
    };

    let has =
        |e: &[fn(&SkillEffect) -> bool]| skill.effects.iter().any(|se| e.iter().any(|f| f(se)));

    if skill.is_continuous {
        if skill.is_debuff {
            scopes.push(S::Debuff);
            scopes.push(S::Cot);
            scopes.push(range_scope);
        } else {
            scopes.push(S::Buff);
        }
    } else if has(&[is_dispel]) {
        scopes.push(S::Negative);
        scopes.push(range_scope);
    } else if has(&[is_heal]) {
        scopes.push(S::Heal);
    } else if has(&[is_attack]) {
        scopes.push(S::Attack);
        scopes.push(S::Universal);
        scopes.push(range_scope);
    } else if has(&[is_sleep]) {
        // Unreachable: sleep and stun both parse to `BlockActions`.
        scopes.push(S::Immobilize);
    } else if has(&[is_block_actions, is_root]) {
        scopes.push(S::Immobilize);
        scopes.push(range_scope);
    } else if has(&[is_mute, is_block_control]) {
        scopes.push(S::Cot);
        scopes.push(range_scope);
    } else if has(&[is_dot]) {
        scopes.push(range_scope);
    } else if has(&[is_resurrection]) {
        scopes.push(S::Res);
    } else {
        scopes.push(S::Universal);
    }

    scopes
}

fn is_dispel(e: &SkillEffect) -> bool {
    matches!(
        e,
        SkillEffect::DispelAll
            | SkillEffect::DispelByCategory { .. }
            | SkillEffect::DispelBySlot { .. }
            | SkillEffect::DispelBySlotMyself { .. }
            | SkillEffect::DispelBySlotProbability { .. }
    )
}
fn is_heal(e: &SkillEffect) -> bool {
    matches!(
        e,
        SkillEffect::Heal { .. } | SkillEffect::HealPercent { .. } | SkillEffect::HpCpHeal { .. }
    )
}
fn is_attack(e: &SkillEffect) -> bool {
    let physical = matches!(
        e,
        SkillEffect::PhysicalDamage { .. }
            | SkillEffect::PhysicalDamageSaveHp { .. }
            | SkillEffect::PhysicalDamageWeaponBonus { .. }
            | SkillEffect::PhysicalSoulDamage { .. }
            | SkillEffect::EnergyDamage { .. }
            | SkillEffect::Blow { .. }
            | SkillEffect::PhysicalDamageHpLink { .. }
            | SkillEffect::DeathLink { .. }
            | SkillEffect::HpDrain { .. }
    );
    physical
        || matches!(
            e,
            SkillEffect::MagicalDamage { .. }
                | SkillEffect::MagicalDamageByAbnormal { .. }
                | SkillEffect::MagicalDamageByAbnormalSlot { .. }
                | SkillEffect::MagicalDamageMp { .. }
                | SkillEffect::MagicalDamageRange { .. }
                | SkillEffect::MagicalSoulDamage { .. }
                | SkillEffect::MagicalAbnormalDispelDamage { .. }
        )
}
fn is_sleep(_e: &SkillEffect) -> bool {
    false
}
fn is_block_actions(e: &SkillEffect) -> bool {
    matches!(e, SkillEffect::BlockActions { .. })
}
fn is_root(e: &SkillEffect) -> bool {
    matches!(e, SkillEffect::Root)
}
fn is_mute(e: &SkillEffect) -> bool {
    matches!(e, SkillEffect::Mute)
}
fn is_block_control(e: &SkillEffect) -> bool {
    matches!(e, SkillEffect::BlockControl)
}
fn is_dot(e: &SkillEffect) -> bool {
    matches!(
        e,
        SkillEffect::DamOverTime { .. } | SkillEffect::DamOverTimePercent { .. }
    )
}
fn is_resurrection(_e: &SkillEffect) -> bool {
    // No NPC carries a resurrect skill, so nothing lands in RES.
    false
}
