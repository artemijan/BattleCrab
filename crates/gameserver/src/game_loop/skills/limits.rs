//! A buff of a pair coming off raises its Limit (up to 3); any tracked buff
//! landing re-applies the held Limits, and at level 3 removes the pair instead.
//! A Limit landing cuts its pair to a fixed total time, never lengthening; the
//! bearer is the effector of every re-application.

use crate::game_loop::skills::effects::maybe_buff_level;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::Buffs;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

pub(crate) const LIMIT_OF_AEORE: i32 = 11833;
pub(crate) const LIMIT_OF_SIGEL: i32 = 19526;
pub(crate) const LIMIT_OF_ISS: i32 = 19527;
pub(crate) const BATTLE_RHAPSODY: i32 = 11544;
pub(crate) const OVERLORDS_DIGNITY: i32 = 19439;
pub(crate) const PROTECTION_OF_FAITH: i32 = 10019;
pub(crate) const NINE_AEGIS: i32 = 10024;
pub(crate) const CELESTIAL_PROTECTION: i32 = 11758;
pub(crate) const CELESTIAL_PARTY_PROTECTION: i32 = 11759;

const LIMITS: [(i32, [i32; 2]); 3] = [
    (
        LIMIT_OF_AEORE,
        [CELESTIAL_PROTECTION, CELESTIAL_PARTY_PROTECTION],
    ),
    (LIMIT_OF_SIGEL, [PROTECTION_OF_FAITH, NINE_AEGIS]),
    (LIMIT_OF_ISS, [BATTLE_RHAPSODY, OVERLORDS_DIGNITY]),
];

fn apply_limit(world: &mut World, object_id: i32, limit: i32, level: i32) {
    if let Some(skill) = world.data.skill_data.get(limit, level).cloned() {
        crate::game_loop::skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
    }
}

/// Run once the buff is already in the bearer's list.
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
        match maybe_buff_level(world, object_id, limit) {
            None => {}
            Some(3) => {
                for buff in pair {
                    if maybe_buff_level(world, object_id, buff).is_some() {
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

/// `seconds` counts from the buff's start, so it ends at once if that is past.
/// A buff with no timer, or already no longer than that, is left alone.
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
                .saturating_sub(b.abnormal_time.to_u64() * 10);
            b.abnormal_time = seconds;
            b.expires_at_tick = (started + seconds.to_u64() * 10).max(now);
            (b.expires_at_tick, b.effector_oid)
        });
    let Some((expires_at_tick, effector_oid)) = expires else {
        return;
    };
    world.scheduler.schedule(
        expires_at_tick,
        crate::game_loop::scheduler::ScheduledTask::BuffExpire {
            player_object_id: object_id,
            skill_id,
            effector_oid,
        },
    );
    crate::game_loop::skills::effects::icons::update_effect_icons(world, object_id);
}

pub(crate) fn on_removed(world: &mut World, object_id: i32, skill_id: i32) {
    let Some(&(limit, _)) = LIMITS.iter().find(|(_, pair)| pair.contains(&skill_id)) else {
        return;
    };
    // Only a buff that started the effect exits it: Protection of Faith, whose
    // tracker is an end effect, does not. Every level carries the same effects.
    let tracks = crate::game_loop::skills::has_effect(world, skill_id, 1, |e| {
        matches!(e, SkillEffect::TrackLimitedSkill)
    });
    if !tracks {
        return;
    }
    let level = maybe_buff_level(world, object_id, limit).unwrap_or(0);
    if level < 3 {
        apply_limit(world, object_id, limit, level + 1);
    }
}
