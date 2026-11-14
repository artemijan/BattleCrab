//! The category/slot dispel family, extracted from the `apply_skill_effects`
//! match. The fixed-list variants (`DispelBySlot`/`DispelBySlotProbability`)
//! live in `skills::instant` with the rest of the delegated one-liners.

use super::buffs_snapshot;
use super::handle_buff_expire;
use crate::game_loop::helpers::is_dead;
use crate::model::components::stats::StatModifiers;
use crate::model::skill::BuffSlot;
use crate::model::skill::Skill;
use crate::model::skill::effects::DispelSlot;
use crate::world::World;
/// `DispelBySkillId.instant`: nothing on a dead target, then
/// `stopSkillEffects(REMOVED, skillId)`. Below 100 `rate` rolls the
/// level-based `Formulas.calcCancelSuccess(rate, caster, target)`, and Java
/// returns on a *success*, so a high chance protects the buff. Kept as written.
pub(crate) fn dispel_by_skill_id(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_id: i32,
    rate: i32,
) {
    if is_dead(world, target_oid) {
        return;
    }
    if rate < 100 {
        let resist = world
            .objects
            .get_component::<StatModifiers>(&target_oid)
            .map(|m| {
                crate::model::stat_finalize::finalize(
                    m,
                    crate::model::stats::Stat::ResistDispelBuff,
                    1.0,
                )
            })
            .unwrap_or(1.0);
        let level_gap =
            super::creature_level(world, caster_oid) - super::creature_level(world, target_oid);
        let chance = (f64::from(rate) + f64::from(level_gap * 2) + resist) as i32;
        if world.roll(100) < chance {
            return;
        }
    }
    super::expire_buffs_where(world, target_oid, |_, b| b.skill_id == skill_id);
}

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
///
/// Nothing on a dead or raid target. The plain cancel leaves a picked
/// `STAT_SKILL` family buff on; with `CancelReturn` every pick goes and the
/// give-back skips those types, so they are lost (Java quirk, kept).
pub(crate) fn dispel_by_category(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    slot: &DispelSlot,
    rate: i32,
    max: i32,
) {
    if is_dead(world, target_oid) || crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    let returns = cancel_returns(world, caster_oid, target_oid);
    let picked = cancel_steal_effects(world, target_oid, skill, slot, rate, max);
    let canceled: Vec<(i32, i32, i32, u64)> = picked
        .iter()
        .flat_map(|&sid| {
            buffs_snapshot(world, target_oid, |b| {
                (b.skill_id == sid).then(|| return_entry(b))
            })
        })
        .collect();
    for &(skill_id, ..) in &canceled {
        let stat_skill = buffs_snapshot(world, target_oid, |b| {
            (b.skill_id == skill_id)
                .then(|| STAT_SKILL_ABNORMALS.contains(&b.abnormal_type.as_str()))
        })
        .first()
        .copied()
        .unwrap_or(false);
        if !returns && stat_skill {
            continue;
        }
        handle_buff_expire(world, target_oid, skill_id);
    }
    if returns {
        let back = canceled
            .into_iter()
            .filter(|&(sid, lvl, ..)| {
                world
                    .data
                    .skill_data
                    .get(sid, lvl)
                    .is_none_or(|s| !STAT_SKILL_ABNORMALS.contains(&s.abnormal_type.as_str()))
            })
            .collect();
        schedule_cancel_return(world, target_oid, back);
    }
}

/// `DispelBySlotProbability.instant`: nothing on a raid target. The listed
/// abnormal types, less the `STAT_SKILL` family the constructor drops, go
/// with `rate`% each. Java's predicate rolls before it checks the type, so
/// every active effect that is not irreplaceable costs a roll.
///
/// The irreplaceable test is `stay_after_death`, as in [`dispel_all`].
/// The target's `ResistDispelBuff` is not read: Java reads it only in
/// `Formulas.calcCancelSuccess`.
pub(crate) fn dispel_by_slot_probability(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    dispel: &[String],
    rate: i32,
) {
    if crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    let returns = cancel_returns(world, caster_oid, target_oid);
    let candidates: Vec<(i32, i32, i32, u64, bool)> = buffs_snapshot(world, target_oid, |b| {
        let (sid, lvl, time, expires) = return_entry(b);
        let listed = dispel.contains(&b.abnormal_type)
            && !STAT_SKILL_ABNORMALS.contains(&b.abnormal_type.as_str());
        (!b.passive).then_some((sid, lvl, time, expires, listed))
    });
    let mut canceled = Vec::new();
    for (sid, lvl, time, expires, listed) in candidates {
        let irreplaceable = world
            .data
            .skill_data
            .get(sid, lvl)
            .is_some_and(|s| s.stay_after_death);
        if irreplaceable {
            continue;
        }
        if world.roll(100) < rate && listed {
            canceled.push((sid, lvl, time, expires));
        }
    }
    for &(skill_id, ..) in &canceled {
        handle_buff_expire(world, target_oid, skill_id);
    }
    if returns {
        schedule_cancel_return(world, target_oid, canceled);
    }
}

/// The `DispelAll` effect: [`dispel_all`], or with `CancelReturn` every
/// active effect (debuffs and irreplaceable ones too, Java's
/// `stopSkillEffects` over `getEffects()`), each given back later.
pub(crate) fn dispel_all_effect(world: &mut World, caster_oid: i32, target_oid: i32) {
    if !cancel_returns(world, caster_oid, target_oid) {
        dispel_all(world, target_oid);
        return;
    }
    let canceled: Vec<(i32, i32, i32, u64)> =
        buffs_snapshot(world, target_oid, |b| (!b.passive).then(|| return_entry(b)));
    for &(skill_id, ..) in &canceled {
        handle_buff_expire(world, target_oid, skill_id);
    }
    schedule_cancel_return(world, target_oid, canceled);
}

/// The `STAT_SKILL` family the cancel effects leave alone.
const STAT_SKILL_ABNORMALS: [&str; 12] = [
    "STAT_SKILL",
    "POWER_STAT",
    "STAT_SKILL_COMBAT",
    "STAT_SKILL_PDEF",
    "STAT_SKILL_MDEF",
    "STAT_SKILL_PATK",
    "STAT_SKILL_MATK",
    "STAT_SKILL_STR",
    "STAT_SKILL_DEX",
    "STAT_SKILL_INT",
    "STAT_SKILL_WIT",
    "STAT_SKILL_CON",
];

/// `CancelReturnConfig`'s gates, in Java's order: on at all; not a player's
/// cancel with `ReturnPlayer` off, nor a monster's or raid's with
/// `ReturnMonster` off; not on a player in an Olympiad match unless
/// `ReturnPlayerOlys`.
fn cancel_returns(world: &World, caster_oid: i32, target_oid: i32) -> bool {
    let cfg = &world.cfg.cancel_return;
    if !cfg.enabled {
        return false;
    }
    let is_player = |oid: i32| world.objects.has_component::<crate::model::Player>(&oid);
    let caster_mob = crate::game_loop::npc::npc_template(world, caster_oid)
        .is_some_and(|t| t.is_monster() || t.is_raid());
    if (is_player(caster_oid) && !cfg.player) || (caster_mob && !cfg.mob) {
        return false;
    }
    !(!cfg.player_olys
        && is_player(target_oid)
        && crate::game_loop::olympiad::in_match(world, target_oid))
}

/// What the give-back needs of a canceled buff.
fn return_entry(b: &crate::model::skill::active_buff::ActiveBuff) -> (i32, i32, i32, u64) {
    (
        b.skill_id,
        b.skill_level,
        b.abnormal_time,
        b.expires_at_tick,
    )
}

/// `ThreadPool.schedule(..., TIME_TO_RETURN)`, when anything was canceled.
fn schedule_cancel_return(world: &mut World, target_oid: i32, buffs: Vec<(i32, i32, i32, u64)>) {
    if buffs.is_empty() {
        return;
    }
    let at = world.tick + crate::scheduler::ms_to_ticks(world.cfg.cancel_return.time_ms);
    world.scheduler.schedule(
        at,
        crate::scheduler::ScheduledTask::CancelReturn {
            object_id: target_oid,
            buffs,
        },
    );
}

/// The give-back. Java's `effected.asPlayer()` is the player or a summon's
/// owner and `null` for any other NPC, whose task then throws: only a player
/// or summon gets anything, and only while its player is online and it is
/// alive. Each canceled skill with time left (`abnormalTime` less the whole
/// seconds since it landed) that the target is not affected by again is
/// re-applied on itself with that time.
///
/// Java's `applyEffects` would also rerun the skill's start effects; the
/// port reapplies the continuous ones, as `StealAbnormal` does.
pub(crate) fn on_cancel_return(world: &mut World, object_id: i32, buffs: &[(i32, i32, i32, u64)]) {
    let is_player = |oid: i32| world.objects.has_component::<crate::model::Player>(&oid);
    let online = is_player(object_id)
        || crate::game_loop::servitor::owner_of(world, object_id).is_some_and(is_player);
    if !online || is_dead(world, object_id) {
        return;
    }
    let now = world.tick;
    let tps = crate::game_loop::time::TICKS_PER_SECOND;
    for &(skill_id, level, abnormal_time, expires_at) in buffs {
        if abnormal_time <= 0 || expires_at <= now {
            continue;
        }
        let left = (expires_at - now).div_ceil(tps) as i32;
        let affected =
            !buffs_snapshot(world, object_id, |b| (b.skill_id == skill_id).then_some(()))
                .is_empty();
        if affected {
            continue;
        }
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        super::apply_continuous_effects(world, object_id, object_id, &skill, Some(left), false);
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
    let mut candidates: Vec<(i32, i32, BuffSlot)> = buffs_snapshot(world, target_oid, |b| {
        Some((b.skill_id, b.skill_level, b.slot))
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
                    crate::model::stat_finalize::finalize(
                        m,
                        crate::model::stats::Stat::ResistDispelBuff,
                        1.0,
                    )
                })
                .unwrap_or(1.0);
            'slots: for want in [BuffSlot::Dance, BuffSlot::Buff] {
                for &(sid, slvl, _) in candidates.iter().filter(|&&(_, _, s)| s == want) {
                    let Some(bs) = world.data.skill_data.get(sid, slvl) else {
                        continue;
                    };
                    // `canBeStolen()`: passive/toggle/debuff are already
                    // excluded by the `Dance`/`Buff` slot filter above; an
                    // irreplaceable buff, a hero or GM skill, and a static
                    // skill (but Caravan's Secret Medicine 2341) are out too.
                    let skills = &world.data.skill_trees;
                    if !bs.can_be_dispelled
                        || bs.irreplaceable_buff
                        || skills.is_hero_skill(sid)
                        || skills.is_gm_skill(sid)
                        || (bs.magic_type == 2 && sid != 2341)
                    {
                        continue;
                    }
                    let hit = rate >= 100 || {
                        let chance = rate as f64
                            + ((skill.magic_level - bs.magic_level) as f64 * 2.0)
                            + ((bs.abnormal_time / 120) as f64 * resist);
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
            for &(sid, slvl, _) in &candidates {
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

/// The abnormal types `StealAbnormal` picks but leaves where they are:
/// the `STAT_SKILL` family and these two.
const UNSTEALABLE_EXTRA: [&str; 2] = ["CHANGEBODY", "BUFF_SPECIAL_CLASS"];

/// `StealAbnormal.instant` — only from another player: the
/// `calcCancelStealEffects` picks move to the caster with their remaining
/// time, through the skill's own effects. A pick of an unstealable abnormal
/// type stays on the target.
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
            .has_component::<crate::model::Player>(&target_oid)
    {
        return;
    }
    let now = world.tick;
    for skill_id in cancel_steal_effects(world, target_oid, skill, slot, rate, max) {
        let Some((level, abnormal_type, expires_at)) = buffs_snapshot(world, target_oid, |b| {
            (b.skill_id == skill_id)
                .then(|| (b.skill_level, b.abnormal_type.clone(), b.expires_at_tick))
        })
        .into_iter()
        .next() else {
            continue;
        };
        if STAT_SKILL_ABNORMALS.contains(&abnormal_type.as_str())
            || UNSTEALABLE_EXTRA.contains(&abnormal_type.as_str())
        {
            continue;
        }
        let Some(stolen) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        // `setAbnormalTime(infoToSteal.getTime())`: the seconds left.
        let remaining =
            (expires_at.saturating_sub(now) / crate::game_loop::time::TICKS_PER_SECOND) as i32;
        handle_buff_expire(world, target_oid, skill_id);
        // Java adds the stolen `BuffInfo` straight to the list, past any
        // landing roll: the self-cast form skips it the same way.
        super::apply_continuous_effects(
            world,
            caster_oid,
            caster_oid,
            &stolen,
            Some(remaining),
            false,
        );
    }
}

/// `AbnormalTimeChange.instant` — over the effected's dispellable effects
/// (debuffs only in `DEBUFF` mode), of `slots` when listed: `resetAbnormalTime`
/// to what is left plus `time` (`DIFF`) or to the full duration (`DEBUFF`).
/// A permanent one is left alone. The icons are refreshed either way.
pub(super) fn abnormal_time_change(
    world: &mut World,
    target_oid: i32,
    slots: &[String],
    time: i32,
    debuff: bool,
) {
    use crate::model::components::skills::Buffs;
    let now = world.tick;
    let picked: Vec<i32> = world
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
                        .is_some_and(|s| s.can_be_dispelled && (!debuff || s.is_debuff))
                })
                .map(|b| b.skill_id)
                .collect()
        })
        .unwrap_or_default();
    for skill_id in picked {
        let Some(expires_at_tick) = world
            .objects
            .get_component_mut::<Buffs>(&target_oid)
            .and_then(|b| b.0.iter_mut().find(|b| b.skill_id == skill_id))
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
            crate::scheduler::ScheduledTask::BuffExpire {
                player_object_id: target_oid,
                skill_id,
            },
        );
    }
    super::damage::send_effect_icons(world, target_oid);
    super::broadcast_target_buffs(world, target_oid);
}
