//! The instant (one-shot) skill effects — Java's `AbstractEffect.instant()`
//! implementations, one function per [`crate::model::skill::effects::SkillEffect`] variant.
//!
//! These were the fat arms of [`super::effects::apply_skill_effects`]'s match.
//! They are pure extractions: each body is its original arm verbatim, with the
//! loop's `continue` (skip to the next effect) rewritten as `return`, which is
//! equivalent because the match was the last statement in the effect loop.

use super::effects;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::is_chest;
use crate::game_loop::{helpers, npc};
use crate::model::components::skills::Buffs;
use crate::model::components::stats::{CombatStats, Vitals};
use crate::model::formulas;
use crate::model::skill::Skill;
use crate::network::server_packets;
use crate::world::World;

use crate::network::server_packets::{SmParam, sm_ids};

/// The per-cast state the instant effects share, computed once by
/// `apply_skill_effects` before it walks the effect list.
#[derive(Clone, Copy)]
pub(super) struct CastCtx {
    pub caster_oid: i32,
    pub target_oid: i32,
    /// Whether this application may magic-crit at all: true for a cast,
    /// false for a damage-over-time tick ("a tick never crits"). The roll
    /// itself is [`CastCtx::roll_mcrit`], taken where each handler takes it.
    pub can_crit: bool,
    /// Soulshot charged (physical/thrown skills).
    pub ss: bool,
    /// Spiritshot / blessed spiritshot charged (magic skills).
    pub sps: bool,
    pub bss: bool,
    /// The caster's `Stat.SHOTS_BONUS` (`ShotsBonusFinalizer`) — each formula
    /// folds it into its own spiritshot multiplier.
    pub shots_bonus: f64,
    /// Which of `Heal.instant`'s three caster arms the effector answers to —
    /// `isPlayer() && isMageClass()`, `isSummon()` or `isNpc()`.
    pub heal_caster: formulas::heal::HealCaster,
}

impl CastCtx {
    /// `Formulas.calcCrit(skill.getMagicCriticalRate(), effector, effected,
    /// skill)` — rolled inside each damage/heal handler at the point Java
    /// rolls it, so a skill with no such effect takes no roll. A magic skill
    /// (`isMagic()`) takes the magic branch; any other takes the physical
    /// skill-crit branch with `magicCriticalRate` as the base rate.
    pub(super) fn roll_mcrit(&self, world: &mut World, skill: &Skill) -> bool {
        if !self.can_crit {
            return false;
        }
        if skill.magic_type == 1 {
            effects::roll_magic_crit(world, self.caster_oid, self.target_oid, skill)
        } else {
            effects::roll_physical_skill_crit(world, self.caster_oid, skill.magic_critical_rate)
        }
    }
}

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
fn magic_damage(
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
        power + effects::skill_power_add(world, caster_oid),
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
        * effects::skill_power_mul(world, caster_oid, true)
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
fn apply_magic_hit(world: &mut World, ctx: &CastCtx, skill: &Skill, damage: f64, mcrit: bool) {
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
pub(super) fn magical_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    debuff_modifier: f64,
    races: &[crate::enums::Race],
    race_modifier: f64,
) {
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false, mcrit);
    if has_debuff(world, ctx.target_oid) {
        damage *= debuff_modifier;
    }
    if crate::game_loop::skills::conditions::race_of(world, ctx.target_oid)
        .is_some_and(|r| races.contains(&r))
    {
        damage *= race_modifier;
    }
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

/// `MagicalDamageByAbnormalSlot.instant` past its abnormal gate: the bare
/// `calcMagicDam`, without `MagicalDamage`'s debuff and race terms.
pub(super) fn magical_attack_by_abnormal_slot(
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
pub(super) fn magical_abnormal_dispel_attack(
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
pub(super) fn magical_attack_by_abnormal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    use crate::model::skill::target::OperateType;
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
pub(super) fn spend_soul_charges(world: &mut World, caster_oid: i32, skill: &Skill) -> Option<i32> {
    let charges = world
        .objects
        .get_component::<crate::model::Player>(&caster_oid)?
        .charges;
    let souls = skill.soul_max_consume_count.min(charges);
    if !effects::decrease_charges(world, caster_oid, souls) {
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
pub(super) fn magical_soul_attack(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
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
pub(super) fn magical_attack_range(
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

pub(super) fn magical_attack_mp(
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
    if crate::game_loop::abnormal::is_mp_blocked(world, target_oid)
        || crate::game_loop::abnormal::duelist_fury_shields(world, caster_oid, target_oid)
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
            || crate::game_loop::abnormal::is_debuff_blocked(world, target_oid));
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
        .get_component::<crate::model::inventory::Inventory>(&caster_oid)
        .filter(|_| {
            world
                .objects
                .has_component::<crate::model::Player>(&caster_oid)
        })
        .and_then(|inv| crate::model::brooch_jewel::active_sapphire(inv))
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

pub(super) fn blow(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    chance_boost: f64,
    critical_chance: Option<f64>,
    backstab: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    use crate::model::components::space::Position as PosComp;
    // Attacker position relative to the target's facing (for the
    // land roll's positional bonus, the blow's back/side damage
    // bonus, and Backstab's flank requirement).
    let (Some(a), Some(t)) = (
        world.objects.get_component::<PosComp>(&caster_oid).copied(),
        world.objects.get_component::<PosComp>(&target_oid).copied(),
    ) else {
        return;
    };
    let position = crate::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading);

    // Backstab must land from outside the target's front arc
    // (`!isInFrontOf`). A front Backstab silently fails, like Java's
    // `calcSuccess == false` — no `doAttack`, no message.
    if backstab && position == crate::model::movement::Position::Front {
        return;
    }

    let (p_atk, random_dmg, blow_rate_mod) = {
        let cs = world.objects.get_component::<CombatStats>(&caster_oid);
        let p_atk = cs.map(|c| c.p_atk).unwrap_or(0.0);
        let random_dmg = cs.map(|c| c.random_dmg).unwrap_or(0);
        // `Stat.BLOW_RATE` (`FatalBlowRate` — Focus Death, Critical
        // Blow, Mortal Strike, Assassination), default 1.0.
        let blow_rate_mod =
            helpers::stat_mul(world, caster_oid, crate::model::stats::Stat::BlowRate);
        (p_atk, random_dmg, blow_rate_mod)
    };
    // Java `calcBlowSuccess` reads `weaponCritical` — the active weapon's raw
    // `critRate` stat (no DEX bonus, no ×10 finalize). A bare-handed player's
    // `getActiveWeaponItem()` is their fist template (`findFistsWeaponItem`:
    // critRate 6, the Orc Shaman Fist 8); NPC casters use their template's
    // `baseCritRate`.
    let weapon_crit = {
        let rhand = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&caster_oid)
            .map_or(0, |inv| {
                inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand)
            });
        let rhand = match world
            .objects
            .get_component::<crate::model::Player>(&caster_oid)
        {
            Some(p) if rhand == 0 => crate::data::ItemData::fists_item_id(p.class_id),
            _ => rhand,
        };
        let from_weapon = (rhand != 0)
            .then(|| world.data.item_data.item_stats(rhand))
            .flatten()
            .and_then(|st| {
                st.bonuses
                    .iter()
                    .find(|(s, _)| *s == crate::model::stats::Stat::CriticalRate)
                    .map(|(_, v)| *v)
            });
        from_weapon.unwrap_or_else(|| {
            if let Some(p) = world
                .objects
                .get_component::<crate::model::Player>(&caster_oid)
            {
                world
                    .data
                    .player_templates
                    .get(p.class_id)
                    .map_or(4.0, |t| t.base_crit_rate as f64)
            } else {
                npc::npc_template(world, caster_oid).map_or(4.0, |t| t.base_crit_rate)
            }
        })
    };

    // `calcBlowSuccess`: does the blow land? A miss is silent
    // (Java's `calcSuccess == false` skips the whole effect).
    let landed = formulas::physical::calc_blow_success(
        weapon_crit,
        position,
        crate::game_loop::combat::crit_rate_position_mul(world, caster_oid, position),
        a.z,
        t.z,
        chance_boost,
        blow_rate_mod,
        world.cfg.character.blow_rate_chance_limit,
        world.roll(100),
    );
    if !landed {
        return;
    }
    // `effector.isAlikeDead()` — `instant`'s first line, past `calcSuccess`.
    if helpers::is_alike_dead(world, caster_oid) {
        return;
    }

    // `calcBlowDamage` opens on the shield switch: a normal block
    // adds the shield's sDef, a perfect one `return 1` outright.
    // Blows carry no `ignoreShieldDefence` — the parameter does not
    // exist on this formula, so the roll always happens.
    let defence = effects::defence_after_shield(
        world,
        caster_oid,
        target_oid,
        effects::target_p_def(world, target_oid),
        false,
    );
    let rand_roll = if random_dmg > 0 {
        world.roll(2 * random_dmg + 1) - random_dmg
    } else {
        0
    };
    let mut damage = match defence {
        None => 1.0,
        Some(defence) => {
            let mut d = formulas::physical::calc_blow_damage(
                p_atk,
                // `skillPower = power + SKILL_POWER_ADD`.
                power + effects::skill_power_add(world, caster_oid),
                defence,
                position,
                formulas::physical::random_damage_multiplier(rand_roll),
                ss,
                // `Stat.SHOTS_BONUS` — the enchant-scaled shot multiplier
                // (`ShotsBonusFinalizer`), read live off the attacker.
                crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                // `cdMult` and `cdPatk` — the crit-damage block a dagger
                // scales with. Without them Death Whisper and its family did
                // nothing to a blow while working on ordinary swings.
                crate::game_loop::combat::blow_crit_damage(world, caster_oid, target_oid, position),
            );
            // `calcBlowDamage`'s `attributeMod` + trait terms.
            d *= effects::attribute_mod(world, caster_oid, target_oid, skill);
            d *= effects::skill_trait_mod_raw(world, caster_oid, target_oid, skill);
            d *= effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
            d
        }
    };
    // FatalBlow/Backstab double on a `calcCrit` roll; SoulBlow
    // (`critical_chance == None`) doesn't. The roll sits in the handler,
    // after `calcBlowDamage` has returned — so a perfect block's 1 doubles
    // to 2 like any other result (round 7: the port left it at 1).
    if let Some(cc) = critical_chance
        && effects::roll_physical_skill_crit(world, caster_oid, cc)
    {
        damage *= 2.0;
    }
    // `SoulBlow`'s boost: `1 + min(souls, soulMaxConsumeCount)·0.048` for a
    // player caster. The cast already spent its souls at `finishSkill`, so
    // this reads what is left — Java's order. Applied to the perfect-block 1
    // too, as Java multiplies whatever `calcBlowDamage` returned.
    if critical_chance.is_none()
        && skill.soul_max_consume_count > 0
        && world
            .objects
            .has_component::<crate::model::Player>(&caster_oid)
    {
        let souls =
            effects::souls::charged_souls(world, caster_oid).min(skill.soul_max_consume_count);
        damage *= 1.0 + f64::from(souls) * 0.048;
    }
    // Java passes `critical = true` to `doAttack` for every blow, so
    // it always shows as a critical hit; Backstab alone passes
    // `directlyToHp = true`, so a player's CP does not soak it.
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            crit: true,
            direct_to_hp: backstab,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

pub(super) fn lethal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    full_lethal: f64,
    half_lethal: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // `effector.isPlayer() && !getAccessLevel().canGiveDamage()`.
    if world
        .objects
        .get_component::<crate::model::Player>(&caster_oid)
        .is_some_and(|p| !p.access_level_def(&world.data).give_damage)
    {
        return;
    }
    // `skill.getMagicLevel() < effected.getLevel() - 6`: silently
    // refused against a target too far above the skill's level.
    let target_level = effects::creature_level(world, target_oid);
    if skill.magic_level < target_level - 6 {
        return;
    }
    // `isLethalable()` is false for four things in Java, and all four are
    // covered here: `Door` and `RaidBoss` and `GrandBoss` set it in their
    // constructors, and the `NonLethalableNpcs` script sets it on the siege
    // Headquarters. `is_raid()` matches the `GrandBoss` type name as well as
    // `RaidBoss`, so the grand bosses need no separate test.
    let is_raid = npc::is_raid_npc(world, target_oid);
    if is_raid
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || world
            .objects
            .has_component::<crate::model::components::combat::NotLethalable>(&target_oid)
    {
        return;
    }
    // `isHpBlocked()` (Celestial Shield, …): a landed `DamageBlock`
    // refuses this too, now that it's modeled.
    if crate::game_loop::abnormal::is_hp_blocked(world, target_oid) {
        return;
    }
    if crate::game_loop::abnormal::duelist_fury_shields(world, caster_oid, target_oid) {
        return;
    }
    // None of the four outcome messages below take parameters
    // (`"Lethal Strike!"`, `"Half-Kill!"`, …).
    // `effector.sendPacket`: a summon forwards it to its owner.
    let caster_client = helpers::client_for_player(world, caster_oid).or_else(|| {
        crate::game_loop::servitor::owner_of(world, caster_oid)
            .and_then(|owner| helpers::client_for_player(world, owner))
    });
    let is_player_target = world
        .objects
        .get_component::<crate::model::Player>(&target_oid)
        .is_some();
    // `effected.isMonster() || effected.isSummon()` — the only non-players
    // whose HP a lethal touches; a guard or other plain `Attackable` keeps it
    // (the caster still hears the strike).
    let hp_target = !is_player_target
        && (npc::npc_template(world, target_oid).is_some_and(|t| t.is_monster())
            || crate::game_loop::servitor::owner_of(world, target_oid).is_some());
    // `Lethal.instant`'s `chanceMultiplier` — **both** halves:
    // `calcAttributeBonus * calcGeneralTraitBonus(…, false)`. It
    // scales the full- and half-kill chances alike, so a victim
    // resisting the skill's element or trait is correspondingly
    // harder to execute.
    let lethal_amod = effects::attribute_mod(world, caster_oid, target_oid, skill)
        * effects::calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false);
    // "Calculate instant kill resistance first": `Rnd.get(100) <
    // getValue(INSTANT_KILL_RESIST, 0)` (base 0, so the flat add) evades the
    // whole execution. Both lines go through `sendPacket`, which a summon
    // forwards to its owner and an NPC drops.
    let resist = helpers::stat_add(
        world,
        target_oid,
        crate::model::stats::Stat::InstantKillResist,
    );
    if f64::from(world.roll(100)) < resist {
        let recipient = |oid: i32| {
            if world.objects.has_component::<crate::model::Player>(&oid) {
                Some(oid)
            } else {
                crate::game_loop::servitor::owner_of(world, oid)
            }
        };
        let (target_name, caster_name) = (
            effects::creature_name(world, target_oid),
            effects::creature_name(world, caster_oid),
        );
        if let Some(to) = recipient(target_oid) {
            helpers::send_sm_to_player(
                world,
                to,
                sm_ids::C1_HAS_EVADED_C2_S_ATTACK,
                &[
                    SmParam::Text(target_name),
                    SmParam::Text(caster_name.clone()),
                ],
            );
        }
        if let Some(to) = recipient(caster_oid) {
            helpers::send_sm_to_player(
                world,
                to,
                sm_ids::C1_S_ATTACK_WENT_ASTRAY,
                &[SmParam::Text(caster_name)],
            );
        }
        return;
    }
    // `Rnd.get(100) < chance` against the unrounded `double` (round 7: the
    // port truncated the chance first, so 5.5 % lost the roll of 5).
    if f64::from(world.roll(100)) < full_lethal * lethal_amod {
        if is_player_target {
            if let Some(v) = world
                .objects
                .get_component_mut::<crate::model::components::stats::PlayerVitals>(&target_oid)
            {
                v.cur_cp = 1.0;
            }
            if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                v.cur_hp = 1.0;
            }
            helpers::send_sm_bare_to_player(world, target_oid, sm_ids::LETHAL_STRIKE);
        } else if hp_target && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp = 1.0;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HIT_WITH_LETHAL_STRIKE);
        }
    } else if f64::from(world.roll(100)) < half_lethal * lethal_amod {
        if is_player_target {
            if let Some(v) = world
                .objects
                .get_component_mut::<crate::model::components::stats::PlayerVitals>(&target_oid)
            {
                v.cur_cp = 1.0;
            }
            helpers::send_sm_bare_to_player(world, target_oid, sm_ids::HALF_KILL);
            helpers::send_sm_bare_to_player(
                world,
                target_oid,
                sm_ids::YOUR_CP_WAS_DRAINED_BECAUSE_YOU_WERE_HIT_WITH_A_HALF_KILL_SKILL,
            );
        } else if hp_target && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp *= 0.5;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HALF_KILL);
        }
    }
    // "No matter if lethal succeeded or not, its reflected." — Java's own
    // comment. The counter sits *outside* the if/else chain, so a lethal that
    // rolled nothing still bounces off a Vengeance.
    //
    // This is Java's **second** counter roll for the same cast, not a
    // duplicate: `reduceCurrentHp` already ran one for the skill's damage
    // effect, and `Lethal.instant` adds another. Java has exactly those two
    // call sites, so every reachable lethal carrier on this dist — all of them
    // pair Lethal with FatalBlow/Backstab/PhysicalAttack — counters twice
    // there as well. Suppressing the second would be the deviation.
    crate::game_loop::skills::effects::damage::calc_counter_attack(
        world, caster_oid, target_oid, skill.id, false,
    );
}

pub(super) fn hp_drain(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    percentage: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let m_def = effects::target_m_def(world, target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage(world, ctx, skill, power, m_def, true, mcrit);

    // `HpDrain.instant()`: the drained HP is what's actually removed
    // — CP absorbs first (player targets only; NPCs have no CP),
    // then it's clamped to the target's remaining HP. Java reads both
    // as truncated ints, pre-damage.
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.cur_hp.floor())
        .unwrap_or(0.0);
    let cur_cp = world
        .objects
        .get_component::<crate::model::components::stats::PlayerVitals>(&target_oid)
        .map(|v| v.cur_cp.floor())
        .unwrap_or(0.0);
    let drain = if cur_cp > 0.0 {
        if damage < cur_cp {
            0.0
        } else {
            damage - cur_cp
        }
    } else if damage > cur_hp {
        cur_hp
    } else {
        damage
    };
    // Heal the caster by `percentage`% of the drain, overheal-clamped.
    let heal = (percentage / 100.0) * drain;
    if heal > 0.0 {
        helpers::absorb_into_hp(world, caster_oid, heal);
        if let Some(client_id) = helpers::client_for_player(world, caster_oid) {
            let cur = world
                .objects
                .get_component::<Vitals>(&caster_oid)
                .map(|v| v.cur_hp as i32)
                .unwrap_or(0);
            helpers::send_to_client(
                world,
                client_id,
                server_packets::status_update(
                    caster_oid,
                    true,
                    0,
                    &[(server_packets::status_update_type::CUR_HP, cur)],
                ),
            );
            crate::game_loop::party::notify_party_vitals(world, caster_oid);
        }
    }
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

pub(super) fn open_door(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    chance: i32,
    is_item: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let Some(door_id) = world
        .objects
        .get_component::<crate::model::door::Door>(&target_oid)
        .map(|d| d.door_id)
    else {
        return;
    };
    if crate::game_loop::helpers::instance_of(world, caster_oid)
        != crate::game_loop::helpers::instance_of(world, target_oid)
    {
        return;
    }
    let openable_by_skill = world
        .data
        .door_data
        .get(door_id)
        .is_some_and(|t| t.open_method == crate::data::door_data::DoorOpenMethod::BySkill);
    // `door.getFort() != null`.
    let of_fort = crate::game_loop::space::position::maybe_position(world, target_oid)
        .is_some_and(|p| world.data.zone_data.siege_fort_at(p.x, p.y, p.z).is_some());
    if of_fort || (!openable_by_skill && !is_item) {
        effects::send_sm(world, caster_oid, sm_ids::THIS_DOOR_CANNOT_BE_UNLOCKED);
        return;
    }
    let already_open = crate::game_loop::npc::doors::door_open_state(world, target_oid, door_id);
    if world.roll(100) < chance && !already_open {
        crate::game_loop::npc::doors::open_door(world, target_oid);
    } else {
        effects::send_sm(
            world,
            caster_oid,
            sm_ids::YOU_HAVE_FAILED_TO_UNLOCK_THE_DOOR,
        );
    }
}

pub(super) fn open_chest(world: &mut World, ctx: &CastCtx) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let dead = helpers::is_dead(world, target_oid);
    if !is_chest(world, target_oid)
        || dead
        || crate::game_loop::helpers::instance_of(world, caster_oid)
            != crate::game_loop::helpers::instance_of(world, target_oid)
    {
        return;
    }
    let player_level = effects::creature_level(world, caster_oid);
    let chest_level = effects::creature_level(world, target_oid);
    let band = if player_level <= 77 { 6 } else { 5 };
    if (chest_level - player_level).abs() <= band {
        effects::broadcast_social_action(world, caster_oid, 3);
        if let Some(n) = world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&target_oid)
        {
            n.special_drop = true;
            n.must_reward_exp_sp = false;
        }
        let max_hp = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| v.max_hp as f64)
            .unwrap_or(0.0);
        // `chest.reduceCurrentHp(chest.getMaxHp(), player, skill)`.
        crate::game_loop::combat::apply_physical_damage(
            world,
            caster_oid,
            target_oid,
            max_hp,
            crate::game_loop::combat::DamageHit {
                overload: true,
                ..crate::game_loop::combat::DamageHit::SKILL
            },
        );
    } else {
        // Out of band the box is a mimic: Java gives it a single
        // point of hate and points its AI at the caster.
        effects::broadcast_social_action(world, caster_oid, 13);
        crate::game_loop::npc::minions::add_hate(world, target_oid, caster_oid, 1.0);
    }
}

pub(super) fn unsummon(world: &mut World, ctx: &CastCtx, skill: &Skill, chance: i32) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // `calcSuccess`: a negative chance always lands; otherwise the
    // magic-level gate `(effected.getLevel() - 9) <= magicLevel`
    // has to pass first. Java never asks an instant effect's `canStart`
    // (`isSummon()`), so this rolls against whatever the scope hit.
    if chance >= 0 {
        let target_level = effects::creature_level(world, target_oid);
        if skill.magic_level > 0 && (target_level - 9) > skill.magic_level {
            return;
        }
        let rate = chance as f64
            * effects::attribute_mod(world, caster_oid, target_oid, skill)
            * effects::calc_general_trait_bonus(
                world,
                caster_oid,
                target_oid,
                skill.trait_type,
                false,
            );
        if rate < 100.0 && rate <= world.roll(100) as f64 {
            return;
        }
    }
    // `if (effected.isServitor())`: a pet is a summon but no servitor, so
    // Erase lands on it and does nothing. The port keys ownership the other
    // way (owner → `SummonRef`), so the owner comes off the target's
    // back-reference.
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        return;
    };
    if crate::game_loop::servitor::pet_of(world, owner) == Some(target_oid) {
        return;
    }
    // `abortAttack()`, `abortCast()`, `stopAllEffects()`, `unSummon(owner)`:
    // the despawn ends all four at once.
    crate::game_loop::servitor::unsummon(world, target_oid);
    helpers::send_sm_bare_to_player(
        world,
        owner,
        server_packets::sm_ids::YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE,
    );
}

pub(super) fn death_link(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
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

pub(super) fn cp_heal_percent(world: &mut World, ctx: &CastCtx, power: f64) {
    restore_cp(world, ctx, |max_cp| {
        if power == 100.0 {
            max_cp
        } else {
            max_cp * power / 100.0
        }
    });
}

/// `CpHeal.instant` — a flat `power` of CP.
pub(super) fn cp_heal(world: &mut World, ctx: &CastCtx, power: f64) {
    restore_cp(world, ctx, |_| power);
}

/// The body `CpHeal` and `CpHealPercent` share: the dead / door /
/// `isHpBlocked` guards, the clamp to `MAX_RECOVERABLE_CP`, and the restored
/// message, which Java sends even when nothing was restored.
///
/// A potion or elixir adds `ADDITIONAL_POTION_CP` to the amount before the
/// clamp.
fn restore_cp(world: &mut World, ctx: &CastCtx, amount_of: impl Fn(f64) -> f64) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    use crate::model::components::stats::PlayerVitals;
    if heal_refused(world, target_oid) {
        return;
    }
    let Some(cp) = world
        .objects
        .get_component::<PlayerVitals>(&target_oid)
        .copied()
    else {
        // NPCs have no CP pool at all.
        return;
    };
    let max_cp = cp.max_cp as f64;
    let ceiling = effects::max_recoverable(
        world,
        target_oid,
        crate::model::stats::Stat::MaxRecoverableCp,
        max_cp,
    );
    let potion = effects::potion_bonus(
        world,
        target_oid,
        crate::model::stats::Stat::AdditionalPotionCp,
        world.skill_item_potion,
    );
    let amount = (amount_of(max_cp) + potion)
        .min((ceiling - cp.cur_cp).max(0.0))
        .max(0.0);
    if amount > 0.0 {
        if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
            v.cur_cp += amount;
        }
        effects::broadcast_vitals(world, target_oid);
    }
    if target_oid != caster_oid {
        let caster_name = effects::caster_display_name(world, caster_oid);
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
            &[SmParam::Text(caster_name), SmParam::Int(amount as i32)],
        );
    } else {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S1_CP_HAS_BEEN_RESTORED,
            &[SmParam::Int(amount as i32)],
        );
    }
}

/// Heal an NPC: clamp against its own max, then refresh the HP bar for
/// everyone watching (Java `broadcastStatusUpdate`). Without the broadcast the
/// server-side heal is invisible — the bar never moves.
///
/// No system messages: there is nobody to send them to. A dead or already-gone
/// target is a no-op, which is why every caller returns straight after.
fn heal_npc(world: &mut World, target_oid: i32, amount: f64) {
    {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        if vitals.dead {
            return;
        }
        vitals.cur_hp = (vitals.cur_hp + amount).min(vitals.max_hp as f64);
    }
    broadcast_hp_bar(world, target_oid, 0);
}

/// The HP bar (`MAX_HP`/`CUR_HP` `StatusUpdate`) to everyone near the object.
/// `caster_oid` is the healer of Java's `broadcastStatusUpdate(effector)`, 0
/// for none.
/// A non-player's carries the MP pair when it changed since its last one
/// (`computeStatusUpdate`, see `regen::npc_status_updates`).
pub(crate) fn broadcast_hp_bar(world: &mut World, target_oid: i32, caster_oid: i32) {
    let updates = if world
        .objects
        .has_component::<crate::model::Player>(&target_oid)
    {
        let Some(hp) = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| (v.cur_hp as i32, v.max_hp))
        else {
            return;
        };
        vec![
            (server_packets::status_update_type::MAX_HP, hp.1),
            (server_packets::status_update_type::CUR_HP, hp.0),
        ]
    } else {
        crate::game_loop::stats::regen::npc_status_updates(world, target_oid)
    };
    if updates.is_empty() {
        return;
    }
    broadcast::broadcast_from(
        world,
        target_oid,
        &server_packets::status_update(
            target_oid,
            helpers::is_playable(world, target_oid),
            caster_oid,
            &updates,
        ),
    );
}

/// Which line the healed player reads. `Heal` names the effector only when
/// it is a *player* (an NPC's or summon's heal reads as the plain count) and
/// says `REJUVENATING_HP` for Cubic Heal (4051); `HealPercent` and `Hp` name
/// any other effector.
enum HealLine {
    Restored,
    RestoredBy,
    Rejuvenating,
}

/// `HealPercent`/`Hp`'s choice: `effector != effected` names the effector.
fn restored_line(caster_oid: i32, target_oid: i32) -> HealLine {
    if caster_oid != target_oid {
        HealLine::RestoredBy
    } else {
        HealLine::Restored
    }
}

/// Java `Heal`'s message tail: tell the healed player how much landed and who
/// did it, refresh their HP bar, and push the new vitals to their party.
///
/// The effector's name goes in as Java's `addString` (a text parameter, not
/// the pc-name one). Offline targets fall through silently.
fn notify_heal(world: &mut World, caster_oid: i32, target_oid: i32, healed: f64, line: HealLine) {
    // A heal can lift the target back **out** of an HP-conditioned passive's
    // band (Final Frenzy / Final Fortress), which Java notices through
    // `ON_CREATURE_HP_CHANGE`. Both heal writes funnel through here.
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    let caster_name = effects::caster_display_name(world, caster_oid);
    let Some(client_id) = helpers::client_for_player(world, target_oid) else {
        return;
    };
    match line {
        HealLine::Rejuvenating => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::REJUVENATING_HP);
        }
        HealLine::RestoredBy => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1,
            &[SmParam::Text(caster_name), SmParam::Int(healed as i32)],
        ),
        HealLine::Restored => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HP_HAS_BEEN_RESTORED,
            &[SmParam::Int(healed as i32)],
        ),
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.cur_hp as i32)
        .unwrap_or(0);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::status_update(
            target_oid,
            true,
            caster_oid,
            &[(server_packets::status_update_type::CUR_HP, cur_hp)],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, target_oid);
}

/// The non-static tail `Heal` and `HpCpHeal` share: `+ staticShotBonus +
/// sqrt(mAtkMul · mAtk)`, the recipient's `HEAL_EFFECT` / `HEAL_EFFECT_ADD`
/// (before the crit, so a crit triples the flat add too), the class-balance
/// `PlayerHealingSkillMultipliers` term (1 on this dist), then the magic
/// crit's ×3 with its `M_CRITICAL` line and `ExMagicAttackInfo` popups.
fn scaled_heal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    mut amount: f64,
    forced_crit: bool,
) -> f64 {
    use crate::model::stats::Stat;
    let CastCtx {
        caster_oid,
        target_oid,
        sps,
        bss,
        heal_caster,
        ..
    } = *ctx;
    let m_atk = effects::caster_m_atk(world, caster_oid);
    amount += formulas::heal::calc_heal(
        m_atk,
        sps,
        bss,
        skill.mp_consume,
        heal_caster,
        // `Stat.SHOTS_BONUS` scales the spiritshot branch's mAtk multiplier —
        // an enchanted weapon heals for more (`ShotsBonusFinalizer`).
        ctx.shots_bonus,
        // `effector.getActiveWeaponInstance()` — the right hand.
        formulas::heal::weapon_grade_mul(
            world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&caster_oid)
                .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
                .and_then(|id| world.data.item_data.get(id))
                .map(|t| t.crystal_type),
        ),
    );
    amount *= helpers::stat_value(world, target_oid, Stat::HealEffect, 1.0);
    amount += helpers::stat_value(world, target_oid, Stat::HealEffectAdd, 0.0);
    // "Heal critic, since CT2.3 Gracia Final." `skill.isMagic() &&
    // calcCrit(…)`, rolled here and nowhere else in the heal; `forced_crit`
    // is `HpCpHeal`'s second way in, tested after the roll.
    let mcrit = skill.magic_type == 1 && ctx.roll_mcrit(world, skill);
    if mcrit || forced_crit {
        amount *= 3.0;
        helpers::send_sm_bare_to_player(world, caster_oid, sm_ids::M_CRITICAL);
        let popup = server_packets::ex_magic_attack_info(
            caster_oid,
            target_oid,
            server_packets::magic_attack_info::CRITICAL_HEAL,
        );
        if let Some(c) = helpers::client_for_player(world, caster_oid) {
            helpers::send_to_client(world, c, popup.clone());
        }
        if target_oid != caster_oid
            && let Some(c) = helpers::client_for_player(world, target_oid)
        {
            helpers::send_to_client(world, c, popup);
        }
    }
    amount
}

/// `HpCpHeal`: a heal whose overflow past the HP cap spills into CP. The CP
/// line names the effector whenever it is someone else — an NPC or summon
/// too — while the HP line does so only for a player effector.
///
/// Java adds `ADDITIONAL_POTION_HP` / `_CP` when a potion or elixir carries
/// it; the `AdditionalPotion*` effects that grant them are not ported yet, as
/// for `Heal` and `restore_cp`.
pub(super) fn hp_cp_heal(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
    use crate::model::components::stats::PlayerVitals;
    use crate::model::stats::Stat;
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if heal_refused(world, target_oid) {
        return;
    }
    let mut amount = power;
    if !skill.is_static() {
        // `|| effector.isAffected(EffectFlag.HPCPHEAL_CRITICAL)`, still under
        // `skill.isMagic()`.
        let forced_crit = skill.magic_type == 1
            && crate::game_loop::abnormal::flags_of(world, caster_oid)
                & crate::model::skill::effect_flag::HPCPHEAL_CRITICAL
                != 0;
        amount = scaled_heal(world, ctx, skill, amount, forced_crit);
    }
    let Some(vitals) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    let max_hp = effects::max_recoverable(
        world,
        target_oid,
        Stat::MaxRecoverableHp,
        vitals.max_hp as f64,
    );
    // "Additional potion HP/CP": a potion or elixir's bonus rides on top of
    // each half, trimmed to what the recoverable cap leaves.
    let mut additional_hp = effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionHp,
        world.skill_item_potion,
    );
    let mut additional_cp = effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionCp,
        world.skill_item_potion,
    );
    let heal_amount = amount.min(max_hp - vitals.cur_hp).max(0.0);
    if heal_amount != 0.0 {
        let new_hp = heal_amount + vitals.cur_hp;
        if new_hp + additional_hp > max_hp {
            additional_hp = (max_hp - new_hp).max(0.0);
        }
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
            v.cur_hp = new_hp + additional_hp;
        }
        crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
        if caster_oid != target_oid
            && world
                .objects
                .has_component::<crate::model::Player>(&caster_oid)
        {
            let name = effects::caster_display_name(world, caster_oid);
            helpers::send_sm_to_player(
                world,
                target_oid,
                sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1,
                &[
                    SmParam::Text(name),
                    SmParam::Int((heal_amount + additional_hp) as i32),
                ],
            );
        } else {
            helpers::send_sm_to_player(
                world,
                target_oid,
                sm_ids::S1_HP_HAS_BEEN_RESTORED,
                &[SmParam::Int((heal_amount + additional_hp) as i32)],
            );
        }
    }
    if let Some(cp) = world
        .objects
        .get_component::<PlayerVitals>(&target_oid)
        .copied()
    {
        let max_cp =
            effects::max_recoverable(world, target_oid, Stat::MaxRecoverableCp, cp.max_cp as f64);
        let cp_amount = (amount - heal_amount).min(max_cp - cp.cur_cp).max(0.0);
        if cp_amount != 0.0 {
            let new_cp = cp_amount + cp.cur_cp;
            if new_cp + additional_cp > max_cp {
                additional_cp = (max_cp - new_cp).max(0.0);
            }
            if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
                v.cur_cp = new_cp + additional_cp;
            }
            if caster_oid != target_oid {
                let name = effects::caster_display_name(world, caster_oid);
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
                    &[
                        SmParam::Text(name),
                        SmParam::Int((cp_amount + additional_cp) as i32),
                    ],
                );
            } else {
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::S1_CP_HAS_BEEN_RESTORED,
                    &[SmParam::Int((cp_amount + additional_cp) as i32)],
                );
            }
        }
    }
    // `broadcastStatusUpdate`: the bar for everyone watching, and the
    // healed player's own pools and party row.
    broadcast_hp_bar(world, target_oid, caster_oid);
    effects::broadcast_vitals(world, target_oid);
}

pub(super) fn heal(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if heal_refused(world, target_oid) {
        return;
    }
    // A potion or elixir's `ADDITIONAL_POTION_HP`, ahead of the shot terms.
    let mut amount = power
        + effects::potion_bonus(
            world,
            target_oid,
            crate::model::stats::Stat::AdditionalPotionHp,
            world.skill_item_potion,
        );
    if !skill.is_static() {
        amount = scaled_heal(world, ctx, skill, amount, false);
    }
    if crate::game_loop::combat::is_npc_oid(target_oid) {
        heal_npc(world, target_oid, amount);
        return;
    }
    // `Heal.java`: `min(amount, max(0, getMaxRecoverableHp() -
    // getCurrentHp()))` — the ceiling is the *recoverable* cap, not
    // the pool, which is what Noblesse Harmony/Symphony lower.
    let ceiling = {
        let base = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| v.max_hp as f64)
            .unwrap_or(0.0);
        effects::max_recoverable(
            world,
            target_oid,
            crate::model::stats::Stat::MaxRecoverableHp,
            base,
        )
    };
    let healed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        let amount = amount.min((ceiling - vitals.cur_hp).max(0.0));
        vitals.cur_hp += amount;
        amount
    };
    // Cubic Heal has its own line; otherwise only a *player* effector is
    // named.
    let line = if skill.id == 4051 {
        HealLine::Rejuvenating
    } else if caster_oid != target_oid
        && world
            .objects
            .has_component::<crate::model::Player>(&caster_oid)
    {
        HealLine::RestoredBy
    } else {
        HealLine::Restored
    };
    notify_heal(world, caster_oid, target_oid, healed, line);
}

pub(super) fn heal_percent(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if hp_effect_refused(world, target_oid) {
        return;
    }
    let Some(max_hp) = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.max_hp as f64)
    else {
        return;
    };
    // Java `full = power == 100.0`, else `maxHp * power / 100`; then a
    // potion's `ADDITIONAL_POTION_HP`, and on a positive amount `HEAL_EFFECT`
    // (only above 1) and `HEAL_EFFECT_ADD` (only above 0).
    use crate::model::stats::Stat;
    let mut amount = if power == 100.0 {
        max_hp
    } else {
        max_hp * power / 100.0
    };
    amount += effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionHp,
        world.skill_item_potion,
    );
    if amount > 0.0 {
        let heal_effect = helpers::stat_value(world, target_oid, Stat::HealEffect, 1.0);
        if heal_effect > 1.0 {
            amount *= heal_effect;
        }
        let heal_effect_add = helpers::stat_value(world, target_oid, Stat::HealEffectAdd, 0.0);
        if heal_effect_add > 0.0 {
            amount += heal_effect_add;
        }
    }
    if amount < 0.0 {
        hp_effect_damage(world, caster_oid, target_oid, skill, -amount);
        return;
    }
    if crate::game_loop::combat::is_npc_oid(target_oid) {
        heal_npc(world, target_oid, amount);
        return;
    }
    let ceiling = effects::max_recoverable(world, target_oid, Stat::MaxRecoverableHp, max_hp);
    let healed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        // `getMaxRecoverableHp()`, not the pool.
        let amount = amount.min((ceiling - vitals.cur_hp).max(0.0));
        vitals.cur_hp += amount;
        amount
    };
    notify_heal(
        world,
        caster_oid,
        target_oid,
        healed,
        restored_line(caster_oid, target_oid),
    );
}

pub(super) fn energy_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    critical_chance: f64,
    p_def_mod: f64,
    charge_consume: i32,
    ignore_shield_defence: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    // Player casters only. `charge = min(chargeConsume, player.charges)` —
    // pre-clamped, so Java's `decreaseCharges` (which only fails when asked
    // to remove more than the player has) never actually refuses here.
    let Some(cur) = world
        .objects
        .get_component::<crate::model::Player>(&caster_oid)
        .map(|p| p.charges)
    else {
        return;
    };
    let charge = charge_consume.min(cur);
    effects::decrease_charges(world, caster_oid, charge);
    let p_atk = world
        .objects
        .get_component::<CombatStats>(&caster_oid)
        .map(|c| c.p_atk)
        .unwrap_or(0.0);
    let level_mod = effects::level_mod_of(world, caster_oid);
    let base_defence = effects::target_p_def(world, target_oid) * p_def_mod;
    let defence = effects::defence_after_shield(
        world,
        caster_oid,
        target_oid,
        base_defence,
        ignore_shield_defence,
    );
    let crit = effects::roll_physical_skill_crit(world, caster_oid, critical_chance);
    // `energyChargesBoost = 1 + (charge * 0.1)` — 10% bonus damage
    // per charge spent, the whole point of building Force first.
    let energy_charges_boost = 1.0 + charge as f64 * 0.1;
    let damage = match defence {
        None => 1.0,
        Some(defence) => {
            formulas::physical::calc_physical_skill_damage(
                p_atk,
                1.0, // no separate pAtkMod term in Java's EnergyAttack formula
                defence,
                1.0, // already folded into `defence` above
                power + effects::skill_power_add(world, caster_oid),
                level_mod,
                1.0, // no random-damage term in Java's EnergyAttack formula
                crit,
                crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, false),
                formulas::physical::skill_ss_mod(
                    ss,
                    crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                ),
                // Java's EnergyDamage has no ranged branch at all —
                // its `weaponMod` is a flat 77.
                false,
            ) * energy_charges_boost
                // `EnergyDamage.instant`'s `attributeMod` + raw trait terms.
                * effects::attribute_mod(world, caster_oid, target_oid, skill)
                * effects::skill_trait_mod_raw(world, caster_oid, target_oid, skill)
                * effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill))
        }
    };
    // `Math.max(0, damage · PHYSICAL_SKILL_POWER)` — outside the shield
    // branch, so a perfect block's 1 is scaled too.
    let damage = (damage * effects::skill_power_mul(world, caster_oid, false)).max(0.0);
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            crit,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

pub(super) fn hp(world: &mut World, ctx: &CastCtx, skill: &Skill, amount: f64, percent: bool) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if hp_effect_refused(world, target_oid) {
        return;
    }
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    // `int basicAmount = _amount`, plus a potion's `ADDITIONAL_POTION_HP`
    // (the `+=` truncates it back to an int). `PER`: `(getMaxHp() *
    // basicAmount) / 100` — int arithmetic, truncated.
    let basic_amount = (amount
        + effects::potion_bonus(
            world,
            target_oid,
            crate::model::stats::Stat::AdditionalPotionHp,
            world.skill_item_potion,
        )) as i32;
    let basic = if percent {
        f64::from(v.max_hp * basic_amount / 100)
    } else {
        f64::from(basic_amount)
    };
    let ceiling = effects::max_recoverable(
        world,
        target_oid,
        crate::model::stats::Stat::MaxRecoverableHp,
        v.max_hp as f64,
    );
    let gain = basic.min((ceiling - v.cur_hp).max(0.0));
    if gain < 0.0 {
        hp_effect_damage(world, caster_oid, target_oid, skill, -gain);
        return;
    }
    if gain > 0.0 {
        helpers::absorb_into_hp(world, target_oid, gain);
        effects::broadcast_vitals(world, target_oid);
    }
    // The restored line, sent even for 0.
    notify_heal(
        world,
        caster_oid,
        target_oid,
        gain,
        restored_line(caster_oid, target_oid),
    );
}

/// `Hp`/`HealPercent.instant`'s opening gate, ahead of both the heal and the
/// damage branch: `isDead() || isDoor() || isHpBlocked() || isRaid()`.
fn hp_effect_refused(world: &World, target_oid: i32) -> bool {
    heal_refused(world, target_oid) || npc::is_raid_npc(world, target_oid)
}

/// The opening gate of `Heal`, `HpCpHeal`, `CpHeal`, `CpHealPercent` and `Cp`:
/// `effected.isDead() || effected.isDoor() || effected.isHpBlocked()` (the CP
/// effects read the *HP* block too).
pub(crate) fn heal_refused(world: &World, target_oid: i32) -> bool {
    helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::abnormal::is_hp_blocked(world, target_oid)
}

/// `Hp`/`HealPercent`'s negative branch: `effected.reduceCurrentHp(damage,
/// effector, skill, false, false, false, false)` — not `doAttack`, so no
/// counter, absorb or reflect — then `effector.sendDamageMessage(effected,
/// skill, (int) damage, false, false)`, the second damage line for the hit.
fn hp_effect_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    damage: f64,
) {
    let hit = crate::game_loop::combat::DamageHit {
        magic: skill.magic_type == 1,
        cast_range: skill.cast_range,
        skill_id: skill.id,
        ..crate::game_loop::combat::DamageHit::SKILL
    };
    world.quest_attack_skill = Some(skill.id);
    crate::game_loop::combat::apply_physical_damage(world, caster_oid, target_oid, damage, hit);
    world.quest_attack_skill = None;
    crate::game_loop::combat::send_damage_message(
        world,
        caster_oid,
        target_oid,
        damage as i32,
        hit,
    );
}

/// The `(skill_id, skill_level)` of every active buff up on a target — Java's
/// `_actives`, which is all `stopEffects(filter, …)` walks; passives live in
/// their own list (round 7: they were walked too, and now that
/// `DispelBySlotProbability` rolls for every candidate they would each have
/// spent a roll).
///
/// Snapshotted into a Vec because both dispel paths re-enter `world.data` to
/// decide what to strip, which they cannot do while the `Buffs` borrow is live.
fn buffs_on(world: &World, target_oid: i32) -> Vec<(i32, i32)> {
    crate::game_loop::skills::effects::buffs_snapshot(world, target_oid, |b| {
        (!b.passive).then_some((b.skill_id, b.skill_level))
    })
}

pub(super) fn dispel_by_slot(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    dispel: &[(String, i32)],
) {
    let CastCtx { target_oid, .. } = *ctx;
    // `effected.isRaid()` refuses the whole dispel (round 7).
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    // Java `DispelBySlot.instant`: stop each active effect whose
    // originating skill's `<abnormalType>` is in the dispel set and
    // whose `abnormalLevel` is at or below the listed level (a
    // negative level dispels every level). We look each active buff's
    // source skill back up in `skill_data` for its type/level, then
    // route removals through `handle_buff_expire` — which drops the
    // buff, reverts its stats, and rebroadcasts the abnormal icons
    // for both player and NPC targets; the DoT tick chain (e.g.
    // Poison) self-terminates once its buff is gone. Buff snapshot is
    // collected first to avoid overlapping borrows of `world`.
    let candidates = buffs_on(world, target_oid);
    let to_dispel: Vec<i32> = candidates
        .into_iter()
        .filter(|&(sid, slvl)| {
            world.data.skill_data.get(sid, slvl).is_some_and(|bs| {
                dispel.iter().any(|(ty, lvl)| {
                    bs.abnormal_type == *ty && (*lvl < 0 || *lvl >= bs.abnormal_level)
                })
            })
        })
        .map(|(sid, _)| sid)
        .collect();
    for skill_id in to_dispel {
        effects::handle_buff_expire(world, target_oid, skill_id);
    }
    // Java `DispelBySlot.instant` also dispels a *non-buff*
    // transformation ("Dispel transformations (buff and by GM)"):
    // a TRANSFORM entry matching the current transform id (or the
    // catch-all negative level, e.g. Dismount 839's `TRANSFORM,-1`)
    // calls `stopTransformation(true)`. That's the only revert path
    // for `//transform`/`//ride_bike`, which set the transform
    // directly with no backing buff. Buff-backed transforms are
    // already reverted by the `handle_buff_expire` sweep above, so
    // only act if still transformed. (Java guards the whole method
    // with `hasAbnormalType(...)`, which would make this branch
    // unreachable for GM transforms — an upstream quirk we don't
    // reproduce; the dist skill data's intent is that Dismount
    // always ends the ride.)
    let transform_id = world
        .objects
        .get_component::<crate::model::Player>(&target_oid)
        .map_or(0, |p| p.transform_id);
    if transform_id != 0
        && dispel
            .iter()
            .any(|(ty, lvl)| ty == "TRANSFORM" && (*lvl < 0 || *lvl == transform_id))
    {
        crate::game_loop::admin::transforms::remove_transform(world, target_oid);
    }
}

pub(super) fn dispel_by_slot_probability(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    dispel: &[String],
    rate: i32,
) {
    /// The Giants Particle Dissolver (item 47129), made only to break Helios'
    /// Pranarach shield (`INVINCIBILITY_SPECIAL`).
    const GIANTS_PARTICLE_DISSOLVER: i32 = 16626;
    let CastCtx { target_oid, .. } = *ctx;
    // `effected.isRaid()` refuses the whole dispel (round 7). Java bug, not
    // copied: Helios is a raid, so in Java the dissolver never works.
    if npc::is_raid_npc(world, target_oid) && skill.id != GIANTS_PARTICLE_DISSOLVER {
        return;
    }
    // Java `DispelBySlotProbability.instant`: the same cleanse as
    // `DispelBySlot`, except the `rate`% roll is evaluated **per
    // buff** inside the predicate — so a 40% Mass Warrior Bane
    // strips roughly two of five matching buffs rather than all or
    // nothing. The spec carries no per-type level, so every level
    // of a listed abnormal type is a candidate.
    //
    // Java also skips `isIrreplaceableBuff()` effects, which the port
    // folds into `stay_after_death` (as `effects::dispel` reads it).
    //
    // Note this path deliberately does *not* consult the target's
    // `ResistDispelBuff`: Java reads that stat only in
    // `Formulas.calcCancelSuccess`, which `dispel_by_category` runs for the
    // `DispelByCategory` family — never in the Bane handler.
    let candidates = buffs_on(world, target_oid);
    let mut to_dispel: Vec<i32> = Vec::new();
    for (sid, slvl) in candidates {
        let Some((replaceable, listed)) = world
            .data
            .skill_data
            .get(sid, slvl)
            .map(|bs| (!bs.stay_after_death, dispel.contains(&bs.abnormal_type)))
        else {
            continue;
        };
        // Java's predicate is `!irreplaceable && Rnd.get(100) < rate &&
        // listed`: the roll comes *before* the type test, so every
        // replaceable effect spends one, listed or not (round 7: the port
        // rolled only for listed ones).
        if replaceable && world.roll(100) < rate && listed {
            to_dispel.push(sid);
        }
    }
    for skill_id in to_dispel {
        effects::handle_buff_expire(world, target_oid, skill_id);
    }
}

/// The NPC half of `TargetCancel`'s `setTarget(null)` + `setIntention(IDLE)`.
///
/// An attackable runs `Attackable.setTarget(null)`: alive, it strikes its
/// current target — the most hated, which is what an NPC here aims at — off
/// the aggro list; a list left empty sends it into the −25 calm window
/// (walking, list cleared); either way the AI goes `ACTIVE`, which is where
/// the following `IDLE` request lands an attackable with players about.
/// A summon drops its target and stands idle (`SummonAI.onIntentionIdle`).
fn target_cancel_npc(world: &mut World, target_oid: i32) {
    use crate::model::npc::AggroList;
    if crate::game_loop::servitor::owner_of(world, target_oid).is_some() {
        crate::game_loop::servitor::summon_idle(world, target_oid);
        return;
    }
    if !crate::game_loop::npc::npc_template(world, target_oid)
        .is_some_and(|t| t.is_attackable_class())
        || helpers::is_dead(world, target_oid)
    {
        return;
    }
    let emptied = world
        .objects
        .get_component_mut::<AggroList>(&target_oid)
        .is_some_and(|aggro| {
            if let Some(top) = aggro.most_hated() {
                aggro.0.remove(&top);
            }
            aggro.0.is_empty()
        });
    if emptied {
        crate::game_loop::npc::ai::go_calm(world, target_oid);
    } else {
        crate::game_loop::npc::ai::set_active_intention(world, target_oid);
    }
}

pub(super) fn target_cancel(world: &mut World, ctx: &CastCtx, skill: &Skill, chance: i32) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // `calcSuccess`: an invincible target is never shaken off its
    // mark. Java names the three abnormal types directly rather
    // than going through an effect flag, so this reads the live
    // buffs' `abnormalType` the same way.
    const INVINCIBLE: [&str; 3] = [
        "ABNORMAL_INVINCIBILITY",
        "INVINCIBILITY_SPECIAL",
        "INVINCIBILITY",
    ];
    if world
        .objects
        .get_component::<Buffs>(&target_oid)
        .is_some_and(|b| {
            b.0.iter()
                .any(|x| INVINCIBLE.contains(&x.abnormal_type.as_str()))
        })
    {
        return;
    }
    // Java gates this on `Formulas.calcProbability`, not on the raw
    // percentage — so the victim's **level** counts, and Shield
    // Bash slides off a target well above the skill's magic level.
    if !effects::confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    // `if (effected.isRaid()) return;` — a raid boss is never shaken off.
    if crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    // `setTarget(null)` — the Player override broadcasts
    // `TargetUnselected` with includeSelf, which is what clears the
    // client's selection ring.
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        crate::game_loop::combat::target::set_target(world, client_id, target_oid, None);
    } else {
        // NPC: no client to notify.
        crate::game_loop::combat::target::set_ref(world, target_oid, None);
        target_cancel_npc(world, target_oid);
    }
    // `abortAttack()` / `abortCast()`.
    world
        .objects
        .remove_component::<crate::model::components::combat::Intent>(&target_oid);
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&target_oid)
    {
        crate::game_loop::skills::cast::stop_casting(world, target_oid);
    }
}
