//! HP/MP/CP restore effects and the party HP rebalance — the vitals half of
//! the instant-effect match.

use super::broadcast_vitals;
use super::caster_display_name;
use super::max_recoverable;
use super::player_or_npc_level;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use network::server_packets;

/// `effected.getStat().getValue(Stat.MANA_CHARGE, amount)` — the recipient's
/// recharge bonus. Java's two-arg `getValue` is `mul * baseValue + add`, so
/// Higher Mana Gain 285 (`mode=DIFF`, +22..81 by level) is a flat addition.
///
/// The order was already right here; routing it through
/// [`data::model::stat_finalize::finalize`] (which *is* `Stat.defaultValue`) rather than
/// respelling it also picks up the `//setparam` fixed-value short-circuit that
/// `getValue` checks first and this function did not.
pub(crate) fn mana_charge_of(world: &World, target_oid: i32, amount: f64) -> f64 {
    use data::model::stats::Stat;
    let Some(mods) = world.objects.get_component::<StatModifiers>(&target_oid) else {
        return amount;
    };
    data::model::stat_finalize::finalize(mods, Stat::ManaCharge, amount)
}

/// `ManaHealByLevel`'s recharge penalty: a target more than 5 levels above the
/// skill's `magicLevel` gets progressively less, and 15+ levels above gets
/// **nothing at all**.
///
/// Java writes it as an `if/else if` ladder from `levelDiff == 6` (×0.9) down
/// to `== 14` (×0.1) with `>= 15` → 0; that is exactly `1 - (diff - 5)/10`
/// over the ladder's range, so it collapses to arithmetic here rather than
/// nine branches. A gap of 5 or less is unpenalised.
pub(crate) fn recharge_level_penalty(target_level: i32, skill_magic_level: i32) -> f64 {
    let diff = target_level - skill_magic_level;
    if diff <= 5 {
        return 1.0;
    }
    if diff >= 15 {
        return 0.0;
    }
    1.0 - ((diff - 5) as f64 / 10.0)
}

/// The tail every MP-restore handler shares: the dead / `isMpBlocked` gate, the
/// overheal clamp, the write, `broadcastStatusUpdate`, and the self-vs-other
/// system message.
///
/// Java clamps against `getMaxRecoverableMp()` (`MAX_RECOVERABLE_MP` over
/// `maxMp`, which `LimitMp` lowers).
pub(crate) fn restore_mp(world: &mut World, caster_oid: i32, target_oid: i32, amount: f64) {
    use server_packets::{SmParam, sm_ids};
    if mp_effect_refused(world, target_oid) {
        return;
    }
    // "Prevents overheal and negative amount".
    let Some(max_mp) = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| f64::from(v.max_mp))
    else {
        return;
    };
    let ceiling = super::max_recoverable(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableMp,
        max_mp,
    );
    let restored = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        let headroom = (ceiling - v.cur_mp).max(0.0);
        let restored = amount.min(headroom).max(0.0);
        if restored != 0.0 {
            v.cur_mp += restored;
        }
        restored
    };
    if restored != 0.0 {
        broadcast_vitals(world, target_oid);
    }
    // Java sends the message even when the amount rounded to nothing.
    if let Some(cid) = helpers::client_for_player(world, target_oid) {
        let pkt = if caster_oid != target_oid {
            server_packets::system_message_with(
                sm_ids::S2_MP_HAS_BEEN_RESTORED_BY_C1,
                &[
                    SmParam::Text(caster_display_name(world, caster_oid)),
                    SmParam::Int(restored as i32),
                ],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::S1_MP_HAS_BEEN_RESTORED,
                &[SmParam::Int(restored as i32)],
            )
        };
        helpers::send_to_client(world, cid, pkt);
    }
}

/// The MP family's opening gate: `effected.isDead() || effected.isDoor() ||
/// effected.isMpBlocked()`.
fn mp_effect_refused(world: &World, target_oid: i32) -> bool {
    helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<data::model::door::Door>(&target_oid)
        || crate::game_loop::skills::abnormal::is_mp_blocked(world, target_oid)
}

/// `RebalanceHP.instant` — Balance Life (1335).
///
/// Two passes over the same set: sum `maxHp` and `curHp` across every living
/// party member in `affect_range` (plus their pet and servitors), then set each
/// of them to `maxHp * (sumCur / sumMax)`. Java bails outright when the caster
/// is not a player, and does nothing at all when there is no party — an
/// unpartied cast is wasted, which is *not* the "party of one" reading every
/// other party-scoped effect uses.
///
/// The heal direction matters: only a member whose HP goes **up** is clamped by
/// `MAX_RECOVERABLE_HP` (and a member already above that ceiling keeps what
/// they have rather than being pulled down to it). A member who loses HP is
/// written unconditionally — the ceiling guards heals, not the redistribution.
pub(crate) fn rebalance_party_hp(world: &mut World, caster_oid: i32, skill: &Skill) {
    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    let Some(members) = crate::game_loop::party::party_members(world, caster_oid) else {
        // No party: Java's `if (party != null)` guard skips the whole effect.
        return;
    };
    let range = skill.affect_range;
    let in_range = |world: &World, oid: i32| -> bool {
        // `LocationUtil.checkIfInRange(range, effector, target, true)` — 3D,
        // and widened by both collision radii as `RebalanceHPSummon`'s is; a
        // range of 0 means "no distance filter" the same way the affect
        // helpers read it.
        if range <= 0 {
            return true;
        }
        crate::game_loop::space::distance::within_3d_collision(world, caster_oid, oid, range as f64)
    };

    // Every creature the effect touches: each member, then their pet and
    // servitor. Java walks all three lists twice; collecting once keeps the
    // two passes over exactly the same set.
    let mut touched: Vec<i32> = Vec::new();
    for member in &members {
        for oid in std::iter::once(*member)
            .chain(crate::game_loop::servitor::pet_of(world, *member))
            .chain(crate::game_loop::servitor::servitors_of(world, *member))
        {
            let alive = world
                .objects
                .get_component::<Vitals>(&oid)
                .is_some_and(|v| !v.dead);
            if alive && in_range(world, oid) {
                touched.push(oid);
            }
        }
    }

    rebalance_hp(world, &touched);
}

/// `RebalanceHPSummon.instant` — the effector's living servitors in
/// `affect_range`, and the effector itself, share their HP percentage.
/// Players only; no party needed.
pub(crate) fn rebalance_summon_hp(world: &mut World, caster_oid: i32, skill: &Skill) {
    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    let range = skill.affect_range as f64;
    let mut touched: Vec<i32> = crate::game_loop::servitor::servitors_of(world, caster_oid)
        .into_iter()
        .filter(|&oid| {
            !helpers::is_dead(world, oid)
                && (range <= 0.0
                    || crate::game_loop::space::distance::within_3d_collision(
                        world, caster_oid, oid, range,
                    ))
        })
        .collect();
    touched.push(caster_oid);
    rebalance_hp(world, &touched);
}

/// The two passes both rebalance effects share: pool `maxHp` and `curHp`
/// over `touched`, then set each to `maxHp × (sumCur / sumMax)`.
fn rebalance_hp(world: &mut World, touched: &[i32]) {
    let (mut full_hp, mut current_hp) = (0.0f64, 0.0f64);
    for &oid in touched {
        if let Some(v) = world.objects.get_component::<Vitals>(&oid) {
            full_hp += v.max_hp as f64;
            current_hp += v.cur_hp;
        }
    }
    if full_hp <= 0.0 {
        return;
    }
    let percent = current_hp / full_hp;

    for &oid in touched {
        let Some(v) = world.objects.get_component::<Vitals>(&oid).copied() else {
            continue;
        };
        let mut new_hp = v.max_hp as f64 * percent;
        if new_hp > v.cur_hp {
            let ceiling = max_recoverable(
                world,
                oid,
                data::model::stats::Stat::MaxRecoverableHp,
                v.max_hp as f64,
            );
            if v.cur_hp > ceiling {
                new_hp = v.cur_hp;
            } else if new_hp > ceiling {
                new_hp = ceiling;
            }
        }
        if let Some(vit) = world.objects.get_component_mut::<Vitals>(&oid) {
            vit.cur_hp = new_hp.clamp(0.0, vit.max_hp as f64);
        }
        broadcast_vitals(world, oid);
    }
}

/// Which of the MP-restore family computed the amount — four Java handlers,
/// four amount formulas, one shared apply path (`restore_mp`).
pub(crate) enum ManaHealKind {
    Flat,
    ByLevel,
    Percent,
}

/// The `ManaHeal`/`ManaHealByLevel`/`ManaHealPercent` amount formulas.
pub(crate) fn mana_heal(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    kind: ManaHealKind,
) {
    let max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.max_mp as f64)
        .unwrap_or(0.0);
    let amount = match kind {
        // `ManaHealPercent`: a straight share of the pool. Java special-cases
        // `power == 100` to the full pool, which is the same number the
        // multiply gives — kept as one branch.
        ManaHealKind::Percent => {
            (max_mp * power) / 100.0
                + super::potion_bonus(
                    world,
                    target_oid,
                    data::model::stats::Stat::AdditionalPotionMp,
                    world.skill_item_potion,
                )
        }
        // `ManaHeal`: flat power, then the recipient's `MANA_CHARGE` unless
        // the skill is static — the Mana Potion (26030), Fantasy Mana Potion
        // (22743) and Stone of Mana (2793) are, so Higher Mana Gain does not
        // raise them. A potion's `ADDITIONAL_POTION_MP` joins the power first.
        ManaHealKind::Flat => {
            let power = power
                + super::potion_bonus(
                    world,
                    target_oid,
                    data::model::stats::Stat::AdditionalPotionMp,
                    world.skill_item_potion,
                );
            if skill.is_static() {
                power
            } else {
                mana_charge_of(world, target_oid, power)
            }
        }
        // `ManaHealByLevel`: `MANA_CHARGE` first, *then* the level-gap
        // penalty.
        ManaHealKind::ByLevel => {
            let charged = mana_charge_of(world, target_oid, power);
            charged
                * recharge_level_penalty(player_or_npc_level(world, target_oid), skill.magic_level)
        }
    };
    restore_mp(world, caster_oid, target_oid, amount);
}

/// Java's `Mp` handler: `amount`, flat or as a share of max MP. A negative
/// amount (Drain 4218, Destruction of the Soul 5863, HP/MP Drain 6689) takes
/// MP away through `reduceCurrentMp`, with no message.
pub(crate) fn mp_restore(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    amount: f64,
    percent: bool,
) {
    if mp_effect_refused(world, target_oid) {
        return;
    }
    let max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0, |v| v.max_mp);
    // `int basicAmount = _amount`, plus a potion's `ADDITIONAL_POTION_MP`
    // (the `+=` truncates back to an int). `PER`: `(getMaxMp() *
    // basicAmount) / 100`, int arithmetic.
    let basic_amount = (amount
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionMp,
            world.skill_item_potion,
        )) as i32;
    let amount = f64::from(if percent {
        max_mp * basic_amount / 100
    } else {
        basic_amount
    });
    if amount < 0.0 {
        helpers::spend_mp(world, target_oid, -amount);
        broadcast_vitals(world, target_oid);
        return;
    }
    restore_mp(world, caster_oid, target_oid, amount);
}

/// `HpByLevel.instant` — heals the **effector**. Life Scavenge (46) and
/// Corpse Life Drain (1151) drain a corpse to top the *caster* up, so the
/// target is only the corpse being consumed.
pub(crate) fn hp_by_level(world: &mut World, caster_oid: i32, power: f64) {
    use server_packets::{SmParam, sm_ids};
    let Some(v) = world.objects.get_component::<Vitals>(&caster_oid).copied() else {
        return;
    };
    // Java clamps to `getMaxHp()` here, **not** to `getMaxRecoverableHp()` —
    // the one heal in this family that ignores the recoverable cap. Ported as
    // written. The pool takes the untruncated `absorb`; only the message's
    // count is an int, and it goes out even when nothing was restored.
    let absorb = (v.cur_hp + power).min(v.max_hp as f64);
    let restored = (absorb - v.cur_hp) as i32;
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&caster_oid) {
        v.cur_hp = absorb.max(0.0);
    }
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, caster_oid);
    helpers::send_sm_to_player(
        world,
        caster_oid,
        sm_ids::S1_HP_HAS_BEEN_RESTORED,
        &[SmParam::Int(restored)],
    );
    broadcast_vitals(world, caster_oid);
}

/// `Cp.instant` — an immediate CP change:
///
/// ```java
/// if (effected.isDead() || effected.isDoor() || effected.isHpBlocked()) return;
/// …
/// case DIFF: amount = Math.min(basicAmount, Math.max(0, effected.getMaxRecoverableCp() - effected.getCurrentCp())); break;
/// case PER:  amount = Math.min((effected.getMaxCp() * basicAmount) / 100, Math.max(0, effected.getMaxRecoverableCp() - effected.getCurrentCp())); break;
/// ```
///
/// Two details this shares with its neighbour [`super::instant::heal::cp_heal_percent`],
/// and used not to. The headroom is **`getMaxRecoverableCp()`**, not `getMaxCp()`
/// — `LimitCp`'s learnable carriers, Noblesse Harmony (1326) and Noblesse
/// Symphony (1327), cap it at 60 %, so under either aura a CP potion has to stop
/// where the aura says. And the three-way bail is Java's, `isHpBlocked` included
/// (not a typo on Java's part: the *CP* effect reads the *HP* block).
///
/// Note the `PER` arm reads plain `getMaxCp()` for the *size* of the gain and
/// the recoverable ceiling only for the *headroom* — the two are deliberately
/// different reads, so a capped target still computes its percentage off the
/// full pool. Both are int arithmetic in Java, truncated.
///
/// A gain of zero or more is reported to the effected (`S2_CP_HAS_BEEN_
/// RESTORED_BY_C1` naming any other effector, else `S1_CP_HAS_BEEN_RESTORED`);
/// a loss (Touch of Death 342's `-90 PER`) is silent.
pub(crate) fn cp(world: &mut World, caster_oid: i32, target_oid: i32, amount: f64, percent: bool) {
    use server_packets::{SmParam, sm_ids};
    if crate::game_loop::skills::instant::heal::heal_refused(world, target_oid) {
        return;
    }
    let Some(pv) = world
        .objects
        .get_component::<data::model::components::stats::PlayerVitals>(&target_oid)
        .copied()
    else {
        return; // NPCs have no CP pool
    };
    // `int basicAmount = _amount`, plus a potion's `ADDITIONAL_POTION_CP`.
    let basic_amount = (amount
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionCp,
            world.skill_item_potion,
        )) as i32;
    let basic = f64::from(if percent {
        pv.max_cp * basic_amount / 100
    } else {
        basic_amount
    });
    let ceiling = super::max_recoverable(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableCp,
        pv.max_cp as f64,
    );
    let headroom = (ceiling - pv.cur_cp).max(0.0);
    let delta = if basic >= 0.0 {
        basic.min(headroom)
    } else {
        basic
    };
    if delta != 0.0 {
        if let Some(v) = world
            .objects
            .get_component_mut::<data::model::components::stats::PlayerVitals>(&target_oid)
        {
            v.cur_cp = (v.cur_cp + delta).clamp(0.0, v.max_cp as f64);
        }
        broadcast_vitals(world, target_oid);
    }
    if delta < 0.0 {
        return;
    }
    if caster_oid != target_oid {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
            &[
                SmParam::Text(caster_display_name(world, caster_oid)),
                SmParam::Int(delta as i32),
            ],
        );
    } else {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S1_CP_HAS_BEEN_RESTORED,
            &[SmParam::Int(delta as i32)],
        );
    }
}

/// `ModifyVital.instant` — set or shift the effected's CP/HP/MP outright,
/// never through the heal pipeline (no `HEAL_EFFECT`, no recoverable cap, no
/// system message). `calcSuccess` refuses a raid or a raid minion, and a dead
/// target is left alone.
///
/// Java quirks kept:
/// - `PER` adds `max × (value / 100)` with `value` an `int`, so only whole
///   hundreds move anything — `hp=50` is `+0`;
/// - `SET` treats any negative value (the parse default) as "leave it";
/// - the writes go through `setCurrentCp/Hp/Mp`, which clamp to the max and
///   floor at zero but never kill.
///
/// The `DUELIST_FURY` guard sits at the dispatch, with the other gates
/// that share it.
pub(crate) fn modify_vital(
    world: &mut World,
    target_oid: i32,
    mode: data::model::skill::effects::VitalModify,
    hp: i32,
    mp: i32,
    cp: i32,
) {
    use data::model::components::stats::PlayerVitals;
    use data::model::skill::effects::VitalModify;
    if crate::game_loop::npc::is_raid_npc(world, target_oid)
        || crate::game_loop::npc::minions::is_raid_minion(world, target_oid)
        || helpers::is_dead(world, target_oid)
    {
        return;
    }
    let next = |cur: f64, max: i32, value: i32| -> Option<f64> {
        let v = match mode {
            VitalModify::Diff => cur + f64::from(value),
            VitalModify::Set if value >= 0 => f64::from(value),
            VitalModify::Set => return None,
            // Java writes `getMaxCp() * (_cp / 100)` with an `int` `_cp`, so
            // anything under 100 % truncates to nothing (J, fixed: the share
            // is taken as a fraction). No dist carrier uses `PER`.
            VitalModify::Per => cur + f64::from(max) * (f64::from(value) / 100.0),
        };
        Some(v.clamp(0.0, f64::from(max)))
    };
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target_oid)
        && let Some(v) = next(pv.cur_cp, pv.max_cp, cp)
    {
        pv.cur_cp = v;
    }
    if let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) {
        if let Some(v) = next(vitals.cur_hp, vitals.max_hp, hp) {
            vitals.cur_hp = v;
        }
        if let Some(v) = next(vitals.cur_mp, vitals.max_mp, mp) {
            vitals.cur_mp = v;
        }
    }
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    crate::game_loop::skills::instant::heal::broadcast_hp_bar(world, target_oid, 0);
    broadcast_vitals(world, target_oid);
}

/// `MaxHp`/`MaxMp`/`MaxCp.continuousInstant` with `heal` set (Battle Roar 121,
/// Prophecy of Water 1355, …): once the buff from a cast has raised the max,
/// the vital is topped up by the same `amount` (`DIFF`) or by
/// `max × amount / 100` (`PER`, against the raised max). A negative amount
/// takes away (Prominent Outcry 762's `MaxCp -90 %`).
///
/// Java schedules the write 100 ms out (`ThreadPool.schedule(…, 100)`), and
/// so does the port: this only queues [`ScheduledTask::MaxVitalHeal`], and
/// [`run_max_vital_heal`] does the write when it comes due.
pub(crate) fn max_vital_heal(world: &mut World, target_oid: i32, skill: &Skill) {
    use data::model::skill::effects::SkillEffect;
    if !skill
        .effects
        .iter()
        .any(|e| matches!(e, SkillEffect::MaxVitalHeal { .. }))
    {
        return;
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(100),
        crate::game_loop::scheduler::ScheduledTask::MaxVitalHeal {
            object_id: target_oid,
            skill_id: skill.id,
            skill_level: skill.level,
            sub_level: skill.sub_level,
        },
    );
}

/// The deferred half of [`max_vital_heal`]. The writes go through
/// `setCurrentHp/Mp/Cp`, clamped to `0..=max` and refused on a dead bearer;
/// HP is skipped while the bearer is HP-blocked (`isHpBlocked`), MP and CP
/// are not.
pub(crate) fn run_max_vital_heal(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    sub_level: i32,
) {
    use data::model::components::stats::PlayerVitals;
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::Stat;
    let skill = if sub_level > 0 {
        world
            .data
            .skill_data
            .get_enchanted(skill_id, skill_level, sub_level)
    } else {
        world.data.skill_data.get(skill_id, skill_level)
    };
    let heals: Vec<(Stat, bool, f64)> = skill
        .into_iter()
        .flat_map(|s| s.effects.iter())
        .filter_map(|e| match e {
            SkillEffect::MaxVitalHeal { stat, per, amount } => Some((*stat, *per, *amount)),
            _ => None,
        })
        .collect();
    if heals.is_empty() || crate::game_loop::helpers::is_dead(world, target_oid) {
        return;
    }
    let hp_blocked = crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid);
    let next = |cur: f64, max: i32, per: bool, amount: f64| {
        let v = if per {
            cur + f64::from(max) * (amount / 100.0)
        } else {
            cur + amount
        };
        v.clamp(0.0, f64::from(max))
    };
    for (stat, per, amount) in heals {
        match stat {
            Stat::MaxHp if !hp_blocked => {
                if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                    v.cur_hp = next(v.cur_hp, v.max_hp, per, amount);
                }
            }
            Stat::MaxMp => {
                if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                    v.cur_mp = next(v.cur_mp, v.max_mp, per, amount);
                }
            }
            Stat::MaxCp => {
                if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
                    pv.cur_cp = next(pv.cur_cp, pv.max_cp, per, amount);
                }
            }
            _ => {}
        }
    }
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    crate::game_loop::skills::instant::heal::broadcast_hp_bar(world, target_oid, 0);
    broadcast_vitals(world, target_oid);
}
