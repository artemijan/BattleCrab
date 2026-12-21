//! `TrackLimitedSkill` and `LimitSkill` — the Limit debuffs that wear down
//! the invincibility buffs cast back to back.
//!
//! Each of three buff pairs has a 60-second Limit debuff (levels 1–3):
//! Celestial Protection / Celestial Party Protection with Limit of Aeore,
//! Protection of Faith / Nine Aegis with Limit of Sigel, and Battle Rhapsody /
//! Overlord's Dignity with Limit of Iss.
//! - A pair buff ending (`TrackLimitedSkill.onExit`, any finish) raises its
//!   Limit by one, up to 3.
//! - Any `TrackLimitedSkill` buff landing (`onStart`; Battle Prelude too)
//!   re-applies each Limit the bearer holds at its level. At level 3 it
//!   removes that Limit's pair instead, the new buff included.
//! - A Limit landing (`LimitSkill.onStart`) cuts its pair's buffs to a fixed
//!   total time: Aeore 1–2 to 5 s; Sigel and Iss 1 to 24 s, 2 to 6 s.
//!
//! Protection of Faith declares its `TrackLimitedSkill` in `<endEffects>`,
//! where Java never starts a continuous effect, so only Nine Aegis raises
//! Limit of Sigel; Protection of Faith is still cut and removed by it.
//!
//! F35: Java keeps the Limit levels in fields of the effect object, which is
//! one per skill template and so shared by every creature: a buff ending on
//! one player raises the Limit from whatever level the last bearer anywhere
//! started with. The port reads the bearer's own Limit at exit.
//!
//! F36: Celestial Protection carries `DebuffBlock`, and its flag is still up
//! when its `onExit` re-applies the Limit, so Java refuses a Limit from any
//! caster but the bearer: Celestial cast on someone else never builds Limit
//! of Aeore. The port re-applies as the bearer, so it always builds.
//!
//! F37: the cuts are fixed totals written for 30-second buffs ("decrease by
//! 20%" is a flat 24 s), so Limit of Sigel 1 *lengthens* the 15-second
//! Protection of Faith and Nine Aegis to 24 s. The port never lengthens.
//!
//! Java re-applies a Limit with `applyEffects(effector, effected)` from the
//! buff's caster; the port's buff keeps no caster, so the bearer is the
//! effector of both re-applications.

use crate::model::components::skills::Buffs;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::world::World;

pub(crate) const LIMIT_OF_AEORE: i32 = 11833;
pub(crate) const LIMIT_OF_SIGEL: i32 = 19526;
pub(crate) const LIMIT_OF_ISS: i32 = 19527;
pub(crate) const BATTLE_RHAPSODY: i32 = 11544;
pub(crate) const OVERLORDS_DIGNITY: i32 = 19439;
pub(crate) const PROTECTION_OF_FAITH: i32 = 10019;
pub(crate) const NINE_AEGIS: i32 = 10024;
pub(crate) const CELESTIAL_PROTECTION: i32 = 11758;
pub(crate) const CELESTIAL_PARTY_PROTECTION: i32 = 11759;

/// Each Limit and the pair it wears down, in Java's tracking order.
const LIMITS: [(i32, [i32; 2]); 3] = [
    (
        LIMIT_OF_AEORE,
        [CELESTIAL_PROTECTION, CELESTIAL_PARTY_PROTECTION],
    ),
    (LIMIT_OF_SIGEL, [PROTECTION_OF_FAITH, NINE_AEGIS]),
    (LIMIT_OF_ISS, [BATTLE_RHAPSODY, OVERLORDS_DIGNITY]),
];

fn held_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Buffs>(&object_id)
        .and_then(|b| b.0.iter().find(|b| b.skill_id == skill_id))
        .map(|b| b.skill_level)
}

fn apply_limit(world: &mut World, object_id: i32, limit: i32, level: i32) {
    if let Some(skill) = world.data.skill_data.get(limit, level).cloned() {
        crate::game_loop::skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
    }
}

/// The landing tail of a buff: `TrackLimitedSkill.onStart` and
/// `LimitSkill.onStart`, run once the buff is in the bearer's list, as Java's
/// `addActive` has it before `initializeEffects`.
pub(crate) fn on_landed(world: &mut World, object_id: i32, skill: &Skill) {
    for effect in &skill.effects {
        match effect {
            SkillEffect::TrackLimitedSkill => track(world, object_id),
            SkillEffect::LimitSkill => limit_landed(world, object_id, skill.id, skill.level),
            _ => {}
        }
    }
}

fn track(world: &mut World, object_id: i32) {
    for (limit, pair) in LIMITS {
        match held_level(world, object_id, limit) {
            None => {}
            Some(3) => {
                for buff in pair {
                    if held_level(world, object_id, buff).is_some() {
                        crate::game_loop::skills::effects::handle_buff_expire(
                            world, object_id, buff,
                        );
                    }
                }
            }
            Some(level) => apply_limit(world, object_id, limit, level),
        }
    }
}

fn limit_landed(world: &mut World, object_id: i32, limit: i32, level: i32) {
    let seconds = match (limit, level) {
        (LIMIT_OF_AEORE, 1 | 2) => 5,
        (LIMIT_OF_SIGEL | LIMIT_OF_ISS, 1) => 24,
        (LIMIT_OF_SIGEL | LIMIT_OF_ISS, 2) => 6,
        _ => return,
    };
    let Some(&(_, pair)) = LIMITS.iter().find(|(l, _)| *l == limit) else {
        return;
    };
    for buff in pair {
        set_total_time(world, object_id, buff, seconds);
    }
}

/// `BuffInfo.setAbnormalTime(seconds)`: the finish task counts seconds from
/// the start, so the buff now ends `seconds` after it began — at once if that
/// is past. A buff with no timer, or already no longer than that, is left
/// alone (F37).
fn set_total_time(world: &mut World, object_id: i32, skill_id: i32, seconds: i32) {
    let now = world.tick;
    let expires = world
        .objects
        .get_component_mut::<Buffs>(&object_id)
        .and_then(|b| b.0.iter_mut().find(|b| b.skill_id == skill_id))
        .filter(|b| b.abnormal_time > seconds && b.expires_at_tick != u64::MAX)
        .map(|b| {
            let started = b
                .expires_at_tick
                .saturating_sub(b.abnormal_time as u64 * 10);
            b.abnormal_time = seconds;
            b.expires_at_tick = (started + seconds as u64 * 10).max(now);
            b.expires_at_tick
        });
    let Some(expires_at_tick) = expires else {
        return;
    };
    world.scheduler.schedule(
        expires_at_tick,
        crate::scheduler::ScheduledTask::BuffExpire {
            player_object_id: object_id,
            skill_id,
        },
    );
    if let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) {
        let pkt = crate::network::enter_world::abnormal_status_update(buffs, now);
        crate::game_loop::helpers::send_to_player(world, object_id, pkt);
        crate::game_loop::olympiad::stadium::send_effects_to_observers(world, object_id);
    }
}

/// `TrackLimitedSkill.onExit`: a pair buff that came off raises its Limit.
pub(crate) fn on_removed(world: &mut World, object_id: i32, skill_id: i32) {
    let Some(&(limit, _)) = LIMITS.iter().find(|(_, pair)| pair.contains(&skill_id)) else {
        return;
    };
    // Only a buff that started the effect exits it: not Protection of Faith,
    // whose tracker is END-scope. Every level carries the same effects.
    let tracks = world.data.skill_data.get(skill_id, 1).is_some_and(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::TrackLimitedSkill))
    });
    if !tracks {
        return;
    }
    let level = held_level(world, object_id, limit).unwrap_or(0);
    if level < 3 {
        apply_limit(world, object_id, limit, level + 1);
    }
}
