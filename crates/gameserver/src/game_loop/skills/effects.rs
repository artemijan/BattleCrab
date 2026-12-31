use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::components::stats::Vitals;
use data::model::punishment::{PunishmentAffect, PunishmentType};
use data::model::skill::Skill;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;

use super::instant;

use rolls::{roll_magic_crit, skill_evasion_dodges};
use shots::uses_soulshot;
mod aggro;
pub(crate) mod charges;
mod continuous;
pub(crate) mod control;
mod creature;
pub(crate) mod damage;
mod dispel;
mod escape;
pub(crate) mod gathering;
pub(crate) mod icons;
mod instant_families;
pub(crate) mod rolls;
pub(crate) mod shots;
pub(crate) mod souls;
pub(crate) mod summoning;
pub(crate) mod support;
pub(crate) mod suppress;
mod ticks;
mod traits;
pub(crate) mod triggers;
pub(crate) mod vitals;

pub(crate) use continuous::{
    apply_continuous_effects, refresh_abnormal_visuals, restore_persisted_buffs,
    set_collision_grown, stop_fake_death,
};
pub(crate) use control::{
    break_fake_death_on_damage, casting_resists_abnormal, confuse_chance_passes, fear_action,
    knock_back, stop_effects_on_action, stop_effects_on_damage, try_break_real_target,
    try_break_stun,
};
#[cfg(test)]
pub(crate) use creature::creature_level_for_test;
pub(crate) use creature::{creature_level, creature_name};
pub(crate) use damage::{
    SkillHit, apply_buff_to_npc, apply_skill_damage, attribute_mod, attribute_mod_no_skill,
    broadcast_target_buffs, broadcast_vitals, caster_m_atk, defence_after_shield,
    dot_interval_ticks, dot_tick_damage, has_any_abnormal, recompute_max_vitals,
    recompute_npc_buffed_stats, refresh_summon_info, schedule_dam_over_time, skill_trait_mod,
    skill_trait_mod_raw, target_m_def, target_p_def,
};
pub(crate) use dispel::{dispel_all, dispel_all_except};
#[cfg(test)]
pub(crate) use gathering::{calc_harvest_success, calc_sow_success};
pub(crate) use gathering::{is_spoil_owner, sweep_fits};
pub(crate) use support::send_sm;
pub(crate) use support::{
    broadcast_social_action, get_momentum, grant_and_notify, random_damage_multiplier_of,
    roll_magic_failure,
};
pub(crate) use ticks::{
    FinishType, buff_message_rows, expire_active_buffs, expire_buffs_where, handle_buff_expire,
    handle_buff_finish, handle_buff_finish_of, handle_dam_over_time_tick, handle_get_momentum_tick,
    notify_buff_list_change, schedule_get_momentum, stop_effects_on_death,
};
pub(crate) use traits::{
    calc_attack_trait_bonus, calc_general_trait_bonus, calc_weakness_bonus,
    calc_weapon_trait_bonus, caster_display_name, level_mod_of, maybe_buff_level,
    merge_attack_traits, merge_defence_traits, merge_skill_rates, mp_consume_for,
    player_or_npc_level, pvp_pve_bonus, refresh_passive_skill_rates, remove_attack_traits,
    remove_defence_traits, remove_skill_rates, reuse_time_for, roll_physical_skill_crit,
};
pub(crate) use triggers::{
    call_skill::handle_call_skill_cast, call_skill::is_cheap_shot, call_skill::skill_use_blocked,
    fire_avoid_triggers, fire_damage_dealt_triggers, fire_damage_received_triggers,
    fire_hp_change_triggers, fire_kill_triggers, fire_magic_type_triggers,
    fire_option_attack_triggers, fire_option_cast_triggers, listeners::absorb_damage,
    listeners::can_cheat_death, listeners::can_equip_cloak, listeners::cheat_death,
    listeners::is_ignoring_skill_effects, started_skills,
};
#[cfg(test)]
pub(crate) use vitals::recharge_level_penalty;

pub(crate) fn buffs_snapshot<T>(
    world: &World,
    object_id: i32,
    f: impl FnMut(&ActiveBuff) -> Option<T>,
) -> Vec<T> {
    world
        .objects
        .get_component::<Buffs>(&object_id)
        .map_or_default(|buffs| buffs.0.iter().filter_map(f).collect())
}

/// An explicit list, so a new damage effect must decide about dodging.
fn is_damage_effect(effect: &SkillEffect) -> bool {
    matches!(
        effect,
        SkillEffect::MagicalDamage { .. }
            | SkillEffect::PhysicalDamage { .. }
            | SkillEffect::MagicalDamageRange { .. }
            | SkillEffect::MagicalSoulDamage { .. }
            | SkillEffect::MagicalDamageByAbnormal { .. }
            | SkillEffect::MagicalDamageByAbnormalSlot { .. }
            | SkillEffect::PhysicalDamageHpLink { .. }
            | SkillEffect::PhysicalSoulDamage { .. }
            | SkillEffect::PhysicalDamageWeaponBonus { .. }
            | SkillEffect::PhysicalDamageSaveHp { .. }
            | SkillEffect::MagicalAbnormalDispelDamage { .. }
            | SkillEffect::Blow { .. }
            | SkillEffect::EnergyDamage { .. }
            | SkillEffect::HpDrain { .. }
            | SkillEffect::DeathLink { .. }
    )
}

/// Checked after the evasion roll. The blows and a few others check it
/// themselves; `EnergyDamage`, `MagicalDamageRange`, `Lethal` and `RealDamage`
/// do not.
fn refuses_alike_dead_caster(effect: &SkillEffect) -> bool {
    matches!(
        effect,
        SkillEffect::MagicalDamage { .. }
            | SkillEffect::MagicalSoulDamage { .. }
            | SkillEffect::MagicalDamageByAbnormal { .. }
            | SkillEffect::MagicalDamageByAbnormalSlot { .. }
            | SkillEffect::PhysicalDamage { .. }
            | SkillEffect::PhysicalDamageHpLink { .. }
            | SkillEffect::PhysicalDamageSaveHp { .. }
            | SkillEffect::PhysicalDamageWeaponBonus { .. }
            | SkillEffect::PhysicalSoulDamage { .. }
            | SkillEffect::HpDrain { .. }
            | SkillEffect::DeathLink { .. }
    )
}

/// The ceiling a heal (and vampiric absorption) may restore to.
pub(crate) fn max_recoverable_hp(world: &World, object_id: i32, max_hp: i32) -> f64 {
    let stat = data::model::stats::Stat::MaxRecoverableHp;
    crate::game_loop::helpers::stat_value(world, object_id, stat, f64::from(max_hp))
}

pub(crate) fn potion_bonus(
    world: &World,
    object_id: i32,
    stat: data::model::stats::Stat,
    potion: bool,
) -> f64 {
    if potion {
        crate::game_loop::helpers::stat_value(world, object_id, stat, 0.0)
    } else {
        0.0
    }
}

pub(crate) fn blocks_life_drain(world: &World, oid: i32) -> bool {
    super::abnormal::flags_of(world, oid) & data::model::skill::effect_flag::BLOCK_LIFE_DRAIN != 0
}

pub(crate) fn apply_skill_effects(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    if is_ignoring_skill_effects(world, target_oid, skill.id, skill.level) {
        return;
    }
    apply_instant_effects(world, caster_oid, target_oid, skill);
    apply_continuous_half(world, caster_oid, target_oid, skill);
}

#[expect(
    clippy::match_same_arms,
    reason = "each empty arm says where its effects are handled instead"
)]
pub(crate) fn apply_instant_effects(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    let ctx = cast_ctx(world, caster_oid, target_oid, skill);
    for effect in &skill.effects {
        // Evasion is rolled per damage effect, so a dodged nuke still leaves
        // the debuff its own roll.
        if is_damage_effect(effect) && skill_evasion_dodges(world, caster_oid, target_oid, skill) {
            continue;
        }
        if refuses_alike_dead_caster(effect)
            && crate::game_loop::helpers::is_alike_dead(world, caster_oid)
        {
            continue;
        }
        match effect {
            SkillEffect::MagicalDamage { .. }
            | SkillEffect::MagicalSoulDamage { .. }
            | SkillEffect::MagicalDamageByAbnormal { .. }
            | SkillEffect::MagicalDamageByAbnormalSlot { .. }
            | SkillEffect::RealDamage { .. }
            | SkillEffect::MagicalDamageRange { .. }
            | SkillEffect::MagicalDamageMp { .. }
            | SkillEffect::PhysicalDamage { .. }
            | SkillEffect::PhysicalDamageHpLink { .. }
            | SkillEffect::PhysicalDamageWeaponBonus { .. }
            | SkillEffect::PhysicalDamageSaveHp { .. }
            | SkillEffect::PhysicalSoulDamage { .. }
            | SkillEffect::Blow { .. }
            | SkillEffect::Lethal { .. }
            | SkillEffect::HpDrain { .. }
            | SkillEffect::DeathLink { .. }
            | SkillEffect::EnergyDamage { .. }
            | SkillEffect::MagicalAbnormalDispelDamage { .. } => {
                instant_families::instant_damage(world, &ctx, skill, effect);
            }
            SkillEffect::ModifyVital { .. }
            | SkillEffect::ManaHeal { .. }
            | SkillEffect::ManaHealByLevel { .. }
            | SkillEffect::ManaHealPercent { .. }
            | SkillEffect::MpRestore { .. }
            | SkillEffect::Resurrection { .. }
            | SkillEffect::CpHealPercent { .. }
            | SkillEffect::CpHeal { .. }
            | SkillEffect::HpByLevel { .. }
            | SkillEffect::HpCpHeal { .. }
            | SkillEffect::Heal { .. }
            | SkillEffect::HealPercent { .. }
            | SkillEffect::Recovery
            | SkillEffect::Hp { .. }
            | SkillEffect::RebalanceHp
            | SkillEffect::RebalanceHpSummon
            | SkillEffect::Cp { .. } => {
                instant_families::instant_vitals(world, &ctx, skill, effect);
            }
            SkillEffect::Feed { .. }
            | SkillEffect::SummonAgathion { .. }
            | SkillEffect::UnsummonAgathion
            | SkillEffect::SummonCubic { .. }
            | SkillEffect::SummonHallucination { .. }
            | SkillEffect::SummonTrap { .. }
            | SkillEffect::TrapDetect { .. }
            | SkillEffect::TrapRemove { .. }
            | SkillEffect::SummonNpc { .. }
            | SkillEffect::UnsummonServitors
            | SkillEffect::Ride { .. }
            | SkillEffect::SummonPet
            | SkillEffect::SummonMulti { .. }
            | SkillEffect::Summon { .. }
            | SkillEffect::Unsummon { .. }
            | SkillEffect::SacrificeSummon => {
                instant_families::instant_summon(world, &ctx, skill, effect);
            }
            SkillEffect::Confuse { .. }
            | SkillEffect::RandomizeHate { .. }
            | SkillEffect::Bluff { .. }
            | SkillEffect::TransferHate { .. }
            | SkillEffect::Detection
            | SkillEffect::TargetCancel { .. }
            | SkillEffect::SkillTurning { .. }
            | SkillEffect::TargetMeProbability { .. }
            | SkillEffect::GetAgro
            | SkillEffect::AddHate { .. }
            | SkillEffect::DeleteHate { .. }
            | SkillEffect::DeleteHateOfMe { .. }
            | SkillEffect::DeleteTopAgro { .. } => {
                instant_families::instant_control(world, &ctx, skill, effect);
            }
            SkillEffect::KnockBack { .. }
            | SkillEffect::PullBack { .. }
            | SkillEffect::Blink { .. }
            | SkillEffect::BlinkSwap
            | SkillEffect::CallParty
            | SkillEffect::TeleportToPlayer
            | SkillEffect::CallTargetParty
            | SkillEffect::TeleportToNpc { .. }
            | SkillEffect::TeleportToTarget
            | SkillEffect::FlyAway { .. }
            | SkillEffect::TeleportToSummon { .. }
            | SkillEffect::Escape { .. }
            | SkillEffect::Teleport { .. }
            | SkillEffect::CallPc { .. } => {
                instant_families::instant_movement(world, &ctx, skill, effect);
            }
            SkillEffect::TriggerSkill { .. }
            | SkillEffect::CallRandomSkill { .. }
            | SkillEffect::AbnormalTimeChange { .. }
            | SkillEffect::CallLearnedSkill { .. }
            | SkillEffect::CallSkill { .. }
            | SkillEffect::ReuseSkillById { .. }
            | SkillEffect::DispelBySlotMyself { .. }
            | SkillEffect::DispelAll
            | SkillEffect::DispelBySlot { .. }
            | SkillEffect::DispelBySlotProbability { .. }
            | SkillEffect::DispelByCategory { .. }
            | SkillEffect::StealAbnormal { .. } => {
                instant_families::instant_skill_call(world, &ctx, skill, effect);
            }
            SkillEffect::ClassChange { .. }
            | SkillEffect::GiveFame { .. }
            | SkillEffect::ConvertItem
            | SkillEffect::HairAccessorySet
            | SkillEffect::FocusMomentum { .. }
            | SkillEffect::FocusMaxMomentum
            | SkillEffect::FocusSouls { .. }
            | SkillEffect::GiveItem { .. }
            | SkillEffect::GiveItemRandom { .. }
            | SkillEffect::GiveSp { .. }
            | SkillEffect::VitalityPointUp { .. }
            | SkillEffect::RefuelAirship { .. }
            | SkillEffect::PkCount { .. }
            | SkillEffect::KarmaCount { .. }
            | SkillEffect::GiveXp { .. }
            | SkillEffect::ResetInstanceEntry { .. }
            | SkillEffect::ChangeAppearance { .. }
            | SkillEffect::SendSystemMessageToClan { .. }
            | SkillEffect::AddTeleportBookmarkSlot { .. }
            | SkillEffect::AddPcCafePoints { .. }
            | SkillEffect::SetSkill { .. }
            | SkillEffect::GiveRecommendation { .. }
            | SkillEffect::OpenRecipeBook { .. } => {
                instant_families::instant_grant(world, &ctx, skill, effect);
            }
            SkillEffect::OpenDoor { .. }
            | SkillEffect::OpenChest
            | SkillEffect::Spoil
            | SkillEffect::Sweeper
            | SkillEffect::Plunder
            | SkillEffect::Sow
            | SkillEffect::Harvesting
            | SkillEffect::ConsumeBody => {
                instant_families::instant_gathering(world, &ctx, skill, effect);
            }
            SkillEffect::FlipBlock
            | SkillEffect::CreateHeadquarter { .. }
            | SkillEffect::TakeCastleStart
            | SkillEffect::TakeCastle { .. }
            | SkillEffect::TakeFort
            | SkillEffect::TakeFortStart => {
                instant_families::instant_siege(world, &ctx, skill, effect);
            }
            SkillEffect::NightStatModify { .. }
            | SkillEffect::SkillEvasion { .. }
            | SkillEffect::TransferDamageToPlayer
            | SkillEffect::Relax { .. }
            | SkillEffect::ChameleonRest { .. } => {
                instant_families::instant_on_start(world, &ctx, skill, effect);
            }
            SkillEffect::Distrust | SkillEffect::AirBind => {}
            SkillEffect::PolearmSingleTarget => {}
            SkillEffect::AbsorbDamage { .. }
            | SkillEffect::CheatDeath { .. }
            | SkillEffect::BlockSkill { .. }
            | SkillEffect::ResistSkill { .. }
            | SkillEffect::TriggerSkillByHpPercent { .. }
            | SkillEffect::EnableCloak
            | SkillEffect::IgnoreDeath
            | SkillEffect::BlockLifeDrain
            | SkillEffect::CrystalGradeModify { .. } => {}
            SkillEffect::DisableSkill { .. }
            | SkillEffect::SkillTurningOverTime { .. }
            | SkillEffect::Disarmor { .. }
            | SkillEffect::Compelling
            | SkillEffect::ReplaceSkillBySkill { .. }
            | SkillEffect::AddSkillBySkill { .. }
            | SkillEffect::TrackLimitedSkill
            | SkillEffect::LimitSkill => {}
            SkillEffect::Faceoff | SkillEffect::CheapShot | SkillEffect::DuelistFury => {}
            SkillEffect::ReduceDropPenalty { .. } | SkillEffect::ResurrectionSpecial { .. } => {}
            SkillEffect::Betray => {}
            SkillEffect::ImmobilePetBuff => {}
            SkillEffect::AttackBehind
            | SkillEffect::HpCpHealCritical
            | SkillEffect::ProtectDeathPenalty
            | SkillEffect::RemoveEquipPenalty
            | SkillEffect::DetectHiddenObjects
            | SkillEffect::ChangeFishingMastery => {}
            SkillEffect::TriggerSkillByDeathBlow { .. } | SkillEffect::GiveItemByExp { .. } => {}
            SkillEffect::CreateItem { .. } | SkillEffect::CreateCommonItem { .. } => {}
            // The magic-crit burst happens only if the debuff landed, so it is
            // applied after `apply_continuous_effects`.
            SkillEffect::DamOverTime { .. } => {}
            SkillEffect::DamOverTimePercent { .. } | SkillEffect::MagicalDamageOverTime { .. } => {}
            SkillEffect::Hide | SkillEffect::Disarm => {}
            SkillEffect::Grow => {}
            SkillEffect::ServitorShare { .. } => {}
            SkillEffect::BlockChat
            | SkillEffect::BlockParty
            | SkillEffect::BlockAction { .. }
            | SkillEffect::PvpFlag => {}
            SkillEffect::StatModifier(_) => {}
            SkillEffect::MaxVitalHeal { .. } => {}
            SkillEffect::BlockActions { .. }
            | SkillEffect::Root
            | SkillEffect::BlockAbnormalSlot { .. }
            | SkillEffect::Mute
            | SkillEffect::PhysicalMute
            | SkillEffect::DebuffBlock
            | SkillEffect::BlockControl
            | SkillEffect::SilentMove
            | SkillEffect::Lucky
            | SkillEffect::Crystallize { .. }
            | SkillEffect::BuffBlock
            | SkillEffect::PhysicalShieldAngleAll
            | SkillEffect::Passive
            | SkillEffect::Untargetable
            | SkillEffect::DisableTargeting
            | SkillEffect::PhysicalDamageMute
            | SkillEffect::BlockResurrection
            | SkillEffect::BlockEscape
            | SkillEffect::AbnormalShield { .. }
            | SkillEffect::BlockMove
            | SkillEffect::ReflectSkill { .. }
            | SkillEffect::TriggerSkillByDamageDealt { .. }
            | SkillEffect::TriggerSkillByDamageReceived { .. }
            | SkillEffect::TriggerSkillByMagicType { .. }
            | SkillEffect::TriggerSkillBySkill { .. }
            | SkillEffect::TriggerSkillBySkillDamage { .. }
            | SkillEffect::TriggerSkillByKill { .. }
            | SkillEffect::TriggerSkillByAvoid { .. }
            | SkillEffect::NoblesseBless
            | SkillEffect::DamageBlock { .. } => {}
            SkillEffect::FakeDeath { .. } | SkillEffect::Fear { .. } => {}
            SkillEffect::TargetMe => {}
            SkillEffect::GetMomentum { .. } => {}
            SkillEffect::SoulEating { .. } => {}
            SkillEffect::HealOverTime { .. }
            | SkillEffect::ManaDamOverTime { .. }
            | SkillEffect::ManaHealOverTime { .. }
            | SkillEffect::RecoverVitalityInPeaceZone { .. }
            | SkillEffect::MpConsumePerLevel { .. }
            | SkillEffect::CallSkillOnActionTime { .. }
            | SkillEffect::Synergy { .. } => {}
            SkillEffect::Transform { .. } | SkillEffect::ChangeBody { .. } => {}
            SkillEffect::ProtectionBlessing => {}
            SkillEffect::DefenceTrait { .. }
            | SkillEffect::VampiricAttack { .. }
            | SkillEffect::AttackTrait { .. } => {}
            SkillEffect::MagicMpCost { .. }
            | SkillEffect::Reuse { .. }
            | SkillEffect::DamageShield { .. }
            | SkillEffect::SphericBarrier { .. } => {}
        }
    }
}

fn cast_ctx(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> instant::CastCtx {
    // Shots are not spent here but once per cast, so every target of an AoE
    // gets the bonus.
    let heal_caster = {
        use data::model::formulas::heal::HealCaster;
        match world
            .objects
            .get_component::<data::model::Player>(&caster_oid)
        {
            Some(p) if world.data.categories.contains("MAGE_GROUP", p.class_id) => {
                HealCaster::PlayerMage
            }
            Some(_) => HealCaster::PlayerFighter,
            None if world
                .objects
                .get_component::<data::model::components::summons::ServitorOf>(&caster_oid)
                .is_some() =>
            {
                HealCaster::Summon
            }
            None => HealCaster::Npc,
        }
    };
    let (sps, bss) = if skill.magic_type != 1 {
        (false, false)
    } else if crate::game_loop::combat::is_npc_oid(caster_oid) {
        (
            world
                .objects
                .get_component::<data::model::components::combat::ChargedShots>(&caster_oid)
                .is_some_and(|c| c.spiritshot),
            crate::game_loop::servitor::blessed_spiritshot_charged(world, caster_oid),
        )
    } else {
        world
            .objects
            .get_component::<data::model::Player>(&caster_oid)
            .map_or((false, false), |p| {
                (
                    p.is_charged_shot(data::model::ShotType::Spiritshots),
                    p.is_charged_shot(data::model::ShotType::BlessedSpiritshots),
                )
            })
    };
    let shots_bonus = crate::game_loop::combat::shots_bonus_of(world, caster_oid);

    let ss = uses_soulshot(skill)
        && if crate::game_loop::combat::is_npc_oid(caster_oid) {
            world
                .objects
                .get_component::<data::model::components::combat::ChargedShots>(&caster_oid)
                .is_some_and(|c| c.soulshot)
        } else {
            world
                .objects
                .get_component::<data::model::Player>(&caster_oid)
                .is_some_and(|p| p.is_charged_shot(data::model::ShotType::Soulshots))
        };

    instant::CastCtx {
        caster_oid,
        target_oid,
        can_crit: true,
        ss,
        sps,
        bss,
        shots_bonus,
        heal_caster,
    }
}

pub(crate) fn apply_continuous_half(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    let landed = apply_continuous_effects(world, caster_oid, target_oid, skill, None);
    if landed {
        dam_over_time_crit_burst(world, caster_oid, target_oid, skill);
    }
    share_with_servitor(world, caster_oid, target_oid, skill, landed);
}

/// Only servitors, not pets (`servitors_of` excludes them). A recovery herb
/// shares the whole skill; other buffs only the continuous part, rolled afresh.
fn share_with_servitor(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    landed: bool,
) {
    if !skill.shared_with_summon
        || !((landed && skill.is_continuous && !skill.is_debuff) || skill.is_recovery_herb)
    {
        return;
    }
    if skill.abnormal_type == "TRANSFORM" || skill.abnormal_type == "CHANGEBODY" {
        return;
    }
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        return;
    }
    for servitor in crate::game_loop::servitor::servitors_of(world, target_oid) {
        if skill.is_recovery_herb {
            apply_skill_effects(world, caster_oid, servitor, skill);
        } else if !is_ignoring_skill_effects(world, servitor, skill.id, skill.level) {
            apply_continuous_effects(world, caster_oid, servitor, skill, None);
        }
    }
}

/// The burst is `power * 10`, clamped to leave the target alive unless
/// `canKill`, and only on a debuff that landed.
fn dam_over_time_crit_burst(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    if skill.operate_type == data::model::skill::target::OperateType::Toggle
        || skill.magic_type != 1
    {
        return;
    }
    for effect in &skill.effects {
        let SkillEffect::DamOverTime {
            power, can_kill, ..
        } = effect
        else {
            continue;
        };
        if !roll_magic_crit(world, caster_oid, target_oid, skill) {
            continue;
        }
        let mut damage = *power * 10.0;
        if !*can_kill {
            let cur_hp = world
                .objects
                .get_component::<Vitals>(&target_oid)
                .map_or(0.0, |v| v.cur_hp);
            if damage >= cur_hp - 1.0 {
                damage = cur_hp - 1.0;
            }
        }
        crate::game_loop::combat::apply_physical_damage(
            world,
            caster_oid,
            target_oid,
            damage,
            crate::game_loop::combat::DamageHit {
                dot: true,
                magic: true,
                critical: true,
                cast_range: skill.cast_range,
                skill_id: skill.id,
                ..crate::game_loop::combat::DamageHit::SKILL
            },
        );
    }
}

/// Expiry 0 means forever: the buff is the timer.
pub(crate) fn start_bot_report_punishment(
    world: &mut World,
    player_oid: i32,
    ptype: PunishmentType,
    reason: &str,
) {
    crate::game_loop::moderation::punishment::start_punishment(
        world,
        player_oid.to_string(),
        PunishmentAffect::Character,
        ptype,
        0,
        reason.to_string(),
        "system".to_string(),
    );
}

pub(crate) fn stop_bot_report_punishment(
    world: &mut World,
    player_oid: i32,
    ptype: PunishmentType,
) {
    crate::game_loop::moderation::punishment::stop_punishment(
        world,
        &player_oid.to_string(),
        PunishmentAffect::Character,
        ptype,
    );
}

#[cfg(test)]
mod manor_calc_tests {
    use super::{calc_harvest_success, calc_sow_success};

    #[test]
    fn sow_success_is_level_scaled() {
        // Base 90%: rolls 0..89 succeed.
        assert!(calc_sow_success(10, false, 10, 10, 0));
        assert!(calc_sow_success(10, false, 10, 10, 89));
        assert!(!calc_sow_success(10, false, 10, 10, 90));
        assert!(calc_sow_success(10, true, 10, 10, 19));
        assert!(!calc_sow_success(10, true, 10, 10, 20));
        // The chance is floored at 1%: only roll 0 succeeds.
        assert!(calc_sow_success(10, false, 10, 40, 0));
        assert!(!calc_sow_success(10, false, 10, 40, 1));
    }

    #[test]
    fn harvest_success_is_floored_at_one_percent() {
        // Matched levels: any roll up to 98 succeeds.
        assert!(calc_harvest_success(10, 10, 98));
        // A large gap is clamped to 1%.
        assert!(calc_harvest_success(10, 90, 0));
        assert!(!calc_harvest_success(10, 90, 1));
    }
}
