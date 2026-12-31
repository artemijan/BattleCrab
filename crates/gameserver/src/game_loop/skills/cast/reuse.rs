use crate::game_loop::helpers::send_sm_and_action_failed;
use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::skill::Skill;
use data::model::skill::target::OperateType;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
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
    // Every skill on reuse gets the line except Focus Shield and Raise Shield
    // under Final Ultimate Defense.
    let tells = !(matches!(skill.id, 10020 | 10021)
        && crate::game_loop::skills::abnormal::has_buff(world, object_id, 10017));
    if !tells {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return false;
    }
    let name_param = skill.name_param();
    let Some(data::model::SkillReuse { until_tick, .. }) = timestamp else {
        send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::S1_IS_NOT_AVAILABLE_AT_THIS_TIME_BEING_PREPARED_FOR_REUSE,
            &[name_param],
        );
        return false;
    };
    let remaining = ((until_tick - world.tick) * 100 / 1000).to_i32();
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

/// A delay of 10 ms or less registers no cooldown. Returns the delay
/// `MagicSkillUse` shows on the skill bar.
pub(crate) fn set_skill_reuse(world: &mut World, object_id: i32, skill: &Skill) -> i32 {
    // The floor applies to the computed delay, so reuse reduction can drop a
    // skill out of the cooldown map.
    let mut reuse_delay =
        crate::game_loop::skills::effects::reuse_time_for(world, object_id, skill);
    if reuse_delay <= 10 {
        return reuse_delay;
    }
    // Only A1 (active, not continuous) non-static skills are mastered.
    if reuse_delay > 10
        && skill.magic_type != 2
        && skill.operate_type == OperateType::Active
        && !skill.is_continuous
        && crate::game_loop::skills::effects::rolls::calc_skill_mastery(world, object_id)
    {
        reuse_delay = 100;
        send_sm_bare_to_player(
            world,
            object_id,
            server_packets::sm_ids::A_SKILL_IS_READY_TO_BE_USED_AGAIN,
        );
    }
    add_time_stamp(world, object_id, skill, reuse_delay);
    reuse_delay
}

fn live_timestamp<'w>(
    world: &'w World,
    object_id: i32,
    skill: &Skill,
) -> Option<&'w data::model::SkillReuse> {
    let reuses = world.comp_opt::<data::model::components::skills::Reuses>(object_id)?;
    let reuse = reuses.0.get(&skill.reuse_key())?;
    (reuse.until_tick > world.tick).then_some(reuse)
}

pub(crate) fn has_skill_reuse(world: &World, object_id: i32, skill: &Skill) -> bool {
    live_timestamp(world, object_id, skill).is_some()
}

pub(crate) fn add_time_stamp(world: &mut World, object_id: i32, skill: &Skill, delay_ms: i32) {
    let until_tick = world.tick + ms_to_ticks(delay_ms);
    // `reuses_mut` attaches the map if missing, so NPC cooldowns are recorded
    // too.
    if let Some(reuses) = crate::game_loop::helpers::reuses_mut(world, object_id) {
        reuses.0.insert(
            skill.reuse_key(),
            data::model::SkillReuse {
                skill_level: skill.level,
                until_tick,
                total_ms: delay_ms,
            },
        );
    }
}

fn disable_locked(world: &World, object_id: i32, skill: &Skill) -> bool {
    world
        .comp_opt::<data::model::components::skills::DisabledSkills>(object_id)
        .and_then(|d| d.0.get(&skill.reuse_key()))
        .is_some_and(|&until| until > world.tick)
}

pub(crate) fn is_reuse_locked(world: &World, object_id: i32, skill: &Skill) -> bool {
    live_timestamp(world, object_id, skill).is_some() || disable_locked(world, object_id, skill)
}

pub(crate) fn is_skill_disabled(world: &World, object_id: i32, skill: &Skill) -> bool {
    is_disabled_by_state(world, object_id, skill) || is_reuse_locked(world, object_id, skill)
}

pub(crate) fn is_disabled_by_state(world: &World, object_id: i32, skill: &Skill) -> bool {
    let all_locked = world
        .objects
        .has_component::<data::model::components::combat::SkillsDisabled>(&object_id);
    if all_locked {
        return true;
    }
    if !crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id) {
        return false;
    }
    !skill.can_cast_while_disabled || refused_by_conditional_block(world, object_id, skill.id)
}

/// On a raid nothing is whitelisted, so every skill is refused.
fn refused_by_conditional_block(world: &World, object_id: i32, skill_id: i32) -> bool {
    use data::model::skill::effects::SkillEffect;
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

/// Not persisted. A non-positive delay locks the skill for good.
pub(crate) fn disable_skill(world: &mut World, object_id: i32, skill: &Skill, delay_ms: i32) {
    use data::model::components::skills::DisabledSkills;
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

pub(crate) fn disable_known_skills(world: &mut World, object_id: i32, skill_ids: &[i32]) {
    for &id in skill_ids {
        if let Some(skill) = known_skill(world, object_id, id) {
            disable_skill(world, object_id, &skill, 0);
        }
    }
}

/// Lifts any `disableSkill` lock on the reuse key, not only its own; a player's
/// reuse timestamp stays.
pub(crate) fn enable_known_skills(world: &mut World, object_id: i32, skill_ids: &[i32]) {
    use data::model::components::skills::DisabledSkills;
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

/// `amount <= 0` clears the cooldown and any lock.
pub(crate) fn reuse_skill_by_id(world: &mut World, effector: i32, skill_id: i32, amount: i32) {
    use data::model::components::skills::{DisabledSkills, Reuses, SkillBook};
    if !world
        .objects
        .has_component::<data::model::Player>(&effector)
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
        .map(data::model::skill::Skill::reuse_key)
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
        let remaining = ((reuse.until_tick - now) * 100).to_i32();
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
