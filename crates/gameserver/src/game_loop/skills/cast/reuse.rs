//! The reuse (cooldown) gate: check and set, keyed by shared reuse groups.

use crate::game_loop::helpers::send_sm_and_action_failed;
use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::model::skill::Skill;
use crate::model::skill::target::OperateType;
use crate::network::server_packets;
use crate::scheduler::ms_to_ticks;
use crate::world::World;
/// Java `Player.useMagic`'s `isSkillDisabled` branch, the reuse half: `true`
/// means the skill is off cooldown. A cooling skill is refused with the
/// remaining-time line (h/m/s while a reuse timestamp runs, SM 48 for a bare
/// `disableSkill` lock) and `ActionFailed`.
///
/// J, fixed: Java's comment says "Don't send packet for Raise/Focus Shield if
/// Final Ultimate Defense is active", but its condition sends the line *only*
/// for those two shields (and only without 10017), so every other skill was
/// refused silently. The port does what the comment means: the line goes out
/// for every skill except Focus Shield (10020) and Raise Shield (10021) while
/// Final Ultimate Defense (10017) is on.
pub(crate) fn check_skill_reuse(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &Skill,
) -> bool {
    use server_packets::{SmParam, sm_ids};

    let timestamp = live_timestamp(world, object_id, skill).copied();
    if timestamp.is_none() && !disable_locked(world, object_id, skill) {
        return true;
    }
    // "Don't send packet for Raise/Focus Shield if Final Ultimate Defense is
    // active." J, fixed: Java's condition reads `FUD == null && (10020 ||
    // 10021)`, so it tells *only* the two shields, and only without FUD —
    // every other skill on reuse answers with a bare `ActionFailed`. The
    // port tells every skill but the two shields under FUD, as the comment
    // means.
    let tells = !(matches!(skill.id, 10020 | 10021)
        && crate::game_loop::abnormal::has_buff(world, object_id, 10017));
    if !tells {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return false;
    }
    let name_param = SmParam::SkillName {
        id: skill.id,
        level: skill.level,
    };
    let Some(crate::model::SkillReuse { until_tick, .. }) = timestamp else {
        send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::S1_IS_NOT_AVAILABLE_AT_THIS_TIME_BEING_PREPARED_FOR_REUSE,
            &[name_param],
        );
        return false;
    };
    // `(int) (getSkillRemainingReuseTime(...) / 1000)`, then h/m/s.
    let remaining = ((until_tick - world.tick) * 100 / 1000) as i32;
    let (hours, minutes, seconds) = (remaining / 3600, (remaining % 3600) / 60, remaining % 60);
    if hours > 0 {
        send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THERE_ARE_S2_HR_S3_MIN_AND_S4_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
            &[
                name_param,
                SmParam::Int(hours),
                SmParam::Int(minutes),
                SmParam::Int(seconds),
            ],
        );
    } else if minutes > 0 {
        send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THERE_ARE_S2_MIN_S3_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
            &[name_param, SmParam::Int(minutes), SmParam::Int(seconds)],
        );
    } else {
        send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
            &[name_param, SmParam::Int(seconds)],
        );
    }
    false
}

/// Registers a skill's cooldown (Java `Player.addTimeStamp`), skipped when
/// trivially short (`> 10` ms, like Java). Shared by `start_casting` and the
/// `ItemSkills` item handler (immediate-effect items never enter
/// `start_casting`).
///
/// Returns the delay as `startCasting` computed it — the reuse rates applied,
/// 100 on a Skill Mastery proc — which is what its `MagicSkillUse` tells the
/// client to show on the skill bar.
pub(crate) fn set_skill_reuse(world: &mut World, object_id: i32, skill: &Skill) -> i32 {
    // Java gates on the **computed** delay (`getReuseTime`), not the raw one,
    // so a −99 % Super Haste can take a skill under the 10 ms floor and out of
    // the cooldown map entirely.
    let mut reuse_delay =
        crate::game_loop::skills::effects::reuse_time_for(world, object_id, skill);
    if reuse_delay <= 10 {
        return reuse_delay;
    }
    // `Formulas.calcSkillMastery` — Skill Mastery (330 STR / 331 INT) and
    // Focus Skill Mastery (334, the rate multiplier). On a proc the cooldown
    // collapses to 100 ms and the caster is told (G34 S4).
    //
    // Java's exclusions: a **static** skill and anything that is not
    // `operateType A1` are never mastered — so it fires on ordinary active
    // skills only, not on toggles or buffs (A2). The third,
    // `getReferenceItemId() == 0`, reads `.referenceId`, which nothing on this
    // dist sets: it never excludes, and a skill that consumes an item (a
    // reagent) is mastered like any other.
    if reuse_delay > 10
        && skill.magic_type != 2
        // `OperateType::Active` collapses A1 and A2, and `is_continuous` is
        // exactly the A2..A6/DA2..DA5 family — so `Active && !is_continuous`
        // is A1, which is what Java's `getOperateType() == A1` demands.
        && skill.operate_type == OperateType::Active
        && !skill.is_continuous
        && crate::game_loop::skills::effects::calc_skill_mastery(world, object_id)
    {
        reuse_delay = 100;
        send_sm_bare_to_player(
            world,
            object_id,
            server_packets::sm_ids::A_SKILL_IS_READY_TO_BE_USED_AGAIN,
        );
    }
    let until_tick = world.tick + ms_to_ticks(reuse_delay);
    // `reuses_mut` attaches the map when it is missing — without it this write
    // was a silent no-op on an NPC and `npc_cast`'s check, which treats an
    // absent component as "ready", always passed: NPC skill cooldowns never
    // applied at all and a mob could re-cast as fast as its AI ticked.
    if let Some(reuses) = crate::game_loop::helpers::reuses_mut(world, object_id) {
        reuses.0.insert(
            skill.reuse_key(),
            crate::model::SkillReuse {
                skill_level: skill.level,
                until_tick,
                total_ms: reuse_delay,
            },
        );
    }
    reuse_delay
}

/// The live `_reuseTimeStampsSkills` entry — Java `hasSkillReuse`.
fn live_timestamp<'w>(
    world: &'w World,
    object_id: i32,
    skill: &Skill,
) -> Option<&'w crate::model::SkillReuse> {
    world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&object_id)
        .and_then(|r| r.0.get(&skill.reuse_key()))
        .filter(|r| r.until_tick > world.tick)
}

/// Java `Creature.hasSkillReuse` — a live reuse timestamp, not counting a
/// `disableSkill` lock.
pub(crate) fn has_skill_reuse(world: &World, object_id: i32, skill: &Skill) -> bool {
    live_timestamp(world, object_id, skill).is_some()
}

/// Java `Player.addTimeStamp(skill, reuse)` with a delay given outright: the
/// reuse entry, no `SkillCoolTime`.
pub(crate) fn add_time_stamp(world: &mut World, object_id: i32, skill: &Skill, delay_ms: i32) {
    let until_tick = world.tick + ms_to_ticks(delay_ms);
    if let Some(reuses) = crate::game_loop::helpers::reuses_mut(world, object_id) {
        reuses.0.insert(
            skill.reuse_key(),
            crate::model::SkillReuse {
                skill_level: skill.level,
                until_tick,
                total_ms: delay_ms,
            },
        );
    }
}

/// A live `_disabledSkills` lock (see [`disable_skill`]).
fn disable_locked(world: &World, object_id: i32, skill: &Skill) -> bool {
    world
        .objects
        .get_component::<crate::model::components::skills::DisabledSkills>(&object_id)
        .and_then(|d| d.0.get(&skill.reuse_key()))
        .is_some_and(|&until| until > world.tick)
}

/// The tail of Java `Creature.isSkillDisabled` — a live reuse timestamp or a
/// live `disableSkill` lock.
pub(crate) fn is_reuse_locked(world: &World, object_id: i32, skill: &Skill) -> bool {
    live_timestamp(world, object_id, skill).is_some() || disable_locked(world, object_id, skill)
}

/// Java `Creature.isSkillDisabled(skill)`.
pub(crate) fn is_skill_disabled(world: &World, object_id: i32, skill: &Skill) -> bool {
    is_disabled_by_state(world, object_id, skill) || is_reuse_locked(world, object_id, skill)
}

/// The legs of `isSkillDisabled` that come before the reuse lookup: skills
/// locked outright; a stun, sleep or paralysis, which a `canCastWhileDisabled`
/// skill ignores; and `CONDITIONAL_BLOCK_ACTIONS`, under which even such a
/// skill must be on the blocking effect's whitelist.
pub(crate) fn is_disabled_by_state(world: &World, object_id: i32, skill: &Skill) -> bool {
    let all_locked = world
        .objects
        .has_component::<crate::model::components::combat::SkillsDisabled>(&object_id);
    if all_locked {
        return true;
    }
    if !crate::game_loop::abnormal::is_blocked_from_actions(world, object_id) {
        return false;
    }
    !skill.can_cast_while_disabled || refused_by_conditional_block(world, object_id, skill.id)
}

/// `isAffected(CONDITIONAL_BLOCK_ACTIONS) && !isBlockedActionsAllowedSkill(skill)`.
///
/// On a raid `BlockActions.onStart` returns before `addBlockActionsAllowedSkill`,
/// so the flag still counts but nothing is whitelisted: every skill is refused.
fn refused_by_conditional_block(world: &World, object_id: i32, skill_id: i32) -> bool {
    use crate::model::skill::effects::SkillEffect;
    let raid = crate::game_loop::npc::is_raid_npc(world, object_id);
    let mut conditional = false;
    for held in crate::game_loop::skills::effects::triggers::started_skills(world, object_id) {
        for effect in &held.effects {
            if let SkillEffect::BlockActions { allowed_skills } = effect
                && !allowed_skills.is_empty()
            {
                if !raid && allowed_skills.contains(&skill_id) {
                    return false;
                }
                conditional = true;
            }
        }
    }
    conditional
}

/// Java `Creature.disableSkill(skill, delay)` — the `_disabledSkills` half of a
/// cooldown on its own, with no timestamp, no `SkillCoolTime` and nothing
/// persisted. A non-positive delay locks the skill for good.
pub(crate) fn disable_skill(world: &mut World, object_id: i32, skill: &Skill, delay_ms: i32) {
    use crate::model::components::skills::DisabledSkills;
    let until = if delay_ms > 0 {
        world.tick + ms_to_ticks(delay_ms)
    } else {
        u64::MAX
    };
    if !world.objects.has_component::<DisabledSkills>(&object_id) {
        world
            .objects
            .add_components(&object_id, DisabledSkills::default());
    }
    if let Some(d) = world
        .objects
        .get_component_mut::<DisabledSkills>(&object_id)
    {
        d.0.insert(skill.reuse_key(), until);
    }
}

/// `Creature.getKnownSkill(id)`: a player's book (and option skills), or an
/// NPC's template skill list.
fn known_skill(world: &World, object_id: i32, skill_id: i32) -> Option<Skill> {
    let level = super::known_skill_level(world, object_id, skill_id).or_else(|| {
        crate::game_loop::npc::npc_template(world, object_id).and_then(|t| {
            t.skill_list
                .iter()
                .find(|&&(id, _)| id == skill_id)
                .map(|&(_, level)| level)
        })
    })?;
    crate::game_loop::skills::skill_by_id(world, skill_id, level)
}

/// `DisableSkill.onStart`: every listed skill the effected knows is locked
/// with no end (`disableSkill(skill, 0)`).
pub(crate) fn disable_known_skills(world: &mut World, object_id: i32, skill_ids: &[i32]) {
    for &id in skill_ids {
        if let Some(skill) = known_skill(world, object_id, id) {
            disable_skill(world, object_id, &skill, 0);
        }
    }
}

/// `DisableSkill.onExit`: `enableSkill` on each — the lock goes, and a
/// player's reuse timestamp stays (`enableSkill(skill, false)`). It lifts
/// any `disableSkill` lock on that reuse key, not just its own.
pub(crate) fn enable_known_skills(world: &mut World, object_id: i32, skill_ids: &[i32]) {
    use crate::model::components::skills::DisabledSkills;
    for &id in skill_ids {
        let Some(skill) = known_skill(world, object_id, id) else {
            continue;
        };
        if let Some(d) = world
            .objects
            .get_component_mut::<DisabledSkills>(&object_id)
        {
            d.0.remove(&skill.reuse_key());
        }
    }
}

/// `ReuseSkillById.instant`: the effector player's known `skill_id` has its
/// running cooldown cut by `amount` ms (a cooldown already over is left
/// alone), or with `amount <= 0` cleared together with any `disableSkill`
/// lock. Either way that sends `SkillCoolTime`.
pub(crate) fn reuse_skill_by_id(world: &mut World, effector: i32, skill_id: i32, amount: i32) {
    use crate::model::components::skills::{DisabledSkills, Reuses, SkillBook};
    if !world
        .objects
        .has_component::<crate::model::Player>(&effector)
    {
        return;
    }
    let Some(level) = world
        .objects
        .get_component::<SkillBook>(&effector)
        .and_then(|b| b.0.get(&skill_id).copied())
    else {
        return;
    };
    let Some(key) = world
        .data
        .skill_data
        .get(skill_id, level)
        .map(|s| s.reuse_key())
    else {
        return;
    };
    let now = world.tick;
    if amount > 0 {
        let Some(reuse) = world
            .objects
            .get_component_mut::<Reuses>(&effector)
            .and_then(|r| r.0.get_mut(&key))
            .filter(|r| r.until_tick > now)
        else {
            return;
        };
        let remaining = ((reuse.until_tick - now) * 100) as i32;
        let cut = (remaining - amount).max(0);
        reuse.until_tick = now + ms_to_ticks(cut);
        reuse.total_ms = cut;
    } else {
        if let Some(r) = world.objects.get_component_mut::<Reuses>(&effector) {
            r.0.remove(&key);
        }
        if let Some(d) = world.objects.get_component_mut::<DisabledSkills>(&effector) {
            d.0.remove(&key);
        }
    }
    if let Some(reuses) = world.objects.get_component::<Reuses>(&effector) {
        let packet = server_packets::skill_cool_time(reuses, now, &world.data.skill_data);
        crate::game_loop::helpers::send_to_player(world, effector, packet);
    }
}
