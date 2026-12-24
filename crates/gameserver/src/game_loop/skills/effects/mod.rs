//! Effect application — Java's `AbstractEffect` implementations.
//!
//! `apply_skill_effects` (the instant dispatch) lives here; its fattest arms
//! are one function apiece in the sibling [`instant`] module. The rest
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

use crate::game_loop::helpers::client_for_player;
use crate::game_loop::space::position::maybe_position;
use crate::model::components::skills::Buffs;
use crate::model::components::stats::{BaseStats, CombatStats, StatModifiers, Vitals};
use crate::model::formulas;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::model::skill::Skill;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::World;

use super::instant;
use crate::game_loop::helpers::send_sm_to_player;
mod aggro;
mod continuous;
pub(crate) mod control;
mod creature;
pub(crate) mod damage;
mod dispel;
mod gathering;
pub(crate) mod icons;
pub(crate) mod souls;
pub(crate) mod summoning;
pub(crate) mod support;
mod ticks;
mod traits;
pub(crate) mod triggers;
pub(crate) mod vitals;

use crate::game_loop::admin::refresh_skill_list;
pub(crate) use aggro::{add_hate, delete_hate, delete_hate_of_me, randomize_hate, target_me};
pub(crate) use continuous::{
    apply_continuous_effects, refresh_abnormal_visuals, restore_persisted_buffs,
    set_collision_grown, stop_fake_death,
};
pub(crate) use control::{
    blink, bluff, break_fake_death_on_damage, casting_resists_abnormal, confuse_chance_passes,
    fear_action, knock_back, pull_back, random_bystander, retarget_onto, skill_turning,
    stop_effects_on_action, stop_effects_on_damage, try_break_real_target, try_break_stun,
};
#[cfg(test)]
pub(crate) use creature::creature_level_for_test;
pub(crate) use creature::{creature_level, creature_name};
pub(crate) use damage::{
    PhysicalSkill, SkillHit, apply_buff_to_npc, apply_skill_damage, attribute_mod,
    attribute_mod_no_skill, broadcast_target_buffs, broadcast_vitals, caster_m_atk,
    defence_after_shield, dot_interval_ticks, dot_tick_damage, has_any_abnormal, physical_attack,
    recompute_max_vitals, recompute_npc_buffed_stats, refresh_summon_info, schedule_dam_over_time,
    skill_trait_mod, skill_trait_mod_raw, target_m_def, target_p_def,
};
pub(crate) use dispel::{dispel_all, dispel_all_except, dispel_by_category, dispel_by_slot_myself};
pub(crate) use gathering::{
    apply_consume_body, apply_harvesting, apply_sow, apply_spoil, apply_sweeper, is_spoil_owner,
    sweep_fits,
};
#[cfg(test)]
pub(crate) use gathering::{calc_harvest_success, calc_sow_success};
pub(crate) use summoning::summon_npc;
pub(crate) use summoning::{call_party, call_pc, call_pc_player, teleport_to_target};
pub(crate) use support::send_sm;
pub(crate) use support::{
    broadcast_social_action, change_appearance, focus_max_momentum, focus_momentum, get_momentum,
    give_item, give_item_random, give_sp, give_xp, grant_and_notify, karma_count,
    magic_success_input, open_recipe_book, pk_count, random_damage_multiplier_of,
    reset_instance_entry, roll_magic_failure, send_system_message_to_clan, vitality_point_up,
};
pub(crate) use ticks::{
    FinishType, buff_message_rows, expire_active_buffs, expire_buffs_where, handle_buff_expire,
    handle_buff_finish, handle_dam_over_time_tick, handle_get_momentum_tick,
    notify_buff_list_change, schedule_get_momentum, stop_effects_on_death,
};
#[cfg(test)]
pub(crate) use traits::pvp_pve_bonus_for_test;
pub(crate) use traits::{
    buff_level, calc_attack_trait_bonus, calc_general_trait_bonus, calc_weakness_bonus,
    calc_weapon_trait_bonus, caster_display_name, level_mod_of, maybe_buff_level,
    merge_attack_traits, merge_defence_traits, merge_skill_rates, mp_consume_for,
    player_or_npc_level, pvp_pve_bonus, refresh_passive_skill_rates, remove_attack_traits,
    remove_defence_traits, remove_skill_rates, reuse_time_for, roll_physical_skill_crit,
};
pub(crate) use triggers::{
    absorb_damage, can_cheat_death, can_equip_cloak, cheat_death, fire_avoid_triggers,
    fire_damage_dealt_triggers, fire_damage_received_triggers, fire_hp_change_triggers,
    fire_kill_triggers, fire_magic_type_triggers, fire_option_attack_triggers,
    fire_option_cast_triggers, handle_call_skill_cast, is_cheap_shot, is_ignoring_skill_effects,
    skill_use_blocked, started_skills,
};
#[cfg(test)]
pub(crate) use vitals::recharge_level_penalty;
pub(crate) use vitals::{
    ManaHealKind, cp, hp_by_level, mana_heal, mp_restore, rebalance_party_hp, rebalance_summon_hp,
};

/// The `callSkill` → `activateSkill` → effect-handler chain for the effect
/// kinds ported so far. Continuous stat modifiers land as an `ActiveBuff` on
/// the target; `MagicalAttack`/`Heal` are instant.
/// Java's `damage *= getValue(Stat.PHYSICAL_SKILL_POWER, 1)` /
/// `MAGICAL_SKILL_POWER` — the last multiplier a skill's damage passes
/// through. The physical one is applied by every `PhysicalAttack`-family
/// *effect handler* rather than by the shared formula, and the magical one
/// inside `calcMagicDam`; both land at the same point in the arithmetic, so
/// they share this reader (G34 S4).
pub(crate) fn skill_power_mul(world: &World, caster_oid: i32, magic: bool) -> f64 {
    use crate::model::stats::Stat;
    let stat = if magic {
        Stat::MagicalSkillPower
    } else {
        Stat::PhysicalSkillPower
    };
    world
        .objects
        .get_component::<StatModifiers>(&caster_oid)
        .map(|m| {
            (1.0 + m.add.get(&stat).copied().unwrap_or(0.0))
                * m.mul.get(&stat).copied().unwrap_or(1.0)
        })
        .unwrap_or(1.0)
}

/// `getStat().getValue(Stat.SKILL_POWER_ADD, 0)` — flat power the damage
/// formulas add to a skill's own.
pub(crate) fn skill_power_add(world: &World, caster_oid: i32) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&caster_oid)
        .map_or(0.0, |m| {
            crate::model::stat_finalize::finalize(m, crate::model::stats::Stat::SkillPowerAdd, 0.0)
        })
}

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
/// inside [`instant::blow`], past their own landing roll; `MagicalDamageMp`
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

/// `Formulas.calcSkillEvasion` — a flat per-`magicType` dodge chance
/// (`Rnd.get(100) < getSkillEvasionTypeValue(skill.getMagicType())`), granted
/// by `SkillEvasion` (Ultimate Evasion 111, Evasion 446 — both bucket 0, the
/// physical-skill one). Both sides get a message, which is what makes a dodge
/// legible rather than a silent miss.
fn skill_evasion_dodges(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    let chance = world
        .objects
        .get_component::<StatModifiers>(&target_oid)
        .and_then(|m| m.skill_evasion.get(&skill.magic_type)?.last().copied())
        .unwrap_or(0.0);
    if chance <= 0.0 || (world.roll(100) as f64) >= chance {
        return false;
    }
    let (caster_name, target_name) = (
        creature_name(world, caster_oid),
        creature_name(world, target_oid),
    );
    send_sm_to_player(
        world,
        caster_oid,
        server_packets::sm_ids::C1_DODGED_THE_ATTACK,
        &[server_packets::SmParam::Text(target_name)],
    );
    send_sm_to_player(
        world,
        target_oid,
        server_packets::sm_ids::YOU_HAVE_DODGED_C1_S_ATTACK,
        &[server_packets::SmParam::Text(caster_name)],
    );
    true
}

/// `Formulas.calcSkillMastery` — the proc that collapses a skill's cooldown to
/// 100 ms (Skill Mastery 330 / 331, Focus Skill Mastery 334).
///
/// `Stat.SKILL_MASTERY` holds the **ordinal of the `BaseStat`** that drives the
/// chance, not a magnitude, and absent (`-1`) means no mastery. The chance is
/// that stat's bonus times `SKILL_MASTERY_RATE`; Java then multiplies by a
/// per-class `Config.SKILL_MASTERY_CHANCE_MULTIPLIERS` table that defaults to
/// `1f` and which this dist does not populate, so it is left out.
pub(crate) fn calc_skill_mastery(world: &mut World, caster_oid: i32) -> bool {
    use crate::model::stats::{BaseStat, Stat};
    let Some(mods) = world.objects.get_component::<StatModifiers>(&caster_oid) else {
        return false;
    };
    let Some(ordinal) = mods.add.get(&Stat::SkillMastery).copied() else {
        return false;
    };
    let rate = mods
        .mul
        .get(&Stat::SkillMasteryRate)
        .copied()
        .unwrap_or(1.0);
    // The stored value is *this* enum's discriminant (see `BaseStat::from_name`
    // — Java's ordinal ordering differs and must not be copied across).
    let Some(base_stat) = BaseStat::from_ordinal(ordinal as i32) else {
        return false;
    };
    let Some(base) = world
        .objects
        .get_component::<BaseStats>(&caster_oid)
        .map(|b| b.get(base_stat))
    else {
        return false;
    };
    let chance = world.data.stat_bonus.bonus(base_stat, base) * rate;
    // Java draws a **continuous** value, not a 0-99 integer:
    //
    // ```java
    // return ((Rnd.nextDouble() * 100.) < (chance * Config.SKILL_MASTERY_CHANCE_MULTIPLIERS[…]));
    // ```
    //
    // `roll(100) < chance` rounds every fractional chance *up* — a 30.2 %
    // mastery lands on 31 of 100 integers. The base-stat bonus table is full of
    // fractions (it is a per-point curve, not a per-point step), so almost every
    // real chance here has one.
    (world.roll_f64() * 100.0) < chance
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
    stat: crate::model::stats::Stat,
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
    stat: crate::model::stats::Stat,
    base: f64,
) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&object_id)
        .map(|m| crate::model::stat_finalize::finalize(m, stat, base))
        .unwrap_or(base)
}

/// Java's ten-minute Force decay: `restartChargeTask` (`restart`) on every
/// `setCharges` or partial spend, `stopChargeTask` when a spend empties the
/// pool, `ResetChargesTask` clearing it when the timer runs out.
///
/// Arming and the stale check both live here so the two halves cannot drift.
pub(crate) fn arm_charge_decay(world: &mut World, player_oid: i32, restart: bool) {
    /// `ThreadPool.schedule(new ResetChargesTask(this), 600000)`.
    const CHARGE_DECAY_TICKS: u64 = 6_000;

    let seq = world.next_decay_task_seq();
    let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&player_oid)
    else {
        return;
    };
    p.charges_seq = seq;
    // The bump alone is `stopChargeTask`: it invalidates the pending task and
    // arms nothing, so nothing fires.
    if !restart {
        return;
    }
    world.scheduler.schedule(
        world.tick + CHARGE_DECAY_TICKS,
        ScheduledTask::ResetCharges { player_oid, seq },
    );
}

/// `Player.decreaseCharges(count)`: refuses (`false`) when the pool holds
/// fewer than `count`, otherwise spends them, restarts or stops the decay
/// timer, and sends the `EtcStatusUpdate` — even for a count of 0.
pub(crate) fn decrease_charges(world: &mut World, player_oid: i32, count: i32) -> bool {
    let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&player_oid)
    else {
        return false;
    };
    if p.charges < count {
        return false;
    }
    p.charges -= count;
    let restart = p.charges != 0;
    arm_charge_decay(world, player_oid, restart);
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        crate::game_loop::helpers::send_etc_status_update(world, client_id, player_oid);
    }
    true
}

/// `ResetChargesTask.run` → `clearCharges`, unless a later change replaced it.
pub(crate) fn reset_charges(world: &mut World, player_oid: i32, seq: u64) {
    let stale = world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_none_or(|p| p.charges_seq != seq);
    if !stale {
        clear_charges(world, player_oid);
    }
}

/// `Player.clearCharges` — the pool and the `EtcStatusUpdate` that empties
/// the Force gauge on screen. Java leaves a pending `ResetChargesTask`
/// running, so the seq is not bumped.
pub(crate) fn clear_charges(world: &mut World, player_oid: i32) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&player_oid)
    {
        p.charges = 0;
    }
    if let Some(client_id) = client_for_player(world, player_oid) {
        crate::game_loop::helpers::send_etc_status_update(world, client_id, player_oid);
    }
}

/// `(effected != effector) && effected.isAffected(EffectFlag.FACEOFF)`: the
/// heals that refuse a gripped player someone else's healing.
fn faced_off(world: &World, caster_oid: i32, target_oid: i32) -> bool {
    caster_oid != target_oid
        && world
            .objects
            .has_component::<crate::model::Player>(&target_oid)
        && crate::game_loop::abnormal::flags_of(world, target_oid)
            & crate::model::skill::effect_flag::FACEOFF
            != 0
}

/// `Formulas.calcCrit` for a magic skill: one roll.
pub(super) fn roll_magic_crit(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    let m_crit_rate = world
        .objects
        .get_component::<CombatStats>(&caster_oid)
        .map(|c| c.m_crit_hit)
        .unwrap_or(0.0);
    let crit_roll = world.roll(1000);
    // `DEFENCE_MAGIC_CRITICAL_RATE`/`_ADD` are the **target's**, read only when
    // the skill has a negative effect.
    let (def_m_crit_rate, def_m_crit_add) =
        crate::game_loop::combat::defence_magic_crit_rate(world, target_oid);
    formulas::magic::calc_magic_crit(
        m_crit_rate,
        skill.is_bad(),
        def_m_crit_rate,
        def_m_crit_add,
        creature_level(world, caster_oid),
        creature_level(world, target_oid),
        world.data.combat_caps.max_m_crit_rate,
        crit_roll,
    )
}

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
    use crate::model::ShotType;

    let summon = crate::game_loop::combat::is_npc_oid(caster_oid);
    if skill.magic_type == 1 {
        if summon {
            crate::game_loop::servitor::uncharge_spiritshot(world, caster_oid);
        } else if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&caster_oid)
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
            .get_component_mut::<crate::model::Player>(&caster_oid)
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
        use crate::model::formulas::heal::HealCaster;
        match world
            .objects
            .get_component::<crate::model::Player>(&caster_oid)
        {
            Some(p) if world.data.categories.contains("MAGE_GROUP", p.class_id) => {
                HealCaster::PlayerMage
            }
            Some(_) => HealCaster::PlayerFighter,
            None if world
                .objects
                .get_component::<crate::model::components::summons::ServitorOf>(&caster_oid)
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
                .get_component::<crate::model::components::combat::ChargedShots>(&caster_oid)
                .is_some_and(|c| c.spiritshot),
            crate::game_loop::servitor::blessed_spiritshot_charged(world, caster_oid),
        )
    } else {
        world
            .objects
            .get_component::<crate::model::Player>(&caster_oid)
            .map(|p| {
                (
                    p.is_charged_shot(crate::model::ShotType::Spiritshots),
                    p.is_charged_shot(crate::model::ShotType::BlessedSpiritshots),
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
                .get_component::<crate::model::components::combat::ChargedShots>(&caster_oid)
                .is_some_and(|c| c.soulshot)
        } else {
            world
                .objects
                .get_component::<crate::model::Player>(&caster_oid)
                .is_some_and(|p| p.is_charged_shot(crate::model::ShotType::Soulshots))
        };

    let ctx = instant::CastCtx {
        caster_oid,
        target_oid,
        can_crit: true,
        ss,
        sps,
        bss,
        shots_bonus,
        heal_caster,
    };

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
            // Pet food. Java branches on the *effected*: a pet's own bar is
            // filled through `servitor::apply_food_skill` (which targets the
            // pet, so it never arrives here), while a **player** — necessarily
            // a mounted one, since that is the only player-side food bar —
            // tops up the mount's gauge, by the `wyvern` param on a wyvern and
            // `ride` on anything else.
            SkillEffect::Feed { ride, wyvern, .. } => {
                let mount_type = world
                    .objects
                    .get_component::<crate::model::Player>(&target_oid)
                    .map_or(0, |p| p.mount_type);
                if mount_type != 0 {
                    // `MountType.WYVERN` is ordinal 2 (see `mounts::Mount`).
                    let amount = if mount_type == 2 { *wyvern } else { *ride };
                    let current = world
                        .objects
                        .get_component::<crate::model::Player>(&target_oid)
                        .map_or(0, |p| p.mount_feed);
                    crate::game_loop::admin::mounts::set_current_feed(
                        world,
                        target_oid,
                        current + amount,
                    );
                }
            }
            SkillEffect::SummonAgathion { npc_id } => {
                crate::game_loop::skills::cubic::summon_agathion(world, target_oid, *npc_id);
            }
            SkillEffect::UnsummonAgathion => {
                crate::game_loop::skills::cubic::unsummon_agathion(world, caster_oid);
            }
            SkillEffect::SummonCubic { cubic_id, cubic_level } => {
                crate::game_loop::skills::cubic::summon_cubic(world, caster_oid, target_oid, *cubic_id, *cubic_level);
            }
            SkillEffect::SummonHallucination {
                npc_id,
                npc_count,
                despawn_ms,
            } => {
                crate::game_loop::npc::doppelganger::summon(
                    world,
                    caster_oid,
                    target_oid,
                    *npc_id,
                    *npc_count,
                    *despawn_ms,
                );
            }
            SkillEffect::SummonTrap { npc_id, despawn_ms } => {
                crate::game_loop::skills::trap::summon(world, target_oid, *npc_id, *despawn_ms);
            }
            SkillEffect::TrapDetect { power } => {
                crate::game_loop::skills::trap::detect(world, caster_oid, target_oid, *power);
            }
            SkillEffect::TrapRemove { power } => {
                crate::game_loop::skills::trap::remove(world, caster_oid, target_oid, *power);
            }
            SkillEffect::SummonNpc {
                npc_id,
                npc_count,
                despawn_delay,
                single_instance,
                summon_spawn,
            } => {
                summon_npc(
                    world,
                    target_oid,
                    skill,
                    *npc_id,
                    *npc_count,
                    *despawn_delay,
                    *single_instance,
                    *summon_spawn,
                );
            }
            SkillEffect::MagicalDamage { power, debuff_modifier, races, race_modifier } => {
                instant::magical_attack(world, &ctx, skill, *power, *debuff_modifier, races, *race_modifier)
            }
            SkillEffect::MagicalSoulDamage { power } => instant::magical_soul_attack(world, &ctx, skill, *power),
            SkillEffect::MagicalDamageByAbnormal { power } => {
                instant::magical_attack_by_abnormal(world, &ctx, skill, *power)
            }
            SkillEffect::MagicalDamageByAbnormalSlot { power, abnormals } => {
                if damage::has_any_abnormal(world, target_oid, abnormals) {
                    instant::magical_attack_by_abnormal_slot(world, &ctx, skill, *power);
                }
            }
            SkillEffect::ModifyVital { mode, hp, mp, cp } => {
                if !crate::game_loop::abnormal::duelist_fury_shields(world, caster_oid, target_oid) {
                    vitals::modify_vital(world, target_oid, *mode, *hp, *mp, *cp);
                }
            }
            SkillEffect::RealDamage { power, per } => {
                damage::real_damage(world, caster_oid, target_oid, skill, *power, *per);
            }
            SkillEffect::TriggerSkill { .. } => {
                triggers::trigger_skill(world, caster_oid, target_oid, skill, effect)
            }
            SkillEffect::MagicalDamageRange { power, shield_def_percent } => {
                instant::magical_attack_range(world, &ctx, skill, *power, *shield_def_percent)
            }
            // The MP-restore family (`ManaHeal`, `ManaHealByLevel`,
            // `ManaHealPercent`, `Mp`) — see `control::mana_heal`/`restore_mp`.
            SkillEffect::ManaHeal { .. } if faced_off(world, caster_oid, target_oid) => {}
            SkillEffect::ManaHeal { power } => {
                mana_heal(world, caster_oid, target_oid, skill, *power, ManaHealKind::Flat);
            }
            SkillEffect::ManaHealByLevel { .. } if faced_off(world, caster_oid, target_oid) => {}
            SkillEffect::ManaHealByLevel { power } => {
                mana_heal(world, caster_oid, target_oid, skill, *power, ManaHealKind::ByLevel);
            }
            SkillEffect::ManaHealPercent { power } => {
                mana_heal(world, caster_oid, target_oid, skill, *power, ManaHealKind::Percent);
            }
            SkillEffect::MpRestore { amount, percent } => {
                mp_restore(world, caster_oid, target_oid, *amount, *percent);
            }
            // `Resurrection.instant` → `Player.reviveRequest`: this does not
            // revive anyone. It *proposes* a revive and puts a `ConfirmDlg` on
            // the corpse's screen; the actual revive happens in the answer
            // handler (`death::handle_revive_answer`).
            SkillEffect::Resurrection { power, hp_percent, mp_percent, cp_percent } => {
                crate::game_loop::death::revive_request(
                    world,
                    caster_oid,
                    target_oid,
                    *power,
                    *hp_percent,
                    *mp_percent,
                    *cp_percent,
                    skill.id,
                    skill.affect_range,
                );
            }
            // `Summon.instant` — bring out a servitor. Java re-summons over any
            // existing one rather than stacking, which `summon_servitor`
            // handles.
            // `SummonPet.instant` — the collar is already parked on the player.
            // `UnsummonServitors.instant`: each of the effector's servitors
            // aborts its swing and cast, drops its effects and is unsummoned.
            // Despawning the entity ends all four at once.
            SkillEffect::UnsummonServitors => {
                for servitor in crate::game_loop::servitor::servitors_of(world, caster_oid) {
                    crate::game_loop::servitor::unsummon(world, servitor);
                }
            }
            SkillEffect::Ride { npc_id } => {
                // `if (!effected.isPlayer()) return; mount(_npcId, 0, false)`;
                // the mount type is `MountType.findByNpcId`, NONE for an id
                // in no mount category.
                if world
                    .objects
                    .has_component::<crate::model::Player>(&target_oid)
                {
                    let mount_type =
                        crate::game_loop::admin::mounts::mount_type_of(world, *npc_id).unwrap_or(0);
                    crate::game_loop::admin::mounts::mount(
                        world, target_oid, *npc_id, mount_type, false,
                    );
                }
            }
            SkillEffect::SummonPet => {
                crate::game_loop::servitor::summon_pet(world, target_oid);
            }
            SkillEffect::SummonMulti {
                npc_id,
                life_time,
                consume_item_id,
                consume_item_count,
                summon_points,
            } => {
                crate::game_loop::servitor::summon_multi(
                    world,
                    target_oid,
                    *npc_id,
                    skill.id,
                    *life_time,
                    (*consume_item_id, *consume_item_count),
                    *summon_points,
                );
            }
            SkillEffect::Summon { npc_id, life_time, consume_item_id, consume_item_count } => {
                crate::game_loop::servitor::summon_servitor(
                    world,
                    target_oid,
                    *npc_id,
                    skill.id,
                    *life_time,
                    *consume_item_id,
                    *consume_item_count,
                );
            }
            // `Confuse.instant` — the victim turns on a random bystander.
            //
            // Java sets the victim's target and `AI_INTENTION_ATTACK` directly.
            // The ported NPC AI derives its attack target fresh from
            // `AggroList::most_hated` each think tick (no cached "current
            // target" to override), so — exactly as `GetAgro` already does —
            // the faithful equivalent is making the chosen bystander's hate
            // dominant. A confused *player* just gets their target swapped;
            // Java's player-side gate lives behind the `CONFUSED` flag, which
            // is unreachable on this dist (see `effect_flag::CONFUSED`).
            SkillEffect::Confuse { chance } => {
                if !confuse_chance_passes(world, caster_oid, target_oid, skill, *chance) {
                    continue;
                }
                let Some(victim) = random_bystander(world, target_oid, caster_oid, false) else { continue };
                retarget_onto(world, target_oid, victim);
            }
            SkillEffect::RandomizeHate { chance } => {
                randomize_hate(world, caster_oid, target_oid, skill, *chance);
            }
            // `Distrust` works in `onStart`/`onExit`, on the buff apply and
            // expire paths; `AirBind` in `continuousInstant`.
            SkillEffect::Distrust | SkillEffect::AirBind => {}
            // `KnockBack.instant` — the plain push, behind `calcSuccess`'s
            // `Formulas.calcProbability(100, …)`. The knock-down form is not
            // instant: it fires from `apply_continuous_effects` when the
            // skill lands.
            SkillEffect::KnockBack { distance, knock_down, fly_type, timing } => {
                if !*knock_down && confuse_chance_passes(world, caster_oid, target_oid, skill, 100) {
                    knock_back(world, caster_oid, target_oid, *distance, false, *fly_type, *timing);
                }
            }
            // `PullBack.instant`, behind `calcProbability(100, …)`.
            SkillEffect::PullBack { fly_type, timing } => {
                if confuse_chance_passes(world, caster_oid, target_oid, skill, 100) {
                    pull_back(world, caster_oid, target_oid, *fly_type, *timing);
                }
            }
            SkillEffect::Blink { angle, range, fly_type, timing } => {
                blink(world, target_oid, *angle, *range, *fly_type, *timing);
            }
            // `MagicalAttackMp.instant()` — drain the target's **MP**, not HP.
            // Distinct from `MagicalAttack` in three ways: its own
            // `calcManaDam` formula (target max MP is a multiplier), a
            // per-skill `criticalLimit` cap on a crit, and its own
            // `calcSuccess` gate (`calcMagicAffected`).
            SkillEffect::MagicalDamageMp { power, critical, critical_limit } => instant::magical_attack_mp(world, &ctx, skill, *power, *critical, *critical_limit),
            SkillEffect::PhysicalDamage {
                power,
                p_atk_mod,
                p_def_mod,
                critical_chance,
                ignore_shield_defence,
                abnormals,
                abnormal_damage_mod,
                abnormal_power_mod,
                races,
                race_modifier,
            } => physical_attack(
                world,
                caster_oid,
                target_oid,
                skill,
                ss,
                *power,
                *p_atk_mod,
                *p_def_mod,
                *critical_chance,
                *ignore_shield_defence,
                PhysicalSkill::Damage {
                    abnormals,
                    abnormal_damage_mod: *abnormal_damage_mod,
                    abnormal_power_mod: *abnormal_power_mod,
                    races,
                    race_modifier: *race_modifier,
                },
            ),
            SkillEffect::PhysicalDamageHpLink { power, p_atk_mod, p_def_mod, critical_chance, ignore_shield_defence } => {
                physical_attack(
                    world,
                    caster_oid,
                    target_oid,
                    skill,
                    ss,
                    *power,
                    *p_atk_mod,
                    *p_def_mod,
                    *critical_chance,
                    *ignore_shield_defence,
                    PhysicalSkill::HpLink,
                )
            }
            // `PhysicalSoulDamage.instant` — player casters only; the souls
            // come out of the **charges** pool (`min(soulMaxConsumeCount,
            // getCharges())`), and a refused `decreaseCharges` reports the
            // skill unusable and lands nothing.
            // `_weaponBonus.get(effector.getAttackType())`: an unarmed
            // creature's attack type is its template's — FIST for a player,
            // the `<attack type>` for an NPC.
            SkillEffect::PhysicalDamageWeaponBonus {
                power,
                p_def_mod,
                critical_chance,
                ignore_shield_defence,
                weapon_bonus,
            } => {
                let attack_type = crate::game_loop::combat::ranged::attack_type(world, caster_oid);
                let bonus = weapon_bonus
                    .iter()
                    .find(|(w, _)| *w == attack_type)
                    .map_or(1.0, |&(_, b)| b);
                physical_attack(
                    world,
                    caster_oid,
                    target_oid,
                    skill,
                    ss,
                    *power,
                    1.0,
                    *p_def_mod,
                    *critical_chance,
                    *ignore_shield_defence,
                    PhysicalSkill::WeaponBonus { bonus },
                );
            }
            SkillEffect::PhysicalDamageSaveHp {
                power,
                critical_chance,
                ignore_shield_defence,
                save_hp,
            } => physical_attack(
                world,
                caster_oid,
                target_oid,
                skill,
                ss,
                *power,
                1.0,
                1.0,
                *critical_chance,
                *ignore_shield_defence,
                PhysicalSkill::SaveHp { save_hp: *save_hp },
            ),
            // `ClassChange.instant`: on a player, the switch runs 500 ms later
            // (`ThreadPool.schedule(…, 500)`).
            SkillEffect::ClassChange { index } => {
                if world.objects.has_component::<crate::model::Player>(&target_oid) {
                    world.scheduler.schedule(
                        world.tick + crate::scheduler::ms_to_ticks(500),
                        crate::scheduler::ScheduledTask::ClassChange {
                            object_id: target_oid,
                            index: *index,
                        },
                    );
                }
            }
            // `GiveFame.instant`: both sides players, the effected not alike
            // dead, and the fame goes to the **effector**. `setFame` clamps
            // to `0..=MaxPersonalFamePoints`. Java sends nothing, so the fame
            // scroll's gain stays off the character window until some other
            // `UserInfo`; fixed: the effector gets one.
            SkillEffect::GiveFame { fame } => {
                let is_player = |oid: i32| world.objects.has_component::<crate::model::Player>(&oid);
                if is_player(caster_oid)
                    && is_player(target_oid)
                    && !crate::game_loop::helpers::is_alike_dead(world, target_oid)
                {
                    crate::game_loop::siege::set_fame_clamped(world, caster_oid, |f| f + *fame);
                    crate::game_loop::character::player_info::send_user_info(world, caster_oid);
                }
            }
            SkillEffect::PhysicalSoulDamage { power, critical_chance, ignore_shield_defence } => {
                if let Some(souls) = instant::spend_soul_charges(world, caster_oid, skill) {
                    physical_attack(
                        world,
                        caster_oid,
                        target_oid,
                        skill,
                        ss,
                        *power,
                        1.0,
                        1.0,
                        *critical_chance,
                        *ignore_shield_defence,
                        PhysicalSkill::Soul { souls },
                    );
                }
            }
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
            SkillEffect::ConvertItem => crate::game_loop::items::convert_weapon(world, target_oid),
            SkillEffect::BlinkSwap => summoning::blink_swap(world, caster_oid, target_oid),
            SkillEffect::Faceoff | SkillEffect::CheapShot | SkillEffect::DuelistFury => {}
            SkillEffect::CallRandomSkill { skills } => {
                let (id, level) = skills[world.roll(skills.len() as i32) as usize];
                if let Some(called) = world.data.skill_data.get(id, level).cloned() {
                    crate::game_loop::skills::cast::trigger_cast(world, caster_oid, target_oid, called);
                }
            }
            SkillEffect::HairAccessorySet => {
                crate::game_loop::character::player_info::toggle_hair_accessory(
                    world, caster_oid, target_oid,
                );
            }
            SkillEffect::AbnormalTimeChange { slots, time, debuff } => {
                dispel::abnormal_time_change(world, target_oid, slots, *time, *debuff);
            }
            // `effector.getKnownSkill(_skillId)` → `triggerCast`. The known
            // skill is the enchanted instance when it is enchanted.
            SkillEffect::CallLearnedSkill { skill_id } => {
                let known = crate::game_loop::skills::cast::known_skill_level(world, caster_oid, *skill_id)
                    .and_then(|level| {
                        let sub = world
                            .objects
                            .get_component::<crate::model::components::skills::SkillEnchants>(&caster_oid)
                            .and_then(|e| e.0.get(skill_id).copied())
                            .unwrap_or(0);
                        world
                            .data
                            .skill_data
                            .get_enchanted(*skill_id, level, sub)
                            .or_else(|| world.data.skill_data.get(*skill_id, level))
                            .cloned()
                    });
                if let Some(known) = known {
                    crate::game_loop::skills::cast::trigger_cast(world, caster_oid, target_oid, known);
                }
            }
            SkillEffect::CallSkill {
                skill_id,
                skill_level,
                skill_level_scale_to,
                chance,
            } => triggers::call_skill(
                world,
                caster_oid,
                target_oid,
                skill,
                *skill_id,
                *skill_level,
                *skill_level_scale_to,
                *chance,
            ),
            // `NightStatModify` grants nothing at instant time; the buff's
            // stored modifiers are (re)written by `night_stats::refresh_one`,
            // which runs here so a cast made *at* night takes effect at once
            // rather than at the next dawn.
            SkillEffect::NightStatModify { .. } => {
                let night = crate::game_loop::upkeep::game_time::is_night_at(commons::util::now_millis());
                crate::game_loop::stats::night_stats::refresh_one(world, target_oid, night);
            }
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
            // `CallParty.instant` — Chant of Gate (1429). Every *other* party
            // member is pulled to the caster, each gated by CallPc's shared
            // `checkSummonTargetStatus`. Note there is no `ConfirmDlg` here:
            // unlike Summon Friend, Java teleports them outright.
            SkillEffect::CallParty => {
                call_party(world, caster_oid);
            }
            SkillEffect::Blow { power, chance_boost, critical_chance, backstab, abnormals, abnormal_power } => {
                // `FatalBlow`: `power += abnormalPower` against a target
                // carrying any of its abnormal types.
                let power = if has_any_abnormal(world, target_oid, abnormals) { *power + *abnormal_power } else { *power };
                instant::blow(world, &ctx, skill, power, *chance_boost, *critical_chance, *backstab)
            }
            SkillEffect::Lethal { full_lethal, half_lethal } => instant::lethal(world, &ctx, skill, *full_lethal, *half_lethal),
            SkillEffect::HpDrain { power, percentage } => instant::hp_drain(world, &ctx, skill, *power, *percentage),
            // `CpHealPercent.instant` — a share of the target's **max CP**,
            // clamped by `getMaxRecoverableCp()`. Java bails on a dead target,
            // a door and an HP-blocked one (the last is not a typo: the CP heal
            // reads `isHpBlocked`).
            // `OpenDoor.instant` — the lock-picking half of Unlock (27).
            SkillEffect::OpenDoor { chance, is_item } => instant::open_door(world, &ctx, skill, *chance, *is_item),
            // `OpenChest.instant` — the treasure-box half of Unlock (27), and a
            // *level* check rather than a chance roll: within 6 levels (5 above
            // 77) the box opens, otherwise it turns on you. Opening it kills the
            // chest with `setSpecialDrop()` + `setMustRewardExpSp(false)`, so it
            // rolls its own drop list and pays no exp.
            SkillEffect::OpenChest => instant::open_chest(world, &ctx),
            SkillEffect::Bluff { chance } => {
                bluff(world, caster_oid, target_oid, skill, *chance);
            }
            // `Unsummon.instant` — Erase (1395). `canStart` requires the
            // *effected* to be a summon, so the skill is aimed at the pet
            // rather than its owner, and the chance defaults to **-1**
            // ("always") rather than 100.
            SkillEffect::Unsummon { chance } => instant::unsummon(world, &ctx, skill, *chance),
            // `DeathLink.instant` — Curse Death Link (1159). The power scales
            // with how close the **caster** is to death:
            // `power × (2 − 2·curHp/maxHp)` — ×2 at 0 HP, ×0 at full, so
            // casting it healthy does literally nothing.
            SkillEffect::DeathLink { power } => instant::death_link(world, &ctx, skill, *power),
            SkillEffect::CpHealPercent { power } => instant::cp_heal_percent(world, &ctx, *power),
            SkillEffect::CpHeal { power } => instant::cp_heal(world, &ctx, *power),
            SkillEffect::HpByLevel { power } => hp_by_level(world, caster_oid, *power),
            SkillEffect::HpCpHeal { .. } if faced_off(world, caster_oid, target_oid) => {}
            SkillEffect::HpCpHeal { power } => instant::hp_cp_heal(world, &ctx, skill, *power),
            SkillEffect::TransferHate { chance } => {
                aggro::transfer_hate(world, caster_oid, target_oid, skill, *chance)
            }
            SkillEffect::Heal { .. } if faced_off(world, caster_oid, target_oid) => {}
            SkillEffect::Heal { power } => instant::heal(world, &ctx, skill, *power),
            SkillEffect::HealPercent { power } => instant::heal_percent(world, &ctx, skill, *power),
            SkillEffect::FocusMomentum { amount, max_charges } => {
                focus_momentum(world, target_oid, skill, *amount, *max_charges);
            }
            SkillEffect::FocusMaxMomentum => focus_max_momentum(world, target_oid),
            SkillEffect::FocusSouls { charge } => souls::focus_souls(world, target_oid, *charge),
            SkillEffect::EnergyDamage { power, critical_chance, p_def_mod, charge_consume, ignore_shield_defence } => instant::energy_attack(world, &ctx, skill, *power, *critical_chance, *p_def_mod, *charge_consume, *ignore_shield_defence),
            SkillEffect::GiveItem { item_id, item_count, item_enchant_level } => {
                give_item(world, target_oid, *item_id, *item_count, *item_enchant_level);
            }
            SkillEffect::GiveItemRandom { groups } => {
                give_item_random(world, target_oid, groups);
            }
            SkillEffect::GiveSp { sp } => give_sp(world, caster_oid, target_oid, *sp),
            SkillEffect::VitalityPointUp { value } => vitality_point_up(world, target_oid, *value),
            SkillEffect::RefuelAirship { value } => {
                crate::game_loop::space::clan_airships::refuel(world, caster_oid, *value);
            }
            SkillEffect::PkCount { amount } => pk_count(world, target_oid, *amount),
            SkillEffect::KarmaCount { amount, reset } => {
                karma_count(world, target_oid, *amount, *reset);
            }
            SkillEffect::GiveXp {
                xp,
                level,
                percentage,
            } => give_xp(world, caster_oid, target_oid, *xp, *level, *percentage),
            SkillEffect::ReuseSkillById { skill_id, amount } => {
                crate::game_loop::skills::cast::reuse_skill_by_id(
                    world, caster_oid, *skill_id, *amount,
                );
            }
            SkillEffect::ResetInstanceEntry { instance_ids } => {
                reset_instance_entry(world, caster_oid, instance_ids);
            }
            // The appearance potions: one field, then `broadcastUserInfo`.
            SkillEffect::ChangeAppearance { part, value } => {
                change_appearance(world, target_oid, *part, *value);
            }
            // `SendSystemMessageToClan.instant` — the whole clan hears it.
            SkillEffect::SendSystemMessageToClan { message_id } => {
                send_system_message_to_clan(world, target_oid, *message_id);
            }
            SkillEffect::Recovery => {
                if world.objects.has_component::<crate::model::Player>(&target_oid) {
                    crate::game_loop::combat::death::shilens_breath::decrease(world, target_oid);
                }
            }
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
            SkillEffect::TeleportToPlayer => summoning::teleport_to_player(world, caster_oid),
            SkillEffect::CallTargetParty => {
                summoning::call_target_party(world, caster_oid, target_oid);
            }
            SkillEffect::AddTeleportBookmarkSlot { amount } => {
                crate::game_loop::character::bookmarks::add_slots(world, target_oid, *amount);
            }
            SkillEffect::FlipBlock => {
                crate::game_loop::events::block_checker::flip(world, caster_oid, target_oid);
            }
            SkillEffect::AddPcCafePoints { amount } => {
                crate::game_loop::character::pc_cafe::add_points(world, target_oid, *amount);
            }
            SkillEffect::MagicalAbnormalDispelDamage { power, abnormal_type } => {
                instant::magical_abnormal_dispel_attack(world, &ctx, skill, *power, abnormal_type);
            }
            // `SetSkill.instant` — `addSkill(skill, true)`: granted and stored,
            // exactly as if it had been learned from a trainer.
            SkillEffect::SetSkill {
                skill_id,
                skill_level,
            } => {
                set_skill(world, target_oid, *skill_id, *skill_level);
            }
            SkillEffect::TeleportToNpc { npc_id, party } => {
                summoning::teleport_to_npc(world, caster_oid, target_oid, *npc_id, *party);
            }
            // `TeleportToTarget.instant` — the caster dashes behind the target.
            SkillEffect::TeleportToTarget => {
                teleport_to_target(world, caster_oid, target_oid);
            }
            SkillEffect::FlyAway { radius } => {
                control::fly_away(world, caster_oid, target_oid, *radius);
            }
            SkillEffect::TeleportToSummon { max_distance } => {
                summoning::teleport_to_summon(world, caster_oid, target_oid, *max_distance);
            }
            // `Escape.instant()` → `teleToLocation(TeleportWhereType)`. Players
            // only — nothing else carries the effect.
            SkillEffect::Escape { dest } => {
                if world
                    .objects
                    .has_component::<crate::model::Player>(&target_oid)
                    && crate::game_loop::events::may_teleport_away(world, target_oid)
                {
                    escape_to(world, target_oid, *dest);
                }
            }
            // `Teleport.instant` — `teleToLocation(loc, true, null)`: out of the
            // instance, the landing scattered by `MaxOffsetOnTeleport`. The
            // destination Scrolls of Escape; players only, since nothing else
            // carries the effect.
            SkillEffect::Teleport { x, y, z } => {
                if world
                    .objects
                    .has_component::<crate::model::Player>(&target_oid)
                    && crate::game_loop::events::may_teleport_away(world, target_oid)
                {
                    crate::game_loop::space::instances::teleport_out_scattered(
                        world, target_oid, *x, *y, *z,
                    );
                }
            }
            // `Hp.instant` — a raw HP change. Java's guards are dead / door /
            // `isHpBlocked` / **isRaid**, the last of which the `Heal` family
            // does not have; the gain is clamped to the recoverable headroom
            // (`MAX_RECOVERABLE_HP`, so a Noblesse Harmony aura caps it), and a
            // `PER` amount is a share of **max** HP.
            //
            // Java also folds in `ADDITIONAL_POTION_HP` when the effect came
            // from a potion or elixir item; no skill on this dist grants that
            // stat, so the term is 1:1 with 0 and is not modelled.
            SkillEffect::Hp { amount, percent } => {
                instant::hp(world, &ctx, skill, *amount, *percent)
            }
            SkillEffect::CallPc { item_id, item_count } => {
                call_pc_player(world, caster_oid, target_oid, *item_id, *item_count);
                call_pc(world, caster_oid, target_oid, skill);
            }
            SkillEffect::GiveRecommendation { amount } => {
                crate::game_loop::character::reco::apply_give_recommendation(world, caster_oid, target_oid, *amount);
            }
            SkillEffect::CreateHeadquarter { advanced } => {
                // `HeadquarterCreate.instant`: the effector (an attacker clan
                // leader) plants the HQ flag. All the siege/leader/attacker/
                // flag-cap checks live in the engine (mirrors the effect body +
                // `BuildCampSkillCondition`).
                crate::game_loop::siege::place_siege_flag(world, caster_oid, *advanced);
            }
            SkillEffect::TakeCastleStart => crate::game_loop::siege::doors::announce_engraving_start(
                world,
                caster_oid,
                target_oid,
                skill.id,
                skill.level,
            ),
            SkillEffect::TakeCastle { side } => {
                crate::game_loop::siege::engrave(world, caster_oid, target_oid, *side);
            }
            SkillEffect::TakeFort => {
                crate::game_loop::fort::flags::display(world, caster_oid);
            }
            SkillEffect::TakeFortStart => {
                crate::game_loop::fort::flags::announce_display(world, caster_oid);
            }
            SkillEffect::OpenRecipeBook { dwarven } => {
                open_recipe_book(world, caster_oid, *dwarven);
            }
            SkillEffect::Spoil => {
                apply_spoil(world, caster_oid, target_oid, skill);
            }
            SkillEffect::Sweeper => {
                apply_sweeper(world, caster_oid, target_oid);
            }
            SkillEffect::Plunder => {
                gathering::apply_plunder(world, caster_oid, target_oid, skill);
            }
            SkillEffect::Sow => {
                apply_sow(world, caster_oid, target_oid);
            }
            SkillEffect::Harvesting => {
                apply_harvesting(world, caster_oid, target_oid);
            }
            SkillEffect::ConsumeBody => {
                apply_consume_body(world, caster_oid, target_oid);
            }
            // `DamOverTime`'s magic-crit burst is **not** an instant effect:
            // Java puts it in `onStart`, which only runs once the effect is
            // added to the effect list — i.e. only if the debuff landed. It is
            // applied after `apply_continuous_effects` reports that, below.
            SkillEffect::DamOverTime { .. } => {}
            SkillEffect::DamOverTimePercent { .. } | SkillEffect::MagicalDamageOverTime { .. } => {}
            SkillEffect::DispelBySlotMyself { dispel } => {
                dispel_by_slot_myself(world, target_oid, dispel);
            }
            SkillEffect::DispelAll => dispel_all(world, target_oid),
            SkillEffect::Detection => control::detection(world, caster_oid, target_oid),
            // Started and ended with its buff (`continuous`, `ticks`).
            SkillEffect::Hide | SkillEffect::Disarm => {}
            // `Grow` is a continuous-only pair of hooks (onStart/onExit);
            // both live on the buff apply/expire path, so the instant
            // dispatch has nothing to do for it.
            SkillEffect::Grow => {}
            // Pumped from the owner's buff by each summon's recompute
            // (`servitor::ability_change_pump`).
            SkillEffect::ServitorShare { .. } => {}
            SkillEffect::DispelBySlot { dispel } => instant::dispel_by_slot(world, &ctx, skill, dispel),
            SkillEffect::DispelBySlotProbability { dispel, rate } => instant::dispel_by_slot_probability(world, &ctx, skill, dispel, *rate),
            SkillEffect::DispelByCategory { slot, rate, max } => {
                dispel_by_category(world, target_oid, skill, slot, *rate, *max);
            }
            SkillEffect::StealAbnormal { slot, rate, max } => {
                dispel::steal_abnormal(world, caster_oid, target_oid, skill, slot, *rate, *max);
            }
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
            // buff carries, read by the action gates (`game_loop::abnormal`).
            SkillEffect::BlockActions { .. }
            | SkillEffect::Root
            | SkillEffect::BlockAbnormalSlot { .. }
            // Pure state-flag CC: nothing happens on application beyond the
            // buff landing; the gates read the flag (`game_loop::abnormal`).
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
            // `TargetCancel.instant` — roll `chance`, then drop the victim's
            // target and abort whatever they were doing (Java also sets the AI
            // to IDLE; the ported AI reaches the same state once the intent is
            // cleared).
            SkillEffect::TargetCancel { chance } => instant::target_cancel(world, &ctx, skill, *chance),
            // `SkillEvasion.onStart` — `addSkillEvasionTypeValue(magicType,
            // amount)`. A per-bucket dodge chance, merged onto the *effected*
            // and unmerged by `handle_buff_expire`.
            SkillEffect::SkillEvasion { magic_type, amount } => {
                // A plain `if let … get_component_mut` would **silently
                // no-op** on a target that has no `StatModifiers` yet — NPCs
                // do not all carry one ([[l2r-conditional-writes-fail-open]]).
                // Insert-then-merge instead.
                let mut mods = world
                    .objects
                    .get_component::<StatModifiers>(&target_oid)
                    .cloned()
                    .unwrap_or_default();
                mods.skill_evasion
                    .entry(*magic_type)
                    .or_default()
                    .push(*amount);
                world.objects.add_components(&target_oid, mods);
            }
            SkillEffect::SkillTurning {
                chance,
                static_chance,
            } => {
                skill_turning(world, caster_oid, target_oid, skill, *chance, *static_chance);
            }
            // `TargetMe.onStart`, run once the debuff has landed
            // (`control::start_effects`): a resisted taunt locks nobody.
            SkillEffect::TargetMe => {}
            // `TransferDamageToPlayer.onStart`: a playable under a player's
            // buff starts sending its share to that player.
            SkillEffect::TransferDamageToPlayer => {
                if crate::game_loop::helpers::is_playable(world, target_oid)
                    && world
                        .objects
                        .has_component::<crate::model::Player>(&caster_oid)
                {
                    world.objects.add_components(
                        &target_oid,
                        crate::model::components::combat::TransferDamageTo(caster_oid),
                    );
                }
            }
            SkillEffect::TargetMeProbability { chance } => {
                target_me(world, caster_oid, target_oid, skill, Some(*chance));
            }
            SkillEffect::GetAgro => aggro::get_agro(world, caster_oid, target_oid),
            SkillEffect::AddHate { power } => add_hate(world, caster_oid, target_oid, *power),
            SkillEffect::DeleteHate { chance } => {
                delete_hate(world, caster_oid, target_oid, skill, *chance)
            }
            SkillEffect::DeleteHateOfMe { chance } => {
                delete_hate_of_me(world, caster_oid, target_oid, skill, *chance);
            }
            SkillEffect::DeleteTopAgro { chance } => {
                aggro::delete_top_agro(world, caster_oid, target_oid, skill, *chance);
            }
            // Periodic effects do nothing on application; their work happens on
            // the tick chain armed by `schedule_dam_over_time` (`GetMomentum`:
            // `schedule_get_momentum`).
            SkillEffect::GetMomentum { .. } => {}
            // `SoulEating`'s listener is read off the skill book by
            // `souls::on_exp_gained`; its `maxSouls` pump is a sibling stat.
            SkillEffect::SoulEating { .. } => {}
            SkillEffect::HealOverTime { .. } | SkillEffect::ManaDamOverTime { .. } | SkillEffect::ManaHealOverTime { .. } | SkillEffect::RecoverVitalityInPeaceZone { .. } | SkillEffect::MpConsumePerLevel { .. } | SkillEffect::CallSkillOnActionTime { .. } | SkillEffect::Synergy { .. } => {}
            // `Relax.onStart` — the toggle seats its holder. Java calls
            // `sitDown(false)`: the un-toggleable form, so the player cannot
            // stand straight back up while the effect is running.
            // `Relax.onStart` / `ChameleonRest.onStart` — both sit the holder
            // down. (Java's NPC branch sets `AI_INTENTION_REST`; no NPC on this
            // dist carries either skill, so there is nothing to route there.)
            SkillEffect::Relax { .. } | SkillEffect::ChameleonRest { .. } => {
                if world.objects.has_component::<crate::model::Player>(&target_oid)
                    && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
                {
                    crate::game_loop::character::sit_stand::sit_down(world, target_oid);
                }
            }
            // `RebalanceHP.instant` — Balance Life (1043). Pool the HP of every
            // living party member (and their pets/servitors) inside the skill's
            // affect range, take the party's average HP *percentage*, and set
            // everyone to it. A redistribution, not a heal: the total is
            // unchanged, so it robs the healthy to save the dying.
            SkillEffect::RebalanceHp => {
                rebalance_party_hp(world, caster_oid, skill);
            }
            SkillEffect::RebalanceHpSummon => {
                rebalance_summon_hp(world, caster_oid, skill);
            }
            // `SacrificeSummon`: `canStart` wants a summon as the effected;
            // then each of the effector's servitors drops its swing, cast and
            // effects and dies by its own hand, and the effector is told.
            SkillEffect::SacrificeSummon => {
                if crate::game_loop::servitor::owner_of(world, target_oid).is_none() {
                    continue;
                }
                for servitor in crate::game_loop::servitor::servitors_of(world, caster_oid) {
                    crate::game_loop::npc::npc_do_die(world, servitor, servitor);
                }
                crate::game_loop::helpers::send_sm_bare_to_player(
                    world,
                    caster_oid,
                    crate::network::server_packets::sm_ids::YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE,
                );
            }
            SkillEffect::Cp { amount, percent } => cp(world, caster_oid, target_oid, *amount, *percent),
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
/// `SetSkill.instant` — `effected.getActingPlayer().addSkill(skill, true)`.
///
/// Java's `addSkill(skill, store = true)` writes the skill to the character and
/// persists it; the *client* only learns about it on the next `sendSkillList()`,
/// which Java leaves to whatever ran the effect. This port sends it here
/// instead of relying on a caller to remember, because the alternative is a
/// skill that is real server-side but invisible in the window until relog.
fn set_skill(world: &mut World, player_oid: i32, skill_id: i32, skill_level: i32) {
    // `SkillData.getSkill(id, level) == null` returns: no book entry for a
    // skill that does not exist (id 0, the parser's default, included).
    if world.data.skill_data.get(skill_id, skill_level).is_none() {
        return;
    }
    let Some(book) = world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&player_oid)
    else {
        // Not a player — Java's `if (!effected.isPlayer()) return`.
        return;
    };
    // Java's `addSkill` replaces by id, so a lower-level grant would *downgrade*
    // a skill the player already has further. Nothing on this dist can hit that
    // (the Ancient Books each gate on `OpSkill` for the preceding level), and
    // the guard is cheap insurance against a re-read book undoing progress.
    if book
        .0
        .get(&skill_id)
        .is_some_and(|&have| have >= skill_level)
    {
        return;
    }
    book.0.insert(skill_id, skill_level);
    // A granted passive has to start contributing now, not at the next login.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
    refresh_skill_list(world, player_oid);
}

/// `MapRegionManager.getTeleToLocation(player, where)` for the destinations
/// [`SkillEffect::Escape`] can name.
///
/// The structure is Java's, and the important part of it is that the residence
/// branches **fall through**: `getTeleToLocation` only returns early when it
/// resolves a residence, so a Scroll of Escape: Castle used by a clanless
/// player is not a wasted scroll — it is a town escape. Only the *blessed*
/// scrolls refuse, and they refuse in their `OpHome` condition before the
/// effect ever runs.
fn escape_to(world: &mut World, player_oid: i32, dest: crate::model::skill::effects::EscapeDest) {
    use crate::model::skill::effects::EscapeDest;

    // `(clan != null) && !isFlyingMounted() && !isFlying()`: a flier skips
    // every residence branch and lands in town.
    let flying = world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_some_and(|p| p.is_flying());
    if let Some((x, y, z)) = match dest {
        _ if flying => None,
        EscapeDest::Town => None,
        EscapeDest::ClanHall => clan_hall_escape(world, player_oid),
        EscapeDest::Castle => crate::game_loop::death::castle_restart(world, player_oid),
        EscapeDest::Fortress => crate::game_loop::death::fort_restart(world, player_oid),
    } {
        // `teleToLocation(_escapeType, null)` → `teleToLocation(loc, true,
        // null)`: out of the instance too, the landing scattered.
        crate::game_loop::space::instances::teleport_out_scattered(world, player_oid, x, y, z);
        return;
    }

    // `TeleportWhereType.TOWN`: the enclosing map region's respawn, a random
    // point when `RandomRespawnInTownEnabled`.
    // The position check is `teleport_to_town`'s too, but bailing here keeps a
    // positionless caster from consuming a roll off the world RNG.
    if maybe_position(world, player_oid).is_none() {
        return;
    }
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll(64) as usize
    } else {
        0
    };
    crate::game_loop::death::teleport_to_town(world, player_oid, pick);
}

/// `ClanHallData.getClanHallByClan(clan).getOwnerLocation()` — the hall's
/// `<ownerRestartPoint>`. `None` (→ town) when the player has no clan or the
/// clan holds no hall.
fn clan_hall_escape(world: &World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = world
        .objects
        .get_component::<crate::model::Player>(&player_oid)?
        .clan_id;
    if clan_id == 0 {
        return None;
    }
    world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.owner_restart)
}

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
        .has_component::<crate::model::Player>(&target_oid)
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
    if skill.operate_type == crate::model::skill::target::OperateType::Toggle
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
