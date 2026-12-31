use super::buffs_snapshot;
use super::handle_buff_expire;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::skill::BuffSlot;
use data::model::skill::Skill;
use data::model::skill::effects::DispelSlot;
/// The list carries no levels, so every level of a listed abnormal goes.
/// Irreplaceable buffs are spared.
pub(crate) fn dispel_by_slot_myself(world: &mut World, target_oid: i32, dispel: &[String]) {
    let candidates: Vec<(i32, i32)> =
        buffs_snapshot(world, target_oid, |b| Some((b.skill_id, b.skill_level)));
    let to_dispel: Vec<i32> = candidates
        .into_iter()
        .filter(|&(sid, slvl)| {
            world
                .data
                .skill_data
                .get(sid, slvl)
                .is_some_and(|bs| !bs.stay_after_death && dispel.contains(&bs.abnormal_type))
        })
        .map(|(sid, _)| sid)
        .collect();
    for skill_id in to_dispel {
        handle_buff_expire(world, target_oid, skill_id);
    }
}

/// Irreplaceable buffs are folded into `stay_after_death`, so this also spares
/// skills that only stay after death.
pub(crate) fn dispel_all(world: &mut World, target_oid: i32) {
    dispel_all_except(world, target_oid, &[]);
}

pub(crate) fn dispel_all_except(world: &mut World, target_oid: i32, keep: &[i32]) {
    super::suppress::forget(world, target_oid, |b| !keep.contains(&b.skill_id));
    let candidates: Vec<(i32, i32, bool)> = buffs_snapshot(world, target_oid, |b| {
        Some((b.skill_id, b.skill_level, b.passive))
    });
    let to_dispel: Vec<i32> = candidates
        .into_iter()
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

pub(crate) fn dispel_by_category(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    slot: DispelSlot,
    rate: i32,
    max: i32,
) {
    if is_dead(world, target_oid) || crate::game_loop::npc::is_raid_npc(world, target_oid) {
        return;
    }
    let picked = cancel_steal_effects(world, target_oid, skill, slot, rate, max);
    if slot == DispelSlot::Buff && super::suppress::is_cancel(skill) {
        super::suppress::suppress(world, target_oid, &picked);
        return;
    }
    for skill_id in picked {
        handle_buff_expire(world, target_oid, skill_id);
    }
}

/// A `max` of 0 still takes one buff, because the limit is checked after
/// collecting; a negative `max` takes nothing.
pub(crate) fn cancel_steal_effects(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    slot: DispelSlot,
    rate: i32,
    max: i32,
) -> Vec<i32> {
    if max < 0 {
        return Vec::new();
    }
    let mut candidates: Vec<(i32, i32, BuffSlot, i32)> = buffs_snapshot(world, target_oid, |b| {
        Some((b.skill_id, b.skill_level, b.slot, b.abnormal_time))
    });
    candidates.reverse();
    let mut to_dispel: Vec<i32> = Vec::new();
    match slot {
        DispelSlot::Buff => {
            let resist_buff = data::model::stats::Stat::ResistDispelBuff;
            let resist = crate::game_loop::helpers::stat_value(world, target_oid, resist_buff, 1.0);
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
                        let chance = f64::from(rate)
                            + (f64::from(skill.magic_level - bs.magic_level) * 2.0)
                            + (f64::from(abnormal_time / 120) * resist);
                        world.roll(100) < chance.to_i32().clamp(25, 75)
                    };
                    if hit {
                        to_dispel.push(sid);
                        if to_dispel.len() >= max.to_usize() {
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
                    if to_dispel.len() >= max.to_usize() {
                        break;
                    }
                }
            }
        }
        DispelSlot::All => {}
    }
    to_dispel
}

fn can_be_stolen(world: &World, bs: &Skill) -> bool {
    const CARAVANS_SECRET_MEDICINE: i32 = 2341;
    !(!bs.can_be_dispelled
        || bs.is_debuff
        || bs.stay_after_death
        || world
            .data
            .skill_trees
            .hero_skills()
            .contains(&(bs.id, bs.level))
        || world.data.skill_trees.is_gm_skill(bs.id)
        || bs.magic_type == 2 && bs.id != CARAVANS_SECRET_MEDICINE)
}

pub(crate) fn steal_abnormal(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    slot: DispelSlot,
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
        let remaining =
            (expires_at.saturating_sub(now) / crate::game_loop::time::TICKS_PER_SECOND).to_i32();
        handle_buff_expire(world, target_oid, skill_id);
        if super::apply_continuous_effects(world, caster_oid, caster_oid, &stolen, Some(remaining))
        {
            // The stolen copy's effector is the victim, so after the self-cast
            // its entry, tick chain and finish task are re-stamped.
            super::damage::restamp_effector(world, caster_oid, skill_id, caster_oid, target_oid);
            super::vitals::max_vital_heal(world, caster_oid, &stolen);
        }
    }
}

/// With listed `slots`, `DEBUFF` mode resets every effect in them, buffs too;
/// with none it resets debuffs only. Permanent effects are left alone.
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
        .map_or_default(|b| {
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
        });
    for (skill_id, effector_oid) in picked {
        let Some(expires_at_tick) = world
            .objects
            .get_component_mut::<Buffs>(&target_oid)
            .and_then(|b| {
                b.0.iter_mut()
                    .find(|b| b.skill_id == skill_id && b.effector_oid == effector_oid)
            })
            .map(|b| {
                let left = (b.expires_at_tick.saturating_sub(now) / 10).to_i32();
                b.abnormal_time = if debuff {
                    b.abnormal_time
                } else {
                    left.saturating_add(time)
                };
                b.expires_at_tick = now + b.abnormal_time.to_u64() * 10;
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
