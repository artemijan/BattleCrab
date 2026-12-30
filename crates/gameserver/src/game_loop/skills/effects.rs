//! Effect application — Java's `AbstractEffect` implementations.
//!
//! `apply_skill_effects` (the instant dispatch) lives here; its `match` routes
//! each effect to a family in `instant_families`, and the fattest arms are one
//! function apiece in the sibling [`instant`] module. The rest
//! is split by role and re-exported, so callers keep saying `effects::foo`:
//!
//! - `continuous` — `apply_continuous_effects`: buffs landing as an
//!   `ActiveBuff`, abnormal visuals, and restoring persisted buffs on login.
//! - `triggers` — the on-damage / on-magic / on-attack trigger-skill hooks.
//! - `control` — crowd control and its side effects: fear, mute, block-actions,
//!   fake death, confuse retargeting, overhit, plus `call_party`/`call_pc`.
//! - `support` — item grants and the magic-success roll.
//! - `gathering` — spoil, sweeper, sow, harvest, consume-body.
//! - `damage` — the damage arithmetic: shield/defence, attribute and trait
//!   modifiers, counter-attack, and `apply_skill_damage`.
//! - `ticks` — the damage-over-time beat and buff expiry.
//! - `traits` — attack/defence trait and skill-rate bookkeeping, the PvP/PvE
//!   bonus, MP cost and reuse time.
//!
//! These are not re-exported; callers name them by their module:
//!
//! - `rolls` — the skill-power multipliers, skill evasion, skill mastery and
//!   the magic crit.
//! - `charges` — Force charges and their ten-minute decay.
//! - `shots` — which shots a cast uses, and uncharging/recharging them.
//! - `escape` — where the `Escape` effect sends the player.

use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::components::stats::{StatModifiers, Vitals};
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
    broadcast_social_action, get_momentum, grant_and_notify, magic_success_input,
    random_damage_multiplier_of, roll_magic_failure,
};
pub(crate) use ticks::{
    FinishType, buff_message_rows, expire_active_buffs, expire_buffs_where, handle_buff_expire,
    handle_buff_finish, handle_buff_finish_of, handle_dam_over_time_tick, handle_get_momentum_tick,
    notify_buff_list_change, schedule_get_momentum, stop_effects_on_death,
};
#[cfg(test)]
pub(crate) use traits::pvp_pve_bonus_for_test;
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

/// Snapshot the target's buff list through `f` (`None` filters an entry out),
/// collecting up front so the caller's loop can take `&mut World` — the
/// borrow-splitting idiom the dispel/expiry family shares. A missing `Buffs`
/// component is an empty snapshot.
pub(crate) fn buffs_snapshot<T>(
    world: &World,
    object_id: i32,
    f: impl FnMut(&ActiveBuff) -> Option<T>,
) -> Vec<T> {
    world
        .objects
        .get_component::<Buffs>(&object_id)
        .map(|buffs| buffs.0.iter().filter_map(f).collect())
        .unwrap_or_default()
}

/// The effects whose Java handler gates on `Formulas.calcSkillEvasion` in its
/// `calcSuccess` — i.e. the damage-dealing family. Kept as an explicit list
/// rather than "anything with a power" so adding a damage effect has to make a
/// deliberate choice about dodging.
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

/// The damage handlers whose `instant` opens on `if (effector.isAlikeDead())
/// return;` — dead or faking it, the caster lands nothing. Checked after
/// `calcSuccess` (the evasion roll), as Java runs it. The blows check it
/// inside [`instant::physical::blow`], past their own landing roll; `MagicalDamageMp`
/// and `MagicalAbnormalDispelDamage` inside theirs. `EnergyDamage`,
/// `MagicalDamageRange`, `Lethal` and `RealDamage` have no such line.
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

/// Java `CreatureStat.getMaxRecoverableHp()` / `getMaxRecoverableCp()` —
/// `getValue(MAX_RECOVERABLE_*, getMaxHp()/getMaxCp())`, the ceiling a **heal**
/// may restore to.
///
/// Identity is the full pool, so this only bites under Noblesse Harmony (1326)
/// / Symphony (1327), which grant it `PER −30` / `−40`: you can be healed back
/// to 70 % HP and 60 % CP and no further. Java uses it in every heal clamp, and
/// also as the cap on HP/MP *absorbed* by vampiric attacks.
/// Java's `if ((item != null) && (item.isPotion() || item.isElixir()))
/// effected.getStat().getValue(stat, 0)` — the `ADDITIONAL_POTION_*` bonus a
/// heal adds when its skill came from a potion or elixir, 0 otherwise.
/// `potion` is that test: [`World::skill_item_potion`] for an instant, the
/// buff's own flag for an over-time tick.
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

pub(crate) fn max_recoverable(
    world: &World,
    object_id: i32,
    stat: data::model::stats::Stat,
    base: f64,
) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&object_id)
        .map(|m| data::model::stat_finalize::finalize(m, stat, base))
        .unwrap_or(base)
}

/// Whether magic that drains `oid`'s life gives its caster no HP: Earth Skin's
/// `BLOCK_LIFE_DRAIN` (not Java's).
pub(crate) fn blocks_life_drain(world: &World, oid: i32) -> bool {
    super::abnormal::flags_of(world, oid) & data::model::skill::effect_flag::BLOCK_LIFE_DRAIN != 0
}

/// Java `Skill.applyEffects(caster, target, …)`: the instant effects, then
/// the continuous ones (the buff and what follows it landing).
pub(crate) fn apply_skill_effects(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    // `applyEffects`' first gate: a `ResistSkill` on the effected drops the
    // whole application.
    if is_ignoring_skill_effects(world, target_oid, skill.id, skill.level) {
        return;
    }
    apply_instant_effects(world, caster_oid, target_oid, skill);
    apply_continuous_half(world, caster_oid, target_oid, skill);
}

/// `applyEffectScope(…, instant = true, addContinuousEffects = false)`: only
/// the skill's instant effects (damage, heal, dispel, teleport, …). The
/// reflection branch of `activateSkill` runs this half alone on the target.
pub(crate) fn apply_instant_effects(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    let ctx = cast_ctx(world, caster_oid, target_oid, skill);
    for effect in &skill.effects {
        // `Formulas.calcSkillEvasion`, which Java calls from the `calcSuccess`
        // of every *damage* effect handler (Backstab, DeathLink, EnergyAttack,
        // FatalBlow, HpDrain, MagicalAttack, PhysicalAttack, …) rather than
        // once per skill. Checking it per damage effect here keeps that shape:
        // a skill carrying a nuke *and* a debuff can have its nuke dodged
        // while the debuff still rolls its own landing chance (G34 S4).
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
                instant_families::instant_damage(world, &ctx, skill, effect)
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
                instant_families::instant_vitals(world, &ctx, skill, effect)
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
                instant_families::instant_summon(world, &ctx, skill, effect)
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
                instant_families::instant_control(world, &ctx, skill, effect)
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
                instant_families::instant_movement(world, &ctx, skill, effect)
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
                instant_families::instant_skill_call(world, &ctx, skill, effect)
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
                instant_families::instant_grant(world, &ctx, skill, effect)
            }
            SkillEffect::OpenDoor { .. }
            | SkillEffect::OpenChest
            | SkillEffect::Spoil
            | SkillEffect::Sweeper
            | SkillEffect::Plunder
            | SkillEffect::Sow
            | SkillEffect::Harvesting
            | SkillEffect::ConsumeBody => {
                instant_families::instant_gathering(world, &ctx, skill, effect)
            }
            SkillEffect::FlipBlock
            | SkillEffect::CreateHeadquarter { .. }
            | SkillEffect::TakeCastleStart
            | SkillEffect::TakeCastle { .. }
            | SkillEffect::TakeFort
            | SkillEffect::TakeFortStart => {
                instant_families::instant_siege(world, &ctx, skill, effect)
            }
            SkillEffect::NightStatModify { .. }
            | SkillEffect::SkillEvasion { .. }
            | SkillEffect::TransferDamageToPlayer
            | SkillEffect::Relax { .. }
            | SkillEffect::ChameleonRest { .. } => {
                instant_families::instant_on_start(world, &ctx, skill, effect)
            }
            // `Distrust` works in `onStart`/`onExit`, on the buff apply and
            // expire paths; `AirBind` in `continuousInstant`.
            SkillEffect::Distrust | SkillEffect::AirBind => {}
            // `PolearmSingleTarget` is a pure stat toggle: `onStart` sets
            // `PHYSICAL_POLEARM_TARGET_SINGLE` as a **fixed** 1 and `onExit`
            // removes it. Both halves ride the buff lifecycle in
            // `apply_continuous_effects`, so the instant pass does nothing.
            SkillEffect::PolearmSingleTarget => {}
            // Listeners, found on the bearer when the damage comes.
            SkillEffect::AbsorbDamage { .. }
            | SkillEffect::CheatDeath { .. }
            | SkillEffect::BlockSkill { .. }
            | SkillEffect::ResistSkill { .. }
            | SkillEffect::TriggerSkillByHpPercent { .. }
            | SkillEffect::EnableCloak
            | SkillEffect::IgnoreDeath
            | SkillEffect::BlockLifeDrain
            | SkillEffect::CrystalGradeModify { .. } => {}
            // `onStart`/`onExit` (the skill lock) and the periodic ticks —
            // handled where the buff lands, ticks and expires.
            SkillEffect::DisableSkill { .. }
            | SkillEffect::SkillTurningOverTime { .. }
            | SkillEffect::Disarmor { .. }
            | SkillEffect::Compelling
            | SkillEffect::ReplaceSkillBySkill { .. }
            // `AddSkillBySkill` is a passive pump (`skills::added`).
            | SkillEffect::AddSkillBySkill { .. }
            // Buff-lifecycle hooks (`skills::limits`).
            | SkillEffect::TrackLimitedSkill
            | SkillEffect::LimitSkill => {}
            SkillEffect::Faceoff | SkillEffect::CheapShot | SkillEffect::DuelistFury => {}
            // `ReduceDropPenalty` is a pure stat grant (`pump`), merged when
            // the buff lands. `ResurrectionSpecial` does nothing while it is
            // *up*: its whole mechanic is `onExit`, which death fires — see
            // `handle_buff_expire`.
            SkillEffect::ReduceDropPenalty { .. } | SkillEffect::ResurrectionSpecial { .. } => {}
            // `Betray.onStart`, run once the debuff has landed
            // (`control::start_effects`).
            SkillEffect::Betray => {}
            // `ImmobilePetBuff.onStart` — root the effected summon. The root
            // itself is the `IMMOBILIZED` flag the landed buff carries, so
            // there is nothing to do at instant time.
            //
            // Java's `effector == effected || owner == effector` gate is
            // satisfied by construction here: Servitor Empowerment (1299) is
            // `targetType SUMMON`, which resolves to the caster's *own*
            // servitor, so there is no way to aim it at somebody else's pet.
            //
            // SKIP(census): the whole dist carries this effect on exactly one
            // skill — 1299, `SUMMON`/`SINGLE`. There is no wider carrier to
            // re-check, so porting the gate would guard a case no data can
            // produce.
            SkillEffect::ImmobilePetBuff => {}
            // Flags, or nothing at all; see each variant.
            SkillEffect::AttackBehind
            | SkillEffect::HpCpHealCritical
            | SkillEffect::ProtectDeathPenalty
            | SkillEffect::RemoveEquipPenalty
            | SkillEffect::DetectHiddenObjects
            | SkillEffect::ChangeFishingMastery => {}
            // Listeners, found on the bearer when the event comes.
            SkillEffect::TriggerSkillByDeathBlow { .. } | SkillEffect::GiveItemByExp { .. } => {}
            SkillEffect::CreateItem { .. } | SkillEffect::CreateCommonItem { .. } => {}
            // `DamOverTime`'s magic-crit burst is **not** an instant effect:
            // Java puts it in `onStart`, which only runs once the effect is
            // added to the effect list — i.e. only if the debuff landed. It is
            // applied after `apply_continuous_effects` reports that, below.
            SkillEffect::DamOverTime { .. } => {}
            SkillEffect::DamOverTimePercent { .. } | SkillEffect::MagicalDamageOverTime { .. } => {}
            // Started and ended with its buff (`continuous`, `ticks`).
            SkillEffect::Hide | SkillEffect::Disarm => {}
            // `Grow` is a continuous-only pair of hooks (onStart/onExit);
            // both live on the buff apply/expire path, so the instant
            // dispatch has nothing to do for it.
            SkillEffect::Grow => {}
            // Pumped from the owner's buff by each summon's recompute
            // (`servitor::ability_change_pump`).
            SkillEffect::ServitorShare { .. } => {}
            // The bot-report punishments (`BotReportTable.handleReport` casts
            // these on the reported character): each is an `onStart`, run
            // once the buff has landed (`control::start_effects`); the
            // matching `onExit` lives in `handle_buff_expire_inner`.
            // `Flag.onStart` (`updatePvPFlag(1)`) is one of them too.
            SkillEffect::BlockChat
            | SkillEffect::BlockParty
            | SkillEffect::BlockAction { .. }
            | SkillEffect::PvpFlag => {}
            SkillEffect::StatModifier(_) => {} // collected below
            // Run by `apply_continuous_effects` once the buff has raised the max.
            SkillEffect::MaxVitalHeal { .. } => {}
            // Blessing of Protection: no instant action — it lands purely as
            // the timed `PK_PROTECT` abnormal handled by the buff path below
            // (kept off the empty-`buff_effects` bail via `has_protection`);
            // the immunity itself is `pvp::protection_blessing_blocks`, run
            // by both intention paths.
            // Purely state-flag effects: nothing happens at application time
            // beyond the buff landing — the mechanic is the abnormal flag the
            // buff carries, read by the action gates (`game_loop::skills::abnormal`).
            SkillEffect::BlockActions { .. }
            | SkillEffect::Root
            | SkillEffect::BlockAbnormalSlot { .. }
            // Pure state-flag CC: nothing happens on application beyond the
            // buff landing; the gates read the flag (`game_loop::skills::abnormal`).
            | SkillEffect::Mute
            | SkillEffect::PhysicalMute
            | SkillEffect::DebuffBlock
            | SkillEffect::BlockControl
            // Stealth: the whole mechanic is the `SILENT_MOVE` flag the aggro
            // scan reads (`npc_ai::notices_target`).
            | SkillEffect::SilentMove
            // `Lucky` (194): nothing to do at application time — Java's
            // handler is empty and `isLucky()` reads the buff's presence.
            | SkillEffect::Lucky
            // `Crystallize` (248, a passive): `UserInfo` reads it off the
            // known skill, so a cast has nothing to do.
            | SkillEffect::Crystallize { .. }
            // G34 S3 — flag-only effects, all the same shape as `SilentMove`:
            // nothing happens at application time, the gate reads the flag off
            // the landed buff. `AbnormalShield` has no gate at all, in Java
            // either (see `effect_flag::ABNORMAL_SHIELD`).
            | SkillEffect::BuffBlock
            | SkillEffect::PhysicalShieldAngleAll
            | SkillEffect::Passive
            | SkillEffect::Untargetable
            | SkillEffect::DisableTargeting
            | SkillEffect::PhysicalDamageMute
            | SkillEffect::BlockResurrection
            | SkillEffect::BlockEscape
            | SkillEffect::AbnormalShield { .. }
            // `BlockMove`: the whole mechanic is the `IMMOBILIZED` flag the
            // movement gate reads.
            | SkillEffect::BlockMove
            // `ReflectSkill` is a `pump` — a passive stat contribution folded
            // into `StatModifiers` below, nothing to do at application time.
            | SkillEffect::ReflectSkill { .. }
            // The trigger shapes do nothing when the *carrying* skill is
            // applied: the damage events (`fire_damage_dealt_triggers`,
            // `fire_damage_received_triggers`) and the cast path
            // (`fire_magic_type_triggers`) find them on the bearer's live
            // buffs and passives.
            | SkillEffect::TriggerSkillByDamageDealt { .. }
            | SkillEffect::TriggerSkillByDamageReceived { .. }
            | SkillEffect::TriggerSkillByMagicType { .. }
            | SkillEffect::TriggerSkillBySkill { .. }
            | SkillEffect::TriggerSkillBySkillDamage { .. }
            | SkillEffect::TriggerSkillByKill { .. }
            | SkillEffect::TriggerSkillByAvoid { .. }
            // Noblesse Blessing: nothing at application time either — the death
            // path reads its `NOBLESS_BLESSING` flag off the landed buff.
            | SkillEffect::NoblesseBless
            // DamageBlock: nothing at application time either — the damage
            // choke point (`game_loop::combat::is_hp_blocked`) reads the
            // `HP_BLOCK` flag off the landed buff.
            | SkillEffect::DamageBlock { .. } => {}
            // `FakeDeath.onStart` and `Fear.onStart` (the first shove) run
            // once the buff has landed (`control::start_effects`); a resisted
            // or blocked fear moves nobody. The repeats come off the tick
            // chain (`handle_dam_over_time_tick`).
            SkillEffect::FakeDeath { .. } | SkillEffect::Fear { .. } => {}
            // `TargetMe.onStart`, run once the debuff has landed
            // (`control::start_effects`): a resisted taunt locks nobody.
            SkillEffect::TargetMe => {}
            // Periodic effects do nothing on application; their work happens on
            // the tick chain armed by `schedule_dam_over_time` (`GetMomentum`:
            // `schedule_get_momentum`).
            SkillEffect::GetMomentum { .. } => {}
            // `SoulEating`'s listener is read off the skill book by
            // `souls::on_exp_gained`; its `maxSouls` pump is a sibling stat.
            SkillEffect::SoulEating { .. } => {}
            SkillEffect::HealOverTime { .. }
            | SkillEffect::ManaDamOverTime { .. }
            | SkillEffect::ManaHealOverTime { .. }
            | SkillEffect::RecoverVitalityInPeaceZone { .. }
            | SkillEffect::MpConsumePerLevel { .. }
            | SkillEffect::CallSkillOnActionTime { .. }
            | SkillEffect::Synergy { .. } => {}
            // `Transformation.onStart` / `ChangeBody.onStart`: run once the
            // buff has landed (`control::start_effects`), so a resisted
            // `ChangeBody` curse transforms nobody.
            SkillEffect::Transform { .. } | SkillEffect::ChangeBody { .. } => {}
            SkillEffect::ProtectionBlessing => {}
            // DefenceTrait (Mental Shield / Resist Shock), VampiricAttack
            // (Vampiric Rage), and AttackTrait ("Detect <Category> Weakness"):
            // no instant action. `DefenceTrait`'s resistances are merged when
            // the *buff* lands (`apply_continuous_effects`), not here — this is
            // the instant pass; `VampiricAttack` rides the ordinary stat
            // pipeline (`stat_modifier_effects`) and is read back by the melee
            // damage path; `AttackTrait`'s accumulator is read by
            // `calc_attack_trait_bonus` on every swing and physical skill.
            SkillEffect::DefenceTrait { .. }
            | SkillEffect::VampiricAttack { .. }
            | SkillEffect::AttackTrait { .. } => {}
            // `MagicMpCost`/`Reuse` have no *instant* action: their rates are
            // merged when the buff lands (`apply_continuous_effects`) and
            // unmerged at expiry, exactly like `DefenceTrait`. `DamageShield`
            // is a plain additive stat grant, read off the target when it takes
            // a hit.
            SkillEffect::MagicMpCost { .. }
            | SkillEffect::Reuse { .. }
            | SkillEffect::DamageShield { .. }
            | SkillEffect::SphericBarrier { .. } => {}
        }
    }
}

/// The per-cast state every instant effect shares ([`instant::CastCtx`]):
/// which of `Heal`'s caster arms the effector answers to, and the shots it
/// has charged. Resolved once, before the effect walk.
fn cast_ctx(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> instant::CastCtx {
    // Spiritshots (magic skills only, `useSpiritShot() == _magic == 1`): read
    // the charged flag for the damage/heal bonus. Nothing is spent here: Java
    // uncharges once per cast, at the tail of `Skill.activateSkill`
    // ([`uncharge_cast_shot`]), so every target of an AoE gets the bonus.
    //
    // `Heal.instant` asks three questions of its caster in order —
    // `isPlayer() && isMageClass()`, `isSummon()`, `isNpc()` — and its arms
    // differ in both the mAtk multiplier and the static bonus, so the choice is
    // resolved once here. `MAGE_GROUP` is `ClassId.isMage()` exactly for every
    // id this chronicle can reach: the two sets differ only at ids ≥ 143
    // (Ertheia and the awakened classes), which no character here holds.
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
        // A **summon** charges Beast Spiritshots from its owner, the magic
        // counterpart of the soulshot path — the Blessed one as
        // `BLESSED_SPIRITSHOTS`. A monster's own spiritshot
        // (`Npc.rechargeShots`) is the plain charge.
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
            .map(|p| {
                (
                    p.is_charged_shot(data::model::ShotType::Spiritshots),
                    p.is_charged_shot(data::model::ShotType::BlessedSpiritshots),
                )
            })
            .unwrap_or((false, false))
    };
    // `Stat.SHOTS_BONUS`, read once per cast: `calcMagicDam`, `calcManaDam`
    // and `Heal` each fold it into their own spiritshot multiplier.
    let shots_bonus = crate::game_loop::combat::shots_bonus_of(world, caster_oid);

    // Soulshots: the physical-attack handlers read `skill.useSoulShot() &&
    // effector.isChargedShot(SOULSHOTS)`, the summon's Beast Soulshot charge
    // included. Spent once per cast by [`uncharge_cast_shot`]. No item in
    // this datapack uses the `BlessedSoulShots` handler, so there is no
    // blessed-soulshot charge to read.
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

/// The continuous half of `applyEffects`: the buff lands (or is resisted),
/// then the damage-over-time crit burst and the servitor share that follow a
/// landed one. The reflection branch runs this half alone on the caster.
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

/// Java `Skill.applyEffects`' **buff-sharing** branch: a continuous, non-debuff
/// buff that lands on a player is re-applied to each of their servitors.
///
/// The guard is Java's, clause for clause: `_isSharedWithSummon && effected
/// .isPlayer() && effected.hasServitors() && !isTransformation() &&
/// ((addContinuousEffects && isContinuous() && !_isDebuff) || _isRecoveryHerb)`.
/// `addContinuousEffects` is the caller's `apply_continuous_effects` return —
/// sharing only follows a buff that actually landed, so a resisted one is not
/// shared either. The servitor gets `applyEffects(effector, s,
/// _isRecoveryHerb, 0)`: a recovery herb's whole skill, instant heal
/// included; any other buff's continuous part only, rolled afresh.
///
/// **A pet is not a servitor here.** Java reads `getServitors()`, and `_pet` is
/// a separate field, so a wolf/hatchling receives nothing — only skill-summoned
/// servitors do. This port carries `ServitorOf` on pets too (they share the
/// owner/follow/AI relationship), which makes `servitors_of` — the `SummonRef
/// .servitors` link, pet excluded — the correct query rather than a component
/// scan that would sweep the pet in.
///
/// The recursion terminates: the servitor is an NPC, so the re-applied cast
/// fails this function's `isPlayer()` clause and shares no further.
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
    // Java `isTransformation()` — a transform is not shared onto the summon.
    if skill.abnormal_type == "TRANSFORM" || skill.abnormal_type == "CHANGEBODY" {
        return;
    }
    // `effected.isPlayer()`: only a buff landing on a *player* shares onward.
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        return;
    }
    // `effected.getServitors().values().forEach(s -> applyEffects(effector, s, …))`.
    for servitor in crate::game_loop::servitor::servitors_of(world, target_oid) {
        if skill.is_recovery_herb {
            apply_skill_effects(world, caster_oid, servitor, skill);
        } else if !is_ignoring_skill_effects(world, servitor, skill.id, skill.level) {
            apply_continuous_effects(world, caster_oid, servitor, skill, None);
        }
    }
}

/// `DamOverTime.onStart` — a magic (non-toggle) DoT bursts for `power * 10` on
/// a magic-crit ("Tests show that 10 times HP DOT is taken during magic
/// critical"), clamped to leave the target alive unless `canKill`. Each
/// `DamOverTime` rolls its own crit, and the burst is a plain
/// `reduceCurrentHp(…, isDOT, critical)`: no `doAttack` (rear damage,
/// counter, reflect, absorbs) and no overhit.
///
/// **Only on a debuff that landed.** `onStart` is driven by
/// `EffectList.add(info)`, which `Skill.applyEffects` reaches only when
/// `addContinuousEffects` — i.e. `calcEffectSuccess` — was true. Java carries
/// an inline note that `M.Crit can occur even if this skill is resisted` at that
/// very spot, but that is aspirational: the shipped code does not burst on a
/// resist, and neither does this.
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
                .map(|v| v.cur_hp)
                .unwrap_or(0.0);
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

/// Java's `BlockChat`/`BlockParty`/`BlockAction` `onStart`: a punishment with
/// expiration `0` — "forever" — because the *buff* is the timer, under the
/// handler's own reason text. The matching `onExit` in
/// `handle_buff_expire_inner` stops it.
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

/// The `onExit` twin.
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
        // A well-matched sow (seed lvl 10, mob lvl 10, player lvl 10): base 90%.
        // roll 0 succeeds, roll 89 succeeds, roll 90 fails.
        assert!(calc_sow_success(10, false, 10, 10, 0));
        assert!(calc_sow_success(10, false, 10, 10, 89));
        assert!(!calc_sow_success(10, false, 10, 10, 90));
        // The alternative seed's base is only 20%.
        assert!(calc_sow_success(10, true, 10, 10, 19));
        assert!(!calc_sow_success(10, true, 10, 10, 20));
        // A big mismatch is floored at 1% (Java's floor discards its result):
        // a mob 20 levels over the seed's band still takes on roll 0 only.
        assert!(calc_sow_success(10, false, 10, 40, 0));
        assert!(!calc_sow_success(10, false, 10, 40, 1));
    }

    #[test]
    fn harvest_success_is_floored_at_one_percent() {
        // Matched levels: 100% (any roll 0..98 succeeds).
        assert!(calc_harvest_success(10, 10, 98));
        // A large gap is clamped to 1%: roll 0 still succeeds.
        assert!(calc_harvest_success(10, 90, 0));
        assert!(!calc_harvest_success(10, 90, 1));
    }
}
