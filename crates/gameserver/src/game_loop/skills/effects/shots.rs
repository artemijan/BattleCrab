//! Shots a cast uses: `Skill.useSoulShot`, and uncharging and recharging the
//! caster's shots around a cast.

use crate::game_loop::world::World;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

/// Java `Skill.useSoulShot()` — `hasEffectType(PHYSICAL_ATTACK,
/// PHYSICAL_ATTACK_HP_LINK)`, over every effect scope: the handlers that
/// declare one of the two types are `PhysicalDamage`, `PhysicalDamageHpLink`,
/// `PhysicalDamageSaveHp`, `PhysicalDamageWeaponBonus`, `PhysicalSoulDamage`,
/// `EnergyDamage` and the three blows. A potion, a buff or a toggle has none
/// of them and leaves the soulshot alone.
pub(crate) fn uses_soulshot(skill: &Skill) -> bool {
    [
        &skill.effects,
        &skill.self_effects,
        &skill.pve_effects,
        &skill.pvp_effects,
        &skill.channeling_effects,
        &skill.start_effects,
        &skill.end_effects,
    ]
    .into_iter()
    .flatten()
    .any(|e| {
        matches!(
            e,
            SkillEffect::PhysicalDamage { .. }
                | SkillEffect::PhysicalDamageHpLink { .. }
                | SkillEffect::PhysicalDamageSaveHp { .. }
                | SkillEffect::PhysicalDamageWeaponBonus { .. }
                | SkillEffect::PhysicalSoulDamage { .. }
                | SkillEffect::EnergyDamage { .. }
                | SkillEffect::Blow { .. }
        )
    })
}

/// The tail of Java `Skill.activateSkill`: the shot is spent **once per
/// cast**, after every target and the self effects — the spiritshot when
/// `useSpiritShot()` (`_magic == 1`), else the soulshot when
/// [`uses_soulshot`]. A summon spends its Beast shot charge the same way.
pub(crate) fn uncharge_cast_shot(world: &mut World, caster_oid: i32, skill: &Skill) {
    use data::model::ShotType;

    let summon = crate::game_loop::combat::is_npc_oid(caster_oid);
    if skill.magic_type == 1 {
        if summon {
            crate::game_loop::servitor::uncharge_spiritshot(world, caster_oid);
        } else if let Some(p) = world
            .objects
            .get_component_mut::<data::model::Player>(&caster_oid)
        {
            // `isChargedShot(BLESSED_SPIRITSHOTS) ? BLESSED_SPIRITSHOTS : SPIRITSHOTS`.
            let shot = if p.is_charged_shot(ShotType::BlessedSpiritshots) {
                ShotType::BlessedSpiritshots
            } else {
                ShotType::Spiritshots
            };
            p.uncharge_shot(shot);
        }
    } else if uses_soulshot(skill) {
        if summon {
            crate::game_loop::servitor::uncharge_soulshot(world, caster_oid);
        } else if let Some(p) = world
            .objects
            .get_component_mut::<data::model::Player>(&caster_oid)
        {
            p.uncharge_shot(ShotType::Soulshots);
        }
    }
}

/// `caster.rechargeShots(skill.useSoulShot(), skill.useSpiritShot(), false)`
/// — `SkillCaster.finishSkill`'s last line, and what puts the charge back
/// for the next cast: the player's auto-use shots, the Beast shots a
/// summon draws from its owner, or a monster's own (`Npc.rechargeShots`).
pub(crate) fn recharge_cast_shots(world: &mut World, caster_oid: i32, skill: &Skill) {
    let (physical, magic) = (uses_soulshot(skill), skill.magic_type == 1);
    if !physical && !magic {
        return;
    }
    if crate::game_loop::combat::is_npc_oid(caster_oid) {
        if crate::game_loop::servitor::owner_of(world, caster_oid).is_none() {
            crate::game_loop::npc::shots::recharge_shots(world, caster_oid, physical, magic);
            return;
        }
        if magic {
            crate::game_loop::servitor::recharge_spiritshots(world, caster_oid);
        }
        if physical {
            crate::game_loop::servitor::recharge_shots(world, caster_oid, true);
        }
    } else {
        crate::game_loop::items::recharge_shots(world, caster_oid, physical, magic, false);
    }
}
