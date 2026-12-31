//! Cancels that suppress — **not Java**: `DispelByCategory`, `DispelAll` and
//! `DispelBySlotProbability` strip a buff for good there. On this server a
//! hostile cancel switches up to [`MAX_SUPPRESSED`] buffs off for
//! [`SUPPRESS_TICKS`]; then they come back with the time they have left.
//!
//! A suppressed buff goes through the ordinary removal, so *everything* it did
//! stops (stats, flags, traits, triggers, visuals), and through the ordinary
//! landing on its return, as a stolen or restored one does. In between it
//! waits in [`SuppressedBuffs`] with its own clock running, and its owner's
//! buff bar shows it greyed out with the time until it works again.
//! Neither casting the buff anew nor dismissing it lifts the suppression, and
//! it lasts its whole time even when the buff itself runs out first. Like the
//! buffs, it stands still while its owner is logged out.
//!
//! `StealAbnormal` still moves the buff to the thief, and cleanses of debuffs
//! still remove them.

use super::continuous::{apply_continuous_effects, landing_refused};
use super::icons::update_effect_icons;
use super::ticks::{FinishType, buff_message_rows, handle_buff_finish, notify_buff_in_use};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;
use data::model::components::skills::{Buffs, SuppressedBuff, SuppressedBuffs};
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::target::{OperateType, TargetType};
use data::model::skill::{BuffSlot, Skill};

/// How long a cancelled buff stays off.
pub(crate) const SUPPRESS_TICKS: u64 = 30 * TICKS_PER_SECOND;
/// The most buffs one cancel switches off.
pub(crate) const MAX_SUPPRESSED: usize = 5;

/// Whether a dispelling skill is a hostile cancel, not a cleanse, a GM's
/// dispel or a song making room for itself.
pub(crate) fn is_cancel(skill: &Skill) -> bool {
    skill.is_bad() || matches!(skill.target_type, TargetType::Enemy | TargetType::EnemyOnly)
}

/// Switch the first [`MAX_SUPPRESSED`] of `skill_ids` off for
/// [`SUPPRESS_TICKS`].
pub(crate) fn suppress(world: &mut World, target_oid: i32, skill_ids: &[i32]) {
    let picked = &skill_ids[..skill_ids.len().min(MAX_SUPPRESSED)];
    hold(world, target_oid, picked, world.tick + SUPPRESS_TICKS);
}

/// A buff restored at login that was suppressed at logout goes off again for
/// the seconds it had left. `ran_out`: its own time was over before that, and
/// only the hold on its kind is left.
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

/// `DispelAll` (the raid bosses' Cancellation): the latest buffs, whatever
/// their type, but no debuffs, toggles or irreplaceable ones.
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

/// Drop the suppressed buffs `gone` picks: they will not come back.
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

/// A buff landing while its kind is suppressed takes the suppressed one's
/// place (unless it is weaker than one with time left) and waits out the same time: what is left of
/// the suppression does not change. False when nothing of its kind is suppressed: it lands as usual.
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

/// The suppression is over: every buff whose time has come lands again with
/// what it has left. One that may not land yet (a Block Wind Walk still holds
/// its type) keeps waiting; one whose own time ran out is gone.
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
        let left = (buff.expires_at_tick.saturating_sub(now) / TICKS_PER_SECOND) as i32;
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

/// The landing stamped the time left as the whole duration and hid the start
/// message, as for a buff restored at login: this one is the same buff still.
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
