//! The category/slot dispel family, extracted from the `apply_skill_effects`
//! match. The fixed-list variants (`DispelBySlot`/`DispelBySlotProbability`)
//! live in `skills::instant` with the rest of the delegated one-liners.

use super::buffs_snapshot;
use super::handle_buff_expire;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::world::World;
use data::model::components::stats::StatModifiers;
use data::model::skill::BuffSlot;
use data::model::skill::Skill;
use data::model::skill::effects::DispelSlot;
/// `DispelBySlotMyself.instant` — same shape as `DispelBySlot` with two
/// differences that both matter: the list carries **no levels** (every level
/// of a listed abnormal goes), and an **`irreplaceableBuff` is spared**, which
/// is what stops Flames of Invincibility from stripping the clan/transform
/// buffs that `isStayAfterDeath()` also protects.
pub(crate) fn dispel_by_slot_myself(world: &mut World, target_oid: i32, dispel: &[String]) {
    let candidates: Vec<(i32, i32)> =
        buffs_snapshot(world, target_oid, |b| Some((b.skill_id, b.skill_level)));
    let to_dispel: Vec<i32> = candidates
        .into_iter()
        .filter(|&(sid, slvl)| {
            world.data.skill_data.get(sid, slvl).is_some_and(|bs| {
                // `!info.getSkill().isIrreplacableBuff()` — the port folds
                // that tag into `stay_after_death` (G34 S3), which is the
                // same predicate Java's getter uses.
                !bs.stay_after_death && dispel.contains(&bs.abnormal_type)
            })
        })
        .map(|(sid, _)| sid)
        .collect();
    for skill_id in to_dispel {
        handle_buff_expire(world, target_oid, skill_id);
    }
}

/// `DispelAll.instant` — `effected.stopAllEffects()`, i.e.
/// `stopEffects(b -> !b.getSkill().isIrreplacableBuff())`: no abnormal-type
/// list and no level ranking, just "everything that is not irreplacable".
/// Skill 4177 Cancellation, the raid-boss sweep.
///
/// The predicate is `stay_after_death` for the same reason
/// `dispel_by_slot_myself` uses it: this port folds `<irreplaceableBuff>` into
/// that field (G34 S3) and cannot tell the three source tags apart. It spares
/// marginally more than Java here — a skill with only `<stayAfterDeath>`
/// survives a cancel it would lose upstream — which is the conservative
/// direction for a buff-stripping effect, and consistent with the fn above.
pub(crate) fn dispel_all(world: &mut World, target_oid: i32) {
    dispel_all_except(world, target_oid, &[]);
}

/// [`dispel_all`] sparing the skills in `keep` (Kamaloka's newbie-buff
/// whitelist).
pub(crate) fn dispel_all_except(world: &mut World, target_oid: i32, keep: &[i32]) {
    super::suppress::forget(world, target_oid, |b| !keep.contains(&b.skill_id));
    let candidates: Vec<(i32, i32, bool)> = buffs_snapshot(world, target_oid, |b| {
        Some((b.skill_id, b.skill_level, b.passive))
    });
    let to_dispel: Vec<i32> = candidates
        .into_iter()
        // Passives never sit in Java's `_actives` list at all.
        .filter(|&(_, _, passive)| !passive)
        .filter(|&(sid, slvl, _)| {
            world
                .data
                .skill_data
                .get(sid, slvl)
                .is_some_and(|bs| !bs.stay_after_death)
        })
        .map(|(sid, _, _)| sid)
        .filter(|sid| !keep.contains(sid))
        .collect();
    for skill_id in to_dispel {
        handle_buff_expire(world, target_oid, skill_id);
    }
}

/// `DispelByCategory.instant` — the "Cancel" family (Cancellation, Cleanse,
/// Purification Field, Touch of Death): unlike the fixed-list dispels this
/// steals *whatever* is up. `BUFF` walks dances then buffs in reverse cast
/// order (Java's `getDances()`/`getBuffs()` reversed); `DEBUFF` walks
/// debuffs. Both stop once `max` buffs are collected. `ALL` is dead in Java
/// too (no shipped skill uses it) and is a no-op here.
pub(crate) fn dispel_by_category(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    slot: &DispelSlot,
    rate: i32,
    max: i32,
) {
    // `effected.isDead() || effected.isRaid()` (round 7: the raid half was
    // missing, so Cancellation stripped a raid boss's buffs).
    if is_dead(world, target_oid) || crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    let picked = cancel_steal_effects(world, target_oid, skill, slot, rate, max);
    if *slot == DispelSlot::Buff && super::suppress::is_cancel(skill) {
        super::suppress::suppress(world, target_oid, &picked);
        return;
    }
    for skill_id in picked {
        handle_buff_expire(world, target_oid, skill_id);
    }
}

/// `Formulas.calcCancelStealEffects` — the buffs `DispelByCategory` cancels
/// and `StealAbnormal` steals, as skill ids. Java collects first and checks
/// `max` after, so a `max` of 0 still takes one; a negative one makes
/// `new ArrayList<>(max)` throw, and nothing is taken.
pub(crate) fn cancel_steal_effects(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    slot: &DispelSlot,
    rate: i32,
    max: i32,
) -> Vec<i32> {
    if max < 0 {
        return Vec::new();
    }
    // `BuffInfo.getAbnormalTime()` rides along: the duration the entry landed
    // with (a config override, an `AbnormalTimeChange` reset or a stolen
    // copy's remainder), which is what `calcCancelSuccess` weighs.
    let mut candidates: Vec<(i32, i32, BuffSlot, i32)> = buffs_snapshot(world, target_oid, |b| {
        Some((b.skill_id, b.skill_level, b.slot, b.abnormal_time))
    });
    // Reverse cast order — Java's `getDances()`/`getBuffs()` reversed.
    candidates.reverse();
    let mut to_dispel: Vec<i32> = Vec::new();
    match slot {
        DispelSlot::Buff => {
            // `Formulas.calcCancelSuccess`'s only consumer of
            // `Stat.RESIST_DISPEL_BUFF` — pumped by `ResistDispelByCategory`
            // since an earlier slice but unread until now.
            let resist = world
                .objects
                .get_component::<StatModifiers>(&target_oid)
                .map(|m| {
                    data::model::stat_finalize::finalize(
                        m,
                        data::model::stats::Stat::ResistDispelBuff,
                        1.0,
                    )
                })
                .unwrap_or(1.0);
            'slots: for want in [BuffSlot::Dance, BuffSlot::Buff] {
                for &(sid, slvl, _, abnormal_time) in
                    candidates.iter().filter(|&&(_, _, s, _)| s == want)
                {
                    let Some(bs) = world.data.skill_data.get(sid, slvl) else {
                        continue;
                    };
                    if !can_be_stolen(world, bs) {
                        continue;
                    }
                    let hit = rate >= 100 || {
                        let chance = rate as f64
                            + ((skill.magic_level - bs.magic_level) as f64 * 2.0)
                            + ((abnormal_time / 120) as f64 * resist);
                        world.roll(100) < (chance as i32).clamp(25, 75)
                    };
                    if hit {
                        to_dispel.push(sid);
                        if to_dispel.len() >= max as usize {
                            break 'slots;
                        }
                    }
                }
            }
        }
        DispelSlot::Debuff => {
            for &(sid, slvl, _, _) in &candidates {
                let Some(bs) = world.data.skill_data.get(sid, slvl) else {
                    continue;
                };
                if !bs.is_debuff || !bs.can_be_dispelled {
                    continue;
                }
                if world.roll(100) <= rate {
                    to_dispel.push(sid);
                    if to_dispel.len() >= max as usize {
                        break;
                    }
                }
            }
        }
        DispelSlot::All => {}
    }
    to_dispel
}

/// Java `Skill.canBeStolen()` past the passive/toggle terms, which the
/// `Dance`/`Buff` slot filter already applies: dispellable, not `isDebuff`,
/// not `irreplaceableBuff` (folded into `stay_after_death`, as
/// [`dispel_by_slot_myself`] reads it), not a hero or GM tree skill (the GM
/// tree matched by id, where Java hashes id and level), and not static (`magicType` 2 — the scroll, potion
/// and cooking buffs) unless it is Caravan's Secret Medicine. Round 7: only
/// the first term was checked, so a Cancellation could strip a hero buff or an
/// item buff Java protects.
fn can_be_stolen(world: &World, bs: &Skill) -> bool {
    /// `CommonSkill.CARAVANS_SECRET_MEDICINE`.
    const CARAVANS_SECRET_MEDICINE: i32 = 2341;
    bs.can_be_dispelled
        && !bs.is_debuff
        && !bs.stay_after_death
        && !world
            .data
            .skill_trees
            .hero_skills()
            .contains(&(bs.id, bs.level))
        && !world.data.skill_trees.is_gm_skill(bs.id)
        && !(bs.magic_type == 2 && bs.id != CARAVANS_SECRET_MEDICINE)
}

/// `StealAbnormal.instant` — only from another player: the
/// `calcCancelStealEffects` picks move to the caster with their remaining
/// time, through the skill's own effects.
pub(crate) fn steal_abnormal(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    slot: &DispelSlot,
    rate: i32,
    max: i32,
) {
    if caster_oid == target_oid
        || !world
            .objects
            .has_component::<data::model::Player>(&target_oid)
    {
        return;
    }
    let now = world.tick;
    for skill_id in cancel_steal_effects(world, target_oid, skill, slot, rate, max) {
        let Some((level, expires_at)) = buffs_snapshot(world, target_oid, |b| {
            (b.skill_id == skill_id).then_some((b.skill_level, b.expires_at_tick))
        })
        .into_iter()
        .next() else {
            continue;
        };
        let Some(stolen) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        // `setAbnormalTime(infoToSteal.getTime())`: the seconds left.
        let remaining =
            (expires_at.saturating_sub(now) / crate::game_loop::time::TICKS_PER_SECOND) as i32;
        handle_buff_expire(world, target_oid, skill_id);
        // Java adds the stolen `BuffInfo` straight to the list, past any
        // landing roll: the self-cast form skips it the same way.
        // `applyEffectScope(GENERAL, stolen, true, true)`: instant, so a
        // stolen `MaxHp` heal tops the thief up.
        if super::apply_continuous_effects(world, caster_oid, caster_oid, &stolen, Some(remaining))
        {
            // `new BuffInfo(effected, effector, …)` — "Invert effected and
            // effector": the stolen copy's effector is the victim. Applied
            // as a self-cast above (Java adds it past every landing check),
            // then re-stamped — entry, tick chain and finish task.
            super::damage::restamp_effector(world, caster_oid, skill_id, caster_oid, target_oid);
            super::vitals::max_vital_heal(world, caster_oid, &stolen);
        }
    }
}

/// `AbnormalTimeChange.instant` — over the effected's dispellable effects
/// (debuffs only in `DEBUFF` mode), of `slots` when listed: `resetAbnormalTime`
/// to what is left plus `time` (`DIFF`) or to the full duration (`DEBUFF`).
/// A permanent one is left alone. The icons are refreshed either way.
///
/// F28: Java's `DEBUFF` mode walks `getDebuffs()` only, so Beat Extension
/// (19507) and Divine Meditation (19428), which name buff slots (the drums,
/// `SONG_WEAPON`) and leave `mode` at its default, reset nothing. The port
/// resets every effect of the listed slots in `DEBUFF` mode; with no slots
/// (Reset, 11783) it stays debuffs-only.
pub(super) fn abnormal_time_change(
    world: &mut World,
    target_oid: i32,
    slots: &[String],
    time: i32,
    debuff: bool,
) {
    use data::model::components::skills::Buffs;
    let now = world.tick;
    let picked: Vec<(i32, i32)> = world
        .objects
        .get_component::<Buffs>(&target_oid)
        .map(|b| {
            b.0.iter()
                .filter(|b| !b.passive && b.abnormal_time > 0)
                .filter(|b| slots.is_empty() || slots.contains(&b.abnormal_type))
                .filter(|b| {
                    world
                        .data
                        .skill_data
                        .get(b.skill_id, b.skill_level)
                        .is_some_and(|s| {
                            s.can_be_dispelled && (!debuff || s.is_debuff || !slots.is_empty())
                        })
                })
                .map(|b| (b.skill_id, b.effector_oid))
                .collect()
        })
        .unwrap_or_default();
    for (skill_id, effector_oid) in picked {
        let Some(expires_at_tick) = world
            .objects
            .get_component_mut::<Buffs>(&target_oid)
            .and_then(|b| {
                b.0.iter_mut()
                    .find(|b| b.skill_id == skill_id && b.effector_oid == effector_oid)
            })
            .map(|b| {
                // `getTime()`: whole seconds left.
                let left = (b.expires_at_tick.saturating_sub(now) / 10) as i32;
                b.abnormal_time = if debuff { b.abnormal_time } else { left + time };
                b.expires_at_tick = now + b.abnormal_time.max(0) as u64 * 10;
                b.expires_at_tick
            })
        else {
            continue;
        };
        world.scheduler.schedule(
            expires_at_tick,
            crate::game_loop::scheduler::ScheduledTask::BuffExpire {
                player_object_id: target_oid,
                skill_id,
                effector_oid,
            },
        );
    }
    super::icons::update_effect_icons(world, target_oid);
    super::broadcast_target_buffs(world, target_oid);
}
