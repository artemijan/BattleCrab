//! Magical damage: `calcMagicDam` with its multiplier tail, and the
//! `MagicalAttack*` effect family, soul attacks, `MagicalAttackMp` and `DeathLink`.

use super::CastCtx;
use crate::game_loop::helpers;
use crate::game_loop::skills::effects;
use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets::{SmParam, sm_ids};

/// Java `Formulas.calcMagicDam` together with the multiplier tail every
/// magical-damage handler here applies to its result:
///
/// - `attributeMod` — the skill's element against the target's resistance
///   (Volcano's FIRE 20 vs the target's fire resistance);
/// - the trait bonus;
/// - `damage *= getValue(Stat.MAGICAL_SKILL_POWER, 1)`, which lives *inside*
///   Java's `calcMagicDam`, so every caller gets it — HpDrain included, even
///   though its own handler never mentions the stat;
/// - the PvP/PvE bonus;
/// - on a crit, `calcCritDamageAdd`'s magic pair, and then the `max(1, …)`
///   floor Salvation returns.
///
/// `m_def` is a parameter rather than read from the target here because
/// [`magical_attack_range`] folds a successful shield block into it first.
///
/// `is_drain` only picks the wording of the caster-side failure message (Java
/// checks `skill.hasEffectType(HP_DRAIN)`), but that message rides along with
/// the failure roll, which is the one impure step in this function — hence the
/// `&mut World`, and hence the flag living here rather than at the call site.
pub(super) fn magic_damage(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    m_def: f64,
    is_drain: bool,
    mcrit: bool,
) -> f64 {
    let m_atk = effects::caster_m_atk(world, ctx.caster_oid);
    magic_damage_with(world, ctx, skill, m_atk, power, m_def, is_drain, mcrit)
}

/// `MagicalDamageOverTime.onActionTime`'s `calcMagicDam(effector, effected,
/// skill, mAtk, power, mDef, false, false, false)` — "In retail spiritshots
/// change nothing", and a tick never crits. The failure roll is Java's too,
/// made on every tick.
pub(crate) fn magical_dot_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
) -> f64 {
    let ctx = CastCtx {
        caster_oid,
        target_oid,
        can_crit: false,
        ss: false,
        sps: false,
        bss: false,
        shots_bonus: 1.0,
        // Read only by `Heal`.
        heal_caster: formulas::heal::HealCaster::Npc,
    };
    let m_def = effects::target_m_def(world, target_oid);
    magic_damage(world, &ctx, skill, power, m_def, false, false)
}

/// [`magic_damage`] with the caster's mAtk supplied — `MagicalSoulDamage`
/// scales it by its souls before handing it to `calcMagicDam`.
#[allow(clippy::too_many_arguments)]
fn magic_damage_with(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    m_atk: f64,
    power: f64,
    m_def: f64,
    is_drain: bool,
    mcrit: bool,
) -> f64 {
    let CastCtx {
        caster_oid,
        target_oid,
        sps,
        bss,
        shots_bonus,
        ..
    } = *ctx;
    let failure = effects::roll_magic_failure(world, caster_oid, target_oid, skill, is_drain);
    let damage = formulas::magic::calc_magic_dam(
        m_atk,
        m_def,
        // `power + SKILL_POWER_ADD`.
        power + effects::rolls::skill_power_add(world, caster_oid),
        mcrit,
        crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, true),
        formulas::magic::spiritshot_bonus(sps, bss, shots_bonus),
        failure,
        // `randomMod` — Java multiplies a nuke by the caster's own random
        // damage spread exactly as it does a swing. Every class template
        // declares `baseRndDam = 10`, so the same cast lands anywhere in
        // ±10 %; without it a mage's damage was identical every time.
        effects::random_damage_multiplier_of(world, caster_oid),
    ) * effects::attribute_mod(world, caster_oid, target_oid, skill)
        * effects::skill_trait_mod(world, caster_oid, target_oid, skill, false)
        * effects::rolls::skill_power_mul(world, caster_oid, true)
        * effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
    let crit_add = if mcrit {
        crate::game_loop::combat::crit_damage_add_skill(world, caster_oid, target_oid, true)
    } else {
        0.0
    };
    formulas::magic::finish_magic_dam(damage, crit_add)
}

/// The `apply_skill_damage` tail all four [`magic_damage`] callers share: a
/// magic hit crediting the handler's magic-crit roll and carrying the
/// skill's over-hit flag and id.
pub(super) fn apply_magic_hit(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    damage: f64,
    mcrit: bool,
) {
    effects::apply_skill_damage(
        world,
        ctx.caster_oid,
        ctx.target_oid,
        effects::SkillHit {
            damage,
            crit: mcrit,
            is_magic: true,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

/// `getEffectList().getDebuffCount() > 0`. Passives live in Java's separate
/// `_passives` list and are never counted.
pub(crate) fn has_debuff(world: &World, oid: i32) -> bool {
    world.objects.get_component::<Buffs>(&oid).is_some_and(|b| {
        b.0.iter().any(|e| {
            !e.passive
                && world
                    .data
                    .skill_data
                    .get(e.skill_id, e.skill_level)
                    .is_some_and(|s| s.is_debuff_type())
        })
    })
}

/// `MagicalDamage.instant` — `calcMagicDam`, then `debuffModifier` against a
/// target carrying any debuff and `raceModifier` against one of `races`.
pub(in crate::game_loop::skills) fn magical_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    debuff_modifier: f64,
    races: &[data::enums::Race],
    race_modifier: f64,
) {
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    if has_debuff(world, ctx.target_oid) {
        damage *= debuff_modifier;
    }
    if crate::game_loop::skills::conditions::state::race_of(world, ctx.target_oid)
        .is_some_and(|r| races.contains(&r))
    {
        damage *= race_modifier;
    }
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// `MagicalDamageByAbnormalSlot.instant` past its abnormal gate: the bare
/// `calcMagicDam`, without `MagicalDamage`'s debuff and race terms.
pub(in crate::game_loop::skills) fn magical_attack_by_abnormal_slot(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// `MagicalAbnormalDispelDamage.instant`: nothing unless the caster stands
/// and the target loses an `abnormal_type` effect to it; then the bare
/// `calcMagicDam`.
pub(in crate::game_loop::skills) fn magical_abnormal_dispel_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    abnormal_type: &str,
) {
    if crate::game_loop::helpers::is_alike_dead(world, ctx.caster_oid) || abnormal_type == "NONE" {
        return;
    }
    let stripped = effects::expire_buffs_where(world, ctx.target_oid, |_, b| {
        !b.passive && b.abnormal_type == abnormal_type
    });
    if stripped == 0 {
        return;
    }
    magical_attack_by_abnormal_slot(world, ctx, skill, power);
}

/// `MagicalDamageByAbnormal.instant`: the bare `calcMagicDam`, then
/// `× (buffCount · 0.3 + 1.3) / 4` over the target's good buffs — Java's
/// `getBuffCount()` counts the `BUFF` buff type only (no trigger, dance,
/// toggle, debuff or passive), less `_hiddenBuffs`: every entry an herb or
/// an irreplaceable buff has parked, whatever its type.
pub(in crate::game_loop::skills) fn magical_attack_by_abnormal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    use data::model::skill::target::OperateType;
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    let buff_count = world
        .objects
        .get_component::<Buffs>(&ctx.target_oid)
        .map_or(0, |b| {
            b.0.iter()
                .filter(|e| !e.passive)
                .filter(|e| {
                    world
                        .data
                        .skill_data
                        .get(e.skill_id, e.skill_level)
                        .is_some_and(|s| {
                            !s.is_triggered_skill
                                && !s.is_dance()
                                && s.operate_type != OperateType::Toggle
                                && !s.is_debuff
                        })
                })
                .count() as i64
                - b.0.iter().filter(|e| !e.passive && !e.in_use).count() as i64
        });
    damage *= ((buff_count as f64 * 0.3) + 1.3) / 4.0;
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// The souls `PhysicalSoulDamage`/`MagicalSoulDamage` spend:
/// `min(getMaxSoulConsumeCount(), getCharges())` out of the caster's
/// **charges** pool. `None` — the effect lands nothing — for a non-player
/// caster (Java returns, or for the magic one dereferences a null player)
/// and when `decreaseCharges` refuses, which reports the skill unusable.
pub(in crate::game_loop::skills) fn spend_soul_charges(
    world: &mut World,
    caster_oid: i32,
    skill: &Skill,
) -> Option<i32> {
    let charges = world
        .objects
        .get_component::<data::model::Player>(&caster_oid)?
        .charges;
    let souls = skill.soul_max_consume_count.min(charges);
    if !effects::charges::decrease_charges(world, caster_oid, souls) {
        helpers::send_sm_to_player(
            world,
            caster_oid,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[skill.name_param()],
        );
        return None;
    }
    Some(souls)
}

/// `MagicalSoulDamage.instant` — `calcMagicDam` with mAtk scaled by
/// `1 + souls·0.022`.
pub(in crate::game_loop::skills) fn magical_soul_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let Some(souls) = spend_soul_charges(world, ctx.caster_oid, skill) else {
        return;
    };
    let m_atk = effects::caster_m_atk(world, ctx.caster_oid) * (1.0 + souls as f64 * 0.022);
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage_with(world, ctx, skill, m_atk, power, m_def, false, mcrit);
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// `MagicalAttackRange.instant` — `magical_attack`'s core with Java's shield
/// term in front: `calcShldUse` on the target; a successful block adds
/// `shldDef · shieldDefPercent / 100` to mDef, a perfect block caps the hit
/// at 1 (Java's `mDef = -1` skips the damage calc, leaving `damage = 1`).
pub(in crate::game_loop::skills) fn magical_attack_range(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    shield_def_percent: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // The shield roll, angle-gated exactly like the melee path (Aegis makes
    // every angle a front angle), with its message.
    let (target_shield_def, _, _, _) = crate::game_loop::combat::shield_stats(world, target_oid);
    let shield = crate::game_loop::combat::roll_shield_use(world, caster_oid, target_oid);
    // Java rolls the crit after the shield, a perfect block included.
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = if shield == formulas::physical::SHIELD_PERFECT {
        1.0
    } else {
        let mut m_def = effects::target_m_def(world, target_oid);
        if shield == formulas::physical::SHIELD_SUCCEED {
            m_def += (target_shield_def * shield_def_percent) / 100.0;
        }
        magic_damage(world, ctx, skill, power, m_def, false, mcrit)
    };
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

pub(in crate::game_loop::skills) fn magical_attack_mp(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    critical: bool,
    critical_limit: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        sps,
        bss,
        shots_bonus,
        ..
    } = *ctx;
    // `calcSuccess`: `isMpBlocked()` refuses outright, and so does a
    // Duelist's Fury target to a player without it.
    if crate::game_loop::skills::abnormal::is_mp_blocked(world, target_oid)
        || crate::game_loop::skills::abnormal::duelist_fury_shields(world, caster_oid, target_oid)
    {
        return;
    }
    let m_atk = effects::caster_m_atk(world, caster_oid);
    let m_def = effects::target_m_def(world, target_oid);
    // `calcMagicAffected`: a debuff is refused before any roll by an
    // `AbnormalShield` block (spending it) or `DEBUFF_BLOCK`; otherwise
    // `defence` is the target's mDef only for an *active bad* skill — all
    // four of these are.
    let shielded = skill.is_debuff
        && (effects::control::consume_abnormal_shield(world, target_oid)
            || crate::game_loop::skills::abnormal::is_debuff_blocked(world, target_oid));
    let defence = if skill.is_bad() { m_def } else { 0.0 };
    if shielded || !formulas::magic::calc_magic_affected(m_atk, defence, world.roll_gaussian()) {
        // Java messages both sides and bails.
        helpers::send_sm_bare_to_player(world, caster_oid, sm_ids::YOUR_ATTACK_HAS_FAILED);
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::C1_RESISTED_C2_S_DRAIN,
            &[
                SmParam::Text(effects::caster_display_name(world, target_oid)),
                SmParam::Text(effects::caster_display_name(world, caster_oid)),
            ],
        );
        return;
    }

    // `effector.isAlikeDead()` — `instant`'s first line, after `calcSuccess`.
    if helpers::is_alike_dead(world, caster_oid) {
        return;
    }
    // `calcShldUse` — a perfect block cuts the drain to 1.
    let (shield_def, _, _, _) = crate::game_loop::combat::shield_stats(world, target_oid);
    let shield = crate::game_loop::combat::roll_shield_use(world, caster_oid, target_oid);

    // Java: `mcrit = _critical && Formulas.calcCrit(skill.getMagicCriticalRate(), …)`.
    // All four skills are `<isMagic>1</isMagic>`, and `calcCrit`'s
    // magic branch **discards the rate it was passed** and reads
    // the caster's `MAGIC_CRITICAL_RATE` stat instead — so
    // `<magicCriticalRate>` is dead input here. Rolled after the shield, and
    // only when the effect's own `critical` flag is set.
    let drain_crit = critical && ctx.roll_mcrit(world, skill);
    let target_max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.max_mp as f64)
        .unwrap_or(0.0);
    // `attacker.isPlayer() && getActiveShappireJewel() != null`.
    let sapphire_bonus = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&caster_oid)
        .filter(|_| {
            world
                .objects
                .has_component::<data::model::Player>(&caster_oid)
        })
        .and_then(|inv| data::model::brooch_jewel::active_sapphire(inv))
        .map_or(0.0, |j| j.bonus);
    // A perfect block returns 1 before `calcManaDam` reaches its failure
    // roll and its crit line.
    let perfect = shield == formulas::physical::SHIELD_PERFECT;
    let damage = if perfect {
        1.0
    } else {
        let failure = effects::support::roll_mana_failure(world, caster_oid, target_oid, skill);
        formulas::magic::calc_mana_dam(
            m_atk,
            m_def
                + if shield == formulas::physical::SHIELD_SUCCEED {
                    shield_def
                } else {
                    0.0
                },
            target_max_mp,
            power,
            formulas::magic::mana_spiritshot_bonus(sps, bss, shots_bonus, sapphire_bonus),
            failure,
            drain_crit,
            critical_limit,
            // `calcGeneralTraitBonus(attacker, target, traitType, **false**)`
            // — mana drain is the one damage formula that does *not* ignore
            // the target's trait resistance.
            effects::calc_general_trait_bonus(
                world,
                caster_oid,
                target_oid,
                skill.trait_type,
                false,
            ),
            effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill)),
        )
    };

    // `mp = Math.min(effected.getCurrentMp(), damage)` — you cannot
    // drain more than is there, and the *reported* figure is the
    // clamped one.
    let drained = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        let drained = v.cur_mp.min(damage.max(0.0));
        if damage > 0.0 {
            v.cur_mp -= drained;
        }
        drained
    };
    // `effected.stopEffectsOnDamage()` once `damage > 0`, as a hit would.
    if damage > 0.0 {
        effects::stop_effects_on_damage(world, target_oid);
    }
    if drain_crit && !perfect {
        helpers::send_sm_bare_to_player(world, caster_oid, sm_ids::M_CRITICAL);
    }
    helpers::send_sm_to_player(
        world,
        target_oid,
        sm_ids::S2_S_MP_HAS_BEEN_DRAINED_BY_C1,
        &[
            SmParam::Text(effects::caster_display_name(world, caster_oid)),
            SmParam::Int(drained as i32),
        ],
    );
    helpers::send_sm_to_player(
        world,
        caster_oid,
        sm_ids::YOUR_OPPONENT_S_MP_WAS_REDUCED_BY_S1,
        &[SmParam::Int(drained as i32)],
    );
    effects::broadcast_vitals(world, target_oid);
}

pub(in crate::game_loop::skills) fn death_link(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let Some(v) = world.objects.get_component::<Vitals>(&caster_oid).copied() else {
        return;
    };
    if v.dead {
        return;
    }
    let scaled = power * (-((v.cur_hp * 2.0) / v.max_hp as f64) + 2.0);
    let m_def = effects::target_m_def(world, target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage(world, ctx, skill, scaled, m_def, false, mcrit);
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}
