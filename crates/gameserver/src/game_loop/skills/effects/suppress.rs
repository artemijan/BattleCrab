//! A hostile cancel does not strip buffs for good: it switches up to
//! [`MAX_SUPPRESSED`] of them off for [`SUPPRESS_TICKS`], then they return with
//! the time they had left. Recasting or dismissing does not lift this, and the
//! clock stands still while the owner is logged out.

use super::continuous::{apply_continuous_effects, landing_refused};
use super::icons::update_effect_icons;
use super::ticks::{FinishType, buff_message_rows, handle_buff_finish, notify_buff_in_use};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::{Buffs, SuppressedBuff, SuppressedBuffs};
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::target::{OperateType, TargetType};
use data::model::skill::{BuffSlot, Skill};

pub(crate) const SUPPRESS_TICKS: u64 = 30 * TICKS_PER_SECOND;
pub(crate) const MAX_SUPPRESSED: usize = 5;

pub(crate) fn is_cancel(skill: &Skill) -> bool {
    skill.is_bad() || matches!(skill.target_type, TargetType::Enemy | TargetType::EnemyOnly)
}

pub(crate) fn suppress(world: &mut World, target_oid: i32, skill_ids: &[i32]) {
    let picked = &skill_ids[..skill_ids.len().min(MAX_SUPPRESSED)];
    hold(world, target_oid, picked, world.tick + SUPPRESS_TICKS);
}

/// `ran_out`: the buff's own time ended before logout, so only the hold on its
/// kind is left.
pub(super) fn resume(world: &mut World, target_oid: i32, skill_id: i32, secs: i32, ran_out: bool) {
    let now = world.tick;
    let until_tick = now + secs.to_u64() * TICKS_PER_SECOND;
    hold(world, target_oid, &[skill_id], until_tick);
    if ran_out
        && let Some(s) = world
            .objects
            .get_component_mut::<SuppressedBuffs>(&target_oid)
        && let Some(entry) = s.0.iter_mut().find(|s| s.buff.skill_id == skill_id)
    {
        entry.buff.expires_at_tick = now;
    }
}

fn hold(world: &mut World, target_oid: i32, skill_ids: &[i32], until_tick: u64) {
    let mut held: Vec<SuppressedBuff> = Vec::new();
    for &skill_id in skill_ids {
        let Some(buff) = world
            .objects
            .get_component::<Buffs>(&target_oid)
            .and_then(|b| b.0.iter().find(|b| b.skill_id == skill_id).cloned())
        else {
            continue;
        };
        handle_buff_finish(world, target_oid, skill_id, FinishType::Suppressed);
        held.push(SuppressedBuff { buff, until_tick });
    }
    if held.is_empty() {
        return;
    }
    match world
        .objects
        .get_component_mut::<SuppressedBuffs>(&target_oid)
    {
        Some(s) => s.0.extend(held),
        None => {
            world
                .objects
                .add_components(&target_oid, SuppressedBuffs(held));
        }
    }
    schedule_return(world, target_oid, until_tick);
    update_effect_icons(world, target_oid);
}

pub(crate) fn suppress_all(world: &mut World, target_oid: i32) {
    let mut picked = super::buffs_snapshot(world, target_oid, |b| {
        let is_buff = matches!(b.slot, BuffSlot::Buff | BuffSlot::Dance | BuffSlot::Trigger);
        let keeps = world
            .data
            .skill_data
            .get(b.skill_id, b.skill_level)
            .is_none_or(|s| s.stay_after_death || s.is_debuff);
        (!b.passive && is_buff && !keeps).then_some(b.skill_id)
    });
    picked.reverse();
    suppress(world, target_oid, &picked);
}

pub(crate) fn forget(world: &mut World, object_id: i32, gone: impl Fn(&ActiveBuff) -> bool) {
    if let Some(s) = world
        .objects
        .get_component_mut::<SuppressedBuffs>(&object_id)
    {
        let before = s.0.len();
        s.0.retain(|s| !gone(&s.buff));
        if s.0.len() != before {
            update_effect_icons(world, object_id);
        }
    }
}

/// A buff landing while its kind is suppressed takes that one's place, unless
/// weaker than one with time left, and waits out the same time. False when
/// nothing of its kind is suppressed.
pub(super) fn joins_suppressed(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    buff: &ActiveBuff,
) -> bool {
    if skill.is_debuff || skill.is_bad() || skill.operate_type == OperateType::Toggle {
        return false;
    }
    let now = world.tick;
    let Some(entry) = world
        .objects
        .get_component_mut::<SuppressedBuffs>(&target_oid)
        .and_then(|s| {
            s.0.iter_mut().find(|s| {
                s.buff.skill_id == buff.skill_id
                    || (buff.abnormal_type != "NONE" && s.buff.abnormal_type == buff.abnormal_type)
            })
        })
    else {
        return false;
    };
    let ran_out = entry.buff.expires_at_tick <= now;
    if ran_out || buff.abnormal_level >= entry.buff.abnormal_level {
        entry.buff = buff.clone();
        update_effect_icons(world, target_oid);
    }
    true
}

/// A buff that may not land yet keeps waiting; one whose own time ran out is
/// gone.
pub(crate) fn give_back(world: &mut World, object_id: i32) {
    let now = world.tick;
    let Some(s) = world
        .objects
        .get_component_mut::<SuppressedBuffs>(&object_id)
    else {
        return;
    };
    let (due, waiting): (Vec<_>, Vec<_>) = s.0.drain(..).partition(|entry| entry.until_tick <= now);
    s.0 = waiting;
    let mut blocked: Vec<SuppressedBuff> = Vec::new();
    for mut entry in due {
        let buff = &entry.buff;
        let permanent = buff.expires_at_tick == u64::MAX;
        let left = (buff.expires_at_tick.saturating_sub(now) / TICKS_PER_SECOND).to_i32();
        let skill = crate::game_loop::skills::skill_variant(
            world,
            buff.skill_id,
            buff.skill_level,
            buff.sub_level,
        )
        .cloned();
        let Some(skill) = skill.filter(|_| permanent || left > 0) else {
            continue;
        };
        if landing_refused(world, object_id, object_id, &skill) {
            entry.until_tick = now + TICKS_PER_SECOND;
            blocked.push(entry);
            continue;
        }
        let remaining = (!permanent).then_some(left);
        if apply_continuous_effects(world, object_id, object_id, &skill, remaining) {
            let effector = buff.effector_oid;
            super::damage::restamp_effector(world, object_id, skill.id, object_id, effector);
            keep_duration(world, object_id, buff);
            if let Some(row) = buff_message_rows(world, object_id)
                .into_iter()
                .find(|r| r.0 == skill.id && r.5 == effector && r.2)
            {
                notify_buff_in_use(world, object_id, row, true);
            }
        }
    }
    if let Some(next) = blocked.first().map(|b| b.until_tick) {
        if let Some(s) = world
            .objects
            .get_component_mut::<SuppressedBuffs>(&object_id)
        {
            s.0.extend(blocked);
        }
        schedule_return(world, object_id, next);
    }
    update_effect_icons(world, object_id);
}

fn keep_duration(world: &mut World, object_id: i32, was: &ActiveBuff) {
    if let Some(b) = world
        .objects
        .get_component_mut::<Buffs>(&object_id)
        .and_then(|b| {
            b.0.iter_mut()
                .find(|b| b.skill_id == was.skill_id && b.effector_oid == was.effector_oid)
        })
    {
        b.abnormal_time = was.abnormal_time;
        b.hide_start_message = was.hide_start_message;
    }
}

fn schedule_return(world: &mut World, object_id: i32, at_tick: u64) {
    world
        .scheduler
        .schedule(at_tick, ScheduledTask::SuppressedBuffsReturn { object_id });
}
