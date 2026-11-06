//! The instant (one-shot) skill effects — Java's `AbstractEffect.instant()`
//! implementations, one function per [`crate::model::skill::effects::SkillEffect`] variant.
//!
//! These were the fat arms of [`super::effects::apply_skill_effects`]'s match.
//! They are pure extractions: each body is its original arm verbatim, with the
//! loop's `continue` (skip to the next effect) rewritten as `return`, which is
//! equivalent because the match was the last statement in the effect loop.

use super::effects;
use crate::game_loop::helpers::stat_value;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::is_chest;
use crate::game_loop::space::position;
use crate::game_loop::{helpers, npc};
use crate::model::components::skills::Buffs;
use crate::model::components::stats::{CombatStats, Vitals};
use crate::model::formulas;
use crate::model::skill::Skill;
use crate::model::stats::Stat;
use crate::network::server_packets;
use crate::world::World;

use crate::network::server_packets::{SmParam, sm_ids};

/// The per-cast state the instant effects share, computed once by
/// `apply_skill_effects` before it walks the effect list.
#[derive(Clone, Copy)]
pub(super) struct CastCtx {
    pub caster_oid: i32,
    pub target_oid: i32,
    /// Magic crit for this cast — Java rolls once per `instant()`; skills carry
    /// a single instant effect, so one roll covers them all.
    pub mcrit: bool,
    /// The soulshot the skill rides on (`PhysicalDamage`'s order: plain
    /// first, then blessed). The blows only ask whether either is charged.
    pub ss: formulas::physical::Soulshot,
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
) -> f64 {
    let m_atk = effects::caster_m_atk(world, ctx.caster_oid);
    magic_damage_with(world, ctx, skill, m_atk, power, m_def, is_drain)
}

/// [`magic_damage`] with the caster's mAtk supplied — `MagicalSoulDamage`
/// scales it by its souls before handing it to `calcMagicDam`.
fn magic_damage_with(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    m_atk: f64,
    power: f64,
    m_def: f64,
    is_drain: bool,
) -> f64 {
    let CastCtx {
        caster_oid,
        target_oid,
        mcrit,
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
        formulas::magic::spiritshot_bonus(
            sps,
            bss,
            shots_bonus,
            // `getValue(SPIRITSHOT_RESISTANCE, 1)` — default 1 here.
            stat_value(world, target_oid, Stat::SpiritshotResistance, 1.0),
        ),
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
    let damage = damage + crit_add;
    // Essence's AoE term sits between the crit add and the floor.
    formulas::magic::finish_magic_dam(effects::aoe_damage(
        world, caster_oid, target_oid, skill, damage,
    ))
}

/// The `apply_skill_damage` tail every [`magic_damage`] caller shares: a
/// magic hit crediting the cast's single magic-crit roll and carrying the
/// skill's over-hit flag and id.
fn apply_magic_hit(world: &mut World, ctx: &CastCtx, skill: &Skill, damage: f64) {
    effects::apply_skill_damage(
        world,
        ctx.caster_oid,
        ctx.target_oid,
        effects::SkillHit {
            damage,
            physical: skill.magic_type == 0,
            crit: ctx.mcrit,
            is_magic: true,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            skill_level: skill.level,
            skill_sub_level: skill.sub_level,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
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
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false);
    // `getEffectList().getDebuffCount() > 0`.
    if world
        .objects
        .get_component::<Buffs>(&ctx.target_oid)
        .is_some_and(|b| {
            // Passives live in Java's separate `_passives` list, never counted.
            b.0.iter().any(|e| {
                !e.passive
                    && world
                        .data
                        .skill_data
                        .get(e.skill_id, e.skill_level)
                        .is_some_and(|s| s.is_debuff_type())
            })
        })
    {
        damage *= debuff_modifier;
    }
    if crate::game_loop::skills::conditions::race_of(world, ctx.target_oid)
        .is_some_and(|r| races.contains(&r))
    {
        damage *= race_modifier;
    }
    apply_magic_hit(world, ctx, skill, damage);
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
    let damage = magic_damage(world, ctx, skill, power, m_def, false);
    apply_magic_hit(world, ctx, skill, damage);
}

/// `MagicalDamageByAbnormal.instant`: the bare `calcMagicDam`, then
/// `× (buffCount · 0.3 + 1.3) / 4` over the target's good buffs — Java's
/// `getBuffCount()` counts the `BUFF` type only (no dance, toggle, trigger,
/// debuff or passive), less the stacked-out ones this port never keeps.
pub(super) fn magical_attack_by_abnormal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let mut damage = magic_damage(world, ctx, skill, power, m_def, false);
    let buff_count = world
        .objects
        .get_component::<Buffs>(&ctx.target_oid)
        .map_or(0, |b| {
            b.0.iter()
                .filter(|e| !e.passive && e.slot == crate::model::skill::BuffSlot::Buff)
                .count()
        });
    damage *= ((buff_count as f64 * 0.3) + 1.3) / 4.0;
    apply_magic_hit(world, ctx, skill, damage);
}

/// The souls `PhysicalSoulDamage`/`MagicalSoulDamage` spend. Essence takes
/// `min(maxLightSoulConsume, getCharges())` and then
/// `min(maxShadowSoulConsume, getCharges())` out of the caster's
/// **charges** pool, and refuses unless the two sum to at least 1. Since no
/// Essence skill sets either cap, every carrier refuses, here as in Java.
/// `None`, the effect landing nothing, also for a non-player caster (Java
/// returns, or for the magic one dereferences a null player) and when
/// `decreaseCharges` refuses.
pub(super) fn spend_soul_charges(world: &mut World, caster_oid: i32, skill: &Skill) -> Option<i32> {
    let refuse = |world: &World| {
        helpers::send_sm_to_player(
            world,
            caster_oid,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[SmParam::SkillName {
                id: skill.id,
                level: skill.level,
            }],
        );
    };
    let mut spent = 0;
    for cap in [skill.light_soul_max_consume, skill.shadow_soul_max_consume] {
        let charges = world
            .objects
            .get_component::<crate::model::Player>(&caster_oid)?
            .charges;
        let souls = cap.min(charges);
        if souls > 0 && !effects::decrease_charges(world, caster_oid, souls) {
            refuse(world);
            return None;
        }
        spent += souls.max(0);
    }
    if spent < 1 {
        refuse(world);
        return None;
    }
    Some(spent)
}

/// `MagicalSoulDamage.instant` — `calcMagicDam` with mAtk scaled by
/// `1 + souls·0.022`.
pub(super) fn magical_soul_attack(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
    let Some(souls) = spend_soul_charges(world, ctx.caster_oid, skill) else {
        return;
    };
    let m_atk = effects::caster_m_atk(world, ctx.caster_oid) * (1.0 + souls as f64 * 0.022);
    let m_def = effects::target_m_def(world, ctx.target_oid);
    let damage = magic_damage_with(world, ctx, skill, m_atk, power, m_def, false);
    apply_magic_hit(world, ctx, skill, damage);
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
    // every angle a front angle). `combatant` carries the resolved shield
    // stats and positions the melee swing reads.
    let caster_ranged = crate::game_loop::combat::ranged::attacker_is_ranged(world, caster_oid);
    let (shield, target_shield_def) = {
        let (a, t) = (
            crate::game_loop::combat::combatant(world, caster_oid),
            crate::game_loop::combat::combatant(world, target_oid),
        );
        match (a, t) {
            (Some(a), Some(t)) => {
                let position = crate::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading);
                let from_behind = matches!(position, crate::model::movement::Position::Back)
                    && !crate::game_loop::abnormal::shields_from_all_angles(world, target_oid);
                (
                    formulas::physical::calc_shield_use(
                        t.shield_rate,
                        t.con_bonus,
                        caster_ranged,
                        from_behind,
                        world.roll(100),
                        world.roll(100),
                    ),
                    t.shield_def,
                )
            }
            _ => (formulas::physical::SHIELD_NONE, 0.0),
        }
    };
    crate::game_loop::combat::send_shield_message(world, target_oid, shield);
    let damage = if shield == formulas::physical::SHIELD_PERFECT {
        1.0
    } else {
        let mut m_def = effects::target_m_def(world, target_oid);
        if shield == formulas::physical::SHIELD_SUCCEED {
            m_def += (target_shield_def * shield_def_percent) / 100.0;
        }
        magic_damage(world, ctx, skill, power, m_def, false)
    };
    apply_magic_hit(world, ctx, skill, damage);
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
        mcrit,
        sps,
        bss,
        shots_bonus,
        ..
    } = *ctx;
    // `calcSuccess`: `isMpBlocked()` refuses outright.
    if crate::game_loop::abnormal::is_mp_blocked(world, target_oid) {
        return;
    }
    let m_atk = effects::caster_m_atk(world, caster_oid);
    let m_def = effects::target_m_def(world, target_oid);
    // `calcMagicAffected`: `defence` is the target's mDef only for
    // an *active bad* skill — all four of these are.
    let defence = if skill.is_bad() { m_def } else { 0.0 };
    let gaussian = world.roll_gaussian();
    if !formulas::magic::calc_magic_affected(m_atk, defence, gaussian) {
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

    // `calcShldUse` — a perfect block cuts the drain to 1.
    let (shield_def, shield_rate, con_bonus) =
        crate::game_loop::combat::shield_stats(world, target_oid);
    let caster_ranged = crate::game_loop::combat::ranged::attacker_is_ranged(world, caster_oid);
    let (rate_roll, perfect_roll) = (world.roll(100), world.roll(100));
    let shield = formulas::physical::calc_shield_use(
        shield_rate,
        con_bonus,
        caster_ranged,
        false,
        rate_roll,
        perfect_roll,
    );
    crate::game_loop::combat::send_shield_message(world, target_oid, shield);

    // Java: `mcrit = _critical && Formulas.calcCrit(skill.getMagicCriticalRate(), …)`.
    // All four skills are `<isMagic>1</isMagic>`, and `calcCrit`'s
    // magic branch **discards the rate it was passed** and reads
    // the caster's `MAGIC_CRITICAL_RATE` stat instead — so
    // `<magicCriticalRate>` is dead input here, and the roll is
    // exactly the per-cast `mcrit` already computed above (same
    // stat, same roll).
    // Only the effect's own `critical` flag gates it.
    let drain_crit = critical && mcrit;
    let target_max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.max_mp as f64)
        .unwrap_or(0.0);
    let failure = effects::roll_magic_failure(world, caster_oid, target_oid, skill, false);
    let damage = if shield == formulas::physical::SHIELD_PERFECT {
        1.0
    } else {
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
            formulas::magic::mana_spiritshot_bonus(
                sps,
                bss,
                shots_bonus,
                stat_value(world, target_oid, Stat::SpiritshotResistance, 0.0),
                crate::game_loop::items::active_sapphire(world, caster_oid)
                    .map_or(0.0, |j| j.bonus),
            ),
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
    if drain_crit {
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
        // Essence's `Stat.BLOW_RATE_DEFENCE` (`FatalBlowRateDefence`) is read
        // off the target with the same default and joins the same product.
        let blow_rate_mod =
            helpers::stat_mul(world, caster_oid, crate::model::stats::Stat::BlowRate)
                * helpers::stat_value(
                    world,
                    target_oid,
                    crate::model::stats::Stat::BlowRateDefence,
                    1.0,
                );
        (p_atk, random_dmg, blow_rate_mod)
    };
    // Java `calcBlowSuccess` reads `weaponCritical` — the equipped weapon's
    // raw `critRate` stat (no DEX bonus, no ×10 finalize), falling back to the
    // template's `baseCritRate` bare-handed; NPC casters use their template's.
    let weapon_crit = {
        let rhand = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&caster_oid)
            .map_or(0, |inv| {
                inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand)
            });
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
                ss.any(),
                // `Stat.SHOTS_BONUS` — the enchant-scaled shot multiplier
                // (`ShotsBonusFinalizer`), read live off the attacker.
                crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                // Java's blow formula takes the target's **spiritshot**
                // resistance off a soulshot.
                stat_value(world, target_oid, Stat::SpiritshotResistance, 0.0),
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
    // (`critical_chance == None`) doesn't. Java rolls this *after*
    // the perfect-block shortcut, but on that path the 1 is
    // returned before the crit is ever consulted — so the roll is
    // kept here (it stays in the RNG stream either way) and simply
    // has nothing to double.
    if let Some(cc) = critical_chance
        && effects::roll_physical_skill_crit(world, caster_oid, target_oid, cc)
        && defence.is_some()
    {
        damage *= 2.0;
    }
    // `SoulBlow`'s boost: `1 + min(souls, maxConsume)·0.048` for a player
    // caster, once per soul type whose cap is set. The cast already spent its
    // souls at `finishSkill`, so this reads what is left — Java's order.
    // Applied to the perfect-block 1 too, as Java multiplies whatever
    // `calcBlowDamage` returned.
    if critical_chance.is_none()
        && world
            .objects
            .has_component::<crate::model::Player>(&caster_oid)
    {
        use crate::model::skill::SoulType;
        for (kind, cap) in [
            (SoulType::Light, skill.light_soul_max_consume),
            (SoulType::Shadow, skill.shadow_soul_max_consume),
        ] {
            if cap > 0 {
                let souls = effects::souls::charged_souls(world, caster_oid, kind).min(cap);
                damage *= 1.0 + f64::from(souls) * 0.048;
            }
        }
    }
    // Java passes `critical = true` to `doAttack` for every blow, so
    // it always shows as a critical hit.
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            physical: skill.magic_type == 0,
            crit: true,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            skill_level: skill.level,
            skill_sub_level: skill.sub_level,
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
    // Java rolls a resist first — `Rnd.get(100) < getValue(INSTANT_KILL_RESIST, 0)`
    // — and on a hit sends "has evaded"/"went astray" instead of executing.
    // **19 skills declare `InstantKillResist`, and every one is off-chronicle**:
    // the lowest id is 11395, the set is R-grade talismans, the eleven "Instant
    // Kill Attack Resistance" entries (14814-14823) and four Ertheia
    // accessories, and none is learnable or otherwise reachable here. So the
    // stat is a fixed 0, the roll can only lose, and it is not rolled at all —
    // which also keeps two `SystemMessage`s off a path that can never send them.
    // None of the four outcome messages below take parameters
    // (`"Lethal Strike!"`, `"Half-Kill!"`, …).
    //
    // Java's other two gates are narrowed the same way: `canGiveDamage()` is a
    // GM access-level permission, and the `DUELIST_FURY` exemption has exactly
    // one carrier (Duelist's Fury 10319), also post-Interlude.
    let caster_client = helpers::client_for_player(world, caster_oid);
    let is_player_target = world
        .objects
        .get_component::<crate::model::Player>(&target_oid)
        .is_some();
    // `Lethal.instant`'s `chanceMultiplier` — **both** halves:
    // `calcAttributeBonus * calcGeneralTraitBonus(…, false)`. It
    // scales the full- and half-kill chances alike, so a victim
    // resisting the skill's element or trait is correspondingly
    // harder to execute.
    let lethal_amod = effects::attribute_mod(world, caster_oid, target_oid, skill)
        * effects::calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false);
    if world.roll(100) < ((full_lethal) * lethal_amod) as i32 {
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
        } else if crate::game_loop::combat::is_npc_oid(target_oid)
            && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp = 1.0;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HIT_WITH_LETHAL_STRIKE);
        }
    } else if world.roll(100) < ((half_lethal) * lethal_amod) as i32 {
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
        } else if crate::game_loop::combat::is_npc_oid(target_oid)
            && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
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
    let damage = magic_damage(world, ctx, skill, power, m_def, true);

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
                    &[(server_packets::status_update_type::CUR_HP, cur)],
                ),
            );
            crate::game_loop::party::notify_party_vitals(world, caster_oid);
        }
    }
    apply_magic_hit(world, ctx, skill, damage);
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
    // Java also refuses when `door.getFort() != null`. This port
    // has no fort system, so that half cannot be evaluated — and
    // for the *skill* path it is vacuous on this dist anyway: none
    // of the 34 `BY_SKILL` doors is a fort door (they are Cruma,
    // Devil's Isle, the Water Garden, Rune ToH and the Four
    // Sepulchers). It is **not** vacuous for an item-cast unlock,
    // which skips the `BY_SKILL` gate entirely.
    // SKIP(off-chronicle): the fort half of Java's gate. Fort sieges are an
    // explicit scope-out for this build (docs/SCOPE.md), so "once forts
    // exist" is not a milestone that can arrive — and the argument above
    // already shows the skill path is vacuous here regardless: none of the 34
    // `BY_SKILL` doors belongs to a fort.
    if !openable_by_skill && !is_item {
        effects::send_sm(world, caster_oid, sm_ids::THIS_DOOR_CANNOT_BE_UNLOCKED);
        return;
    }
    let already_open = world.geo.doors.is_open(door_id);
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
            crate::game_loop::combat::DamageHit::SKILL,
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
    // `canStart`: the *effected* must be a summon. The port keys
    // ownership the other way (owner → `SummonRef`), so find the
    // owner by asking the target's own back-reference.
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        // Not a servitor — Java's `canStart` refuses outright.
        return;
    };
    // `calcSuccess`: a negative chance always lands; otherwise the
    // magic-level gate `(effected.getLevel() - 9) <= magicLevel`
    // has to pass first.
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
    // Capture a pet's state first (Java `unSummon` → `storeMe`); no-op for a
    // servitor.
    crate::game_loop::servitor::sync_pet_row(world, owner);
    crate::game_loop::servitor::unsummon_servitor(world, owner);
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
    let damage = magic_damage(world, ctx, skill, scaled, m_def, false);
    apply_magic_hit(world, ctx, skill, damage);
}

pub(super) fn cp_heal_percent(world: &mut World, ctx: &CastCtx, power: f64) {
    let CastCtx { target_oid, .. } = *ctx;
    use crate::model::components::stats::PlayerVitals;
    if helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::abnormal::is_hp_blocked(world, target_oid)
    {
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
    let amount = if power == 100.0 {
        max_cp
    } else {
        max_cp * power / 100.0
    } + effects::potion_bonus(
        world,
        target_oid,
        crate::model::stats::Stat::AdditionalPotionCp,
        world.skill_item_potion,
    );
    let ceiling = effects::max_recoverable(
        world,
        target_oid,
        crate::model::stats::Stat::MaxRecoverableCp,
        max_cp,
    );
    let amount = amount.min((ceiling - cp.cur_cp).max(0.0));
    if amount > 0.0 {
        if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
            v.cur_cp += amount;
        }
        effects::broadcast_vitals(world, target_oid);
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
    broadcast_hp_bar(world, target_oid);
}

/// The HP bar (`MAX_HP`/`CUR_HP` `StatusUpdate`) to everyone near the object.
pub(crate) fn broadcast_hp_bar(world: &mut World, target_oid: i32) {
    let Some(hp) = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| (v.cur_hp as i32, v.max_hp))
    else {
        return;
    };
    let Some(region) = position::region_cell_of(world, target_oid) else {
        return;
    };
    broadcast::broadcast_near_region(
        world,
        region,
        &server_packets::status_update(
            target_oid,
            &[
                (server_packets::status_update_type::MAX_HP, hp.1),
                (server_packets::status_update_type::CUR_HP, hp.0),
            ],
        ),
    );
}

/// Which line a heal reports to the healed player.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HealSm {
    /// `RECOVERS_HP` — `Heal` cast by skill 4051.
    RecoversHp,
    /// `S2_HP_HAS_BEEN_RECOVERED_BY_C1`, naming the caster.
    ByCaster,
    /// `YOU_VE_RECOVERED_S1_HP`.
    Own,
}

/// The heal handlers' system message to the healed player (offline targets
/// and NPCs fall through silently).
fn send_hp_recovered(world: &mut World, caster_oid: i32, target_oid: i32, healed: f64, sm: HealSm) {
    let caster_name = effects::caster_display_name(world, caster_oid);
    let Some(client_id) = helpers::client_for_player(world, target_oid) else {
        return;
    };
    match sm {
        HealSm::RecoversHp => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::RECOVERS_HP);
        }
        HealSm::ByCaster => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1,
            &[
                SmParam::PlayerName(caster_name),
                SmParam::Int(healed as i32),
            ],
        ),
        HealSm::Own => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HP_HAS_BEEN_RESTORED,
            &[SmParam::Int(healed as i32)],
        ),
    }
}

/// `Heal`/`HealPercent`'s tail: the message, then the healed player's HP bar
/// and their party's vitals.
fn notify_heal(world: &mut World, caster_oid: i32, target_oid: i32, healed: f64, sm: HealSm) {
    // A heal can lift the target back **out** of an HP-conditioned passive's
    // band (Final Frenzy / Final Fortress), which Java notices through
    // `ON_CREATURE_HP_CHANGE`. Both heal writes funnel through here.
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    send_hp_recovered(world, caster_oid, target_oid, healed, sm);
    let Some(client_id) = helpers::client_for_player(world, target_oid) else {
        return;
    };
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
fn scaled_heal(world: &mut World, ctx: &CastCtx, skill: &Skill, mut amount: f64) -> f64 {
    let CastCtx {
        caster_oid,
        target_oid,
        mcrit,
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
        // `Stat.SHOTS_BONUS` scales the spiritshot branch's mAtk
        // multiplier — an enchanted weapon heals for more.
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
    // "Heal critic, since CT2.3 Gracia Final." `mcrit` is already gated on
    // `skill.isMagic()`; `HPCPHEAL_CRITICAL`, `HpCpHeal`'s second way in, is
    // set by no effect on this dist.
    if mcrit {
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

/// `HpCpHeal`: a heal whose overflow past the HP cap spills into CP.
///
/// Java quirks kept:
/// - the potion terms come **after** the crit, and `ADDITIONAL_POTION_HP` is
///   added past the HP that the `S2`/`S1` line counts from — it is clamped to
///   whatever cap room the main heal left;
/// - the CP spill is `amount − healAmount`, where `healAmount` already carries
///   the HP-percent potion bonus, and only then is the CP-percent bonus
///   applied;
/// - the CP line names the effector whenever it is someone else — an NPC or
///   summon too — while the HP line does so only for a player effector.
pub(super) fn hp_cp_heal(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
    use crate::model::components::stats::PlayerVitals;
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::abnormal::is_hp_blocked(world, target_oid)
    {
        return;
    }
    let mut amount = power;
    if !skill.is_static() {
        amount = scaled_heal(world, ctx, skill, amount);
    }
    let potion = world.skill_item_potion;
    let (mut additional_hp, hp_per, mut additional_cp, cp_per) = if potion {
        let hp = effects::potion_bonus(world, target_oid, Stat::AdditionalPotionHp, true);
        let cp = effects::potion_bonus(world, target_oid, Stat::AdditionalPotionCp, true);
        let hp_per = stat_value(world, target_oid, Stat::AdditionalPotionHpPer, 0.0) / 100.0 + 1.0;
        let cp_per = stat_value(world, target_oid, Stat::AdditionalPotionCpPer, 0.0) / 100.0 + 1.0;
        amount *= effects::potion_mastery_mul(world, target_oid);
        (hp, hp_per, cp, cp_per)
    } else {
        (0.0, 1.0, 0.0, 1.0)
    };
    let Some(vitals) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    let max_hp = effects::max_recoverable(
        world,
        target_oid,
        Stat::MaxRecoverableHp,
        vitals.max_hp as f64,
    );
    let heal_amount = (amount * hp_per).min(max_hp - vitals.cur_hp).max(0.0);
    if heal_amount != 0.0 {
        let new_hp = heal_amount + vitals.cur_hp;
        if new_hp + additional_hp > max_hp {
            additional_hp = (max_hp - new_hp).max(0.0);
        }
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
            v.cur_hp = new_hp + additional_hp;
        }
        crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
        let by_caster = caster_oid != target_oid
            && world
                .objects
                .has_component::<crate::model::Player>(&caster_oid);
        let sm = if by_caster {
            HealSm::ByCaster
        } else {
            HealSm::Own
        };
        send_hp_recovered(
            world,
            caster_oid,
            target_oid,
            heal_amount + additional_hp,
            sm,
        );
    }
    if let Some(cp) = world
        .objects
        .get_component::<PlayerVitals>(&target_oid)
        .copied()
    {
        let max_cp =
            effects::max_recoverable(world, target_oid, Stat::MaxRecoverableCp, cp.max_cp as f64);
        let cp_amount = ((amount - heal_amount) * cp_per)
            .min(max_cp - cp.cur_cp)
            .max(0.0);
        if cp_amount != 0.0 {
            let new_cp = cp_amount + cp.cur_cp;
            if new_cp + additional_cp > max_cp {
                additional_cp = (max_cp - new_cp).max(0.0);
            }
            if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
                v.cur_cp = new_cp + additional_cp;
            }
            let recovered = (cp_amount + additional_cp) as i32;
            if caster_oid != target_oid {
                let name = effects::caster_display_name(world, caster_oid);
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::YOU_HAVE_RECOVERED_S2_CP_WITH_C1_S_HELP,
                    &[SmParam::PlayerName(name), SmParam::Int(recovered)],
                );
            } else {
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::YOU_HAVE_RECOVERED_S1_CP,
                    &[SmParam::Int(recovered)],
                );
            }
        }
    }
    // `broadcastStatusUpdate`: the bar for everyone watching, and the
    // healed player's own pools and party row.
    broadcast_hp_bar(world, target_oid);
    effects::broadcast_vitals(world, target_oid);
}

pub(super) fn heal(world: &mut World, ctx: &CastCtx, skill: &Skill, power: f64) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    use crate::model::stats::Stat;
    // `isDead() || isDoor() || isHpBlocked()`.
    if helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::abnormal::is_hp_blocked(world, target_oid)
    {
        return;
    }
    let mut amount = power;
    if world.skill_item_potion {
        amount += effects::potion_bonus(world, target_oid, Stat::AdditionalPotionHp, true);
        amount *= effects::potion_mastery_mul(world, target_oid);
    }
    if !skill.is_static() {
        amount = scaled_heal(world, ctx, skill, amount);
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
    let sm = if skill.id == 4051 {
        HealSm::RecoversHp
    } else if caster_oid != target_oid
        && world
            .objects
            .has_component::<crate::model::Player>(&caster_oid)
    {
        HealSm::ByCaster
    } else {
        HealSm::Own
    };
    notify_heal(world, caster_oid, target_oid, healed, sm);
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
    use crate::model::stats::Stat;
    // Java `full = power == 100.0`, else `maxHp * power / 100`; then the
    // potion bonus, then — on a positive amount only — `HEAL_EFFECT` when it
    // is above 1 and `HEAL_EFFECT_ADD` when it is above 0, and finally the
    // recoverable-HP clamp (which a negative amount passes through).
    let mut amount = if power == 100.0 {
        max_hp
    } else {
        max_hp * power / 100.0
    };
    if world.skill_item_potion {
        amount += effects::potion_bonus(world, target_oid, Stat::AdditionalPotionHp, true);
        amount *= effects::potion_mastery_mul(world, target_oid);
    }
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
        let amount = amount.min((ceiling - vitals.cur_hp).max(0.0));
        vitals.cur_hp += amount;
        amount
    };
    let sm = if caster_oid != target_oid {
        HealSm::ByCaster
    } else {
        HealSm::Own
    };
    notify_heal(world, caster_oid, target_oid, healed, sm);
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
    let level = effects::player_or_npc_level(world, caster_oid);
    let defence = effects::defence_with_removal(
        world,
        caster_oid,
        target_oid,
        p_def_mod,
        ignore_shield_defence,
    );
    let crit = effects::roll_physical_skill_crit(world, caster_oid, target_oid, critical_chance);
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
                formulas::physical::level_mod(level),
                1.0, // no random-damage term in Java's EnergyAttack formula
                crit,
                crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, false),
                formulas::physical::skill_ss_mod(
                    ss,
                    crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                    crate::game_loop::combat::soulshot_resistance_of(world, target_oid),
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
            physical: skill.magic_type == 0,
            crit,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            skill_level: skill.level,
            skill_sub_level: skill.sub_level,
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
    // `int basicAmount = _amount`, then — from a potion or elixir —
    // `basicAmount += ADDITIONAL_POTION_HP` (an int compound assignment, so the
    // sum truncates) and the Potion Mastery multiplier.
    let mut basic_amount = amount as i32;
    if world.skill_item_potion {
        basic_amount = (f64::from(basic_amount)
            + effects::potion_bonus(
                world,
                target_oid,
                crate::model::stats::Stat::AdditionalPotionHp,
                true,
            )) as i32;
        basic_amount =
            (f64::from(basic_amount) * effects::potion_mastery_mul(world, target_oid)) as i32;
    }
    // `PER`: `(getMaxHp() * basicAmount) / 100` — int arithmetic, truncated.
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
    let sm = if caster_oid != target_oid {
        HealSm::ByCaster
    } else {
        HealSm::Own
    };
    send_hp_recovered(world, caster_oid, target_oid, gain, sm);
}

/// `Hp`/`HealPercent.instant`'s opening gate, ahead of both the heal and the
/// damage branch: `isDead() || isDoor() || isHpBlocked() || isRaid()`.
fn hp_effect_refused(world: &World, target_oid: i32) -> bool {
    helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::abnormal::is_hp_blocked(world, target_oid)
        || npc::is_raid_npc(world, target_oid)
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
        physical: skill.magic_type == 0,
        cast_range: skill.cast_range,
        skill_id: skill.id,
        skill_level: skill.level,
        skill_sub_level: skill.sub_level,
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
        Default::default(),
    );
}

/// The `(skill_id, skill_level)` of every buff currently up on a target.
///
/// Snapshotted into a Vec because both dispel paths re-enter `world.data` to
/// decide what to strip, which they cannot do while the `Buffs` borrow is live.
fn buffs_on(world: &World, target_oid: i32) -> Vec<(i32, i32)> {
    crate::game_loop::skills::effects::buffs_snapshot(world, target_oid, |b| {
        Some((b.skill_id, b.skill_level))
    })
}

pub(super) fn dispel_by_slot(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    dispel: &[(String, i32)],
) {
    let CastCtx { target_oid, .. } = *ctx;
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
    _skill: &Skill,
    dispel: &[String],
    rate: i32,
) {
    let CastCtx { target_oid, .. } = *ctx;
    // Java `DispelBySlotProbability.instant`: the same cleanse as
    // `DispelBySlot`, except the `rate`% roll is evaluated **per
    // buff** inside the predicate — so a 40% Mass Warrior Bane
    // strips roughly two of five matching buffs rather than all or
    // nothing. The spec carries no per-type level, so every level
    // of a listed abnormal type is a candidate.
    //
    // Java also skips `isIrreplacableBuff()` effects. Not modelled
    // and not a gap: the tag appears only in the 22800+/23200+/
    // 27800+ skill files, all off-chronicle for Interlude.
    //
    // Note this path deliberately does *not* consult the target's
    // `ResistDispelBuff`: Java reads that stat only in
    // `Formulas.calcCancelSuccess`, which `dispel_by_category` runs for the
    // `DispelByCategory` family — never in the Bane handler.
    let candidates = buffs_on(world, target_oid);
    let mut to_dispel: Vec<i32> = Vec::new();
    for (sid, slvl) in candidates {
        let matches = world
            .data
            .skill_data
            .get(sid, slvl)
            .is_some_and(|bs| dispel.contains(&bs.abnormal_type));
        // Roll per candidate, and only for candidates that match —
        // keeping the roll count (and so the RNG stream) tied to the
        // buffs actually at risk, as in Java's predicate.
        if matches && world.roll(100) < rate {
            to_dispel.push(sid);
        }
    }
    for skill_id in to_dispel {
        effects::handle_buff_expire(world, target_oid, skill_id);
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
    // `setTarget(null)` — the Player override broadcasts
    // `TargetUnselected` with includeSelf, which is what clears the
    // client's selection ring.
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        crate::game_loop::combat::target::set_target(world, client_id, target_oid, None);
    } else {
        // NPC: no client to notify.
        crate::game_loop::combat::target::set_ref(world, target_oid, None);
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
