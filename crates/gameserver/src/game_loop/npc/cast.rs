use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc, skills};
use commons::number::ToNumber;
use data::model::Player;

use crate::game_loop::net::broadcast;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::distance::{distance_2d, distance_2d_xy, distance_3d, position_of};
use crate::game_loop::world::World;
use crate::game_loop::{combat, servitor};
use data::model::components::combat::Casting;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::model::skill::Skill;
use data::npc_ai_skills::AiSkillScope;
use data::npc_data::AiType;
use network::server_packets;

use crate::game_loop::skills::cast::set_skill_reuse;
use crate::game_loop::space::position;

const SHORT_RANGE: f64 = 150.0;

pub(crate) fn try_cast(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    if world.objects.has_component::<Casting>(&npc_oid) {
        return false;
    }

    let Some(template) = npc::npc_template(world, npc_oid) else {
        return false;
    };
    let (template_id, ai_type, min_chance, max_chance) = (
        template.id,
        template.ai_type,
        template.min_skill_chance,
        template.max_skill_chance,
    );

    let Some(ai_skills) = world.data.npc_ai_skills.get(template_id).cloned() else {
        return false;
    };

    // A mage casts on every think, regardless of movement or the skill-chance
    // roll.
    let moving = world
        .objects
        .has_component::<data::model::components::space::Movement>(&npc_oid);
    let mage = ai_type == AiType::Mage;
    if !mage && (moving || !has_skill_chance(world, min_chance, max_chance)) {
        return false;
    }

    // The chance scales with the picked target's missing HP and is certain
    // below 33%.
    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::Heal, npc_oid)
        && let Some(heal_target) = skill_target_reconsider(world, npc_oid, &skill, false)
    {
        let hp_pct = hp_percent(world, heal_target);
        let heal_chance = (100.0 - hp_pct) * 1.5;
        if world.draw_chance(heal_chance)
            && cast_at(world, npc_oid, heal_target, &skill, Rung::Support)
        {
            return true;
        }
    }

    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::Buff, npc_oid)
        && let Some(buff_target) = skill_target_reconsider(world, npc_oid, &skill, true)
        && cast_at(world, npc_oid, buff_target, &skill, Rung::Support)
    {
        return true;
    }

    let target_moving = world
        .objects
        .has_component::<data::model::components::space::Movement>(&target_oid);
    if target_moving
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::Immobilize, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    if world.objects.has_component::<Casting>(&target_oid)
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::Cot, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    let dist = distance_2d(world, npc_oid, target_oid).unwrap_or(f64::MAX);
    if dist <= SHORT_RANGE
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::ShortRange, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }
    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::LongRange, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::General, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    false
}

#[derive(Clone, Copy)]
enum Rung {
    Support,
    Offensive,
}

/// The AI checks the skill against the creature it thinks about, but the cast
/// goes to what the skill's target type resolves: a `SELF` point-blank skill
/// must be cast around the caster, not on the player.
fn cast_at(world: &mut World, npc_oid: i32, selected_oid: i32, skill: &Skill, rung: Rung) -> bool {
    if !check_skill_target(world, npc_oid, selected_oid, skill) {
        return false;
    }
    match rung {
        // The helped creature stays the AI target until the next attack think.
        Rung::Support => {
            if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
                ai.target = selected_oid;
            }
        }
        Rung::Offensive => {
            if !allows_parameterized_cast(world, npc_oid, skill, selected_oid) {
                return false;
            }
        }
    }
    let Some(cast_target) = resolve_npc_cast_target(world, npc_oid, selected_oid, skill) else {
        return false;
    };
    // A monster casts no good skill at a player; debuffs with positive effect
    // points count as bad. Applies to the AI's own casts only, not scripts'.
    // The think ends either way.
    if monster_buff_on_player(world, npc_oid, cast_target, skill) {
        return true;
    }
    start_cast(world, npc_oid, cast_target, skill);
    true
}

pub(crate) fn monster_buff_on_player(
    world: &World,
    npc_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    npc::npc_template(world, npc_oid).is_some_and(data::npc_data::NpcTemplate::is_monster)
        && !(skill.is_bad() || skill.is_debuff)
        && world
            .objects
            .has_component::<data::model::Player>(&target_oid)
}

/// Checked ahead of the movement blocks and the moving/mage gate, with its own
/// skill-chance roll.
pub(crate) fn try_suicide(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    let Some(template_id) = npc::npc_id_of(world, npc_oid) else {
        return false;
    };
    let Some((min_chance, max_chance)) = world
        .data
        .npc_data
        .get(template_id)
        .map(|t| (t.min_skill_chance, t.max_skill_chance))
    else {
        return false;
    };
    let Some(ai_skills) = world.data.npc_ai_skills.get(template_id).cloned() else {
        return false;
    };
    if !ai_skills.get(AiSkillScope::Suicide).is_empty()
        && hp_percent(world, npc_oid).to_i32() < 30
        && has_skill_chance(world, min_chance, max_chance)
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::Suicide, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }
    false
}

const MAX_PARAMETERIZED_SKILL_SLOTS: i32 = 6;

const SKILL_PROBABILITY_SCALE: i32 = 10_000;

/// A skill named in a `SkillNN_ID` template slot obeys that slot's gates;
/// without a probability it is cast only if the slot also has a distance check,
/// high-HP gate or attack hint. A skill in no slot passes.
fn allows_parameterized_cast(world: &World, npc_oid: i32, skill: &Skill, target_oid: i32) -> bool {
    let Some(t) = npc::npc_template(world, npc_oid) else {
        return true;
    };
    let Some(slot) = (1..=MAX_PARAMETERIZED_SKILL_SLOTS).find(|slot| {
        t.ai_skill_params
            .get(&format!("Skill0{slot}_ID"))
            .is_some_and(|&(id, _)| id == skill.id)
    }) else {
        return true;
    };
    let param = |name: &str, default: i32| t.ai_param_i32(&format!("Skill0{slot}_{name}"), default);
    let probability = param("Probablity", 0);
    let checks_distance = param("Check_Dist", 0) == 1;
    let high_hp = param("HighHP", 0);
    if probability == 0 {
        let attack_hint =
            param("AttackSplash", 0) == 1 || param("MainAttack", 0) == 1 || param("Target", 0) > 0;
        if !checks_distance && high_hp == 0 && !attack_hint {
            return false;
        }
    } else if world.roll(SKILL_PROBABILITY_SCALE) >= probability {
        return false;
    }
    if checks_distance {
        let distance = distance_2d(world, npc_oid, target_oid)
            .unwrap_or(f64::MAX)
            .to_i64();
        if distance < i64::from(param("Dist_Min", 0))
            || distance > i64::from(param("Dist_Max", i32::MAX))
        {
            return false;
        }
    }
    if high_hp > 0 {
        let hp_source = if param("HPTarget", 0) == 1 {
            npc_oid
        } else {
            target_oid
        };
        let Some(fraction) = crate::game_loop::helpers::hp_fraction(world, hp_source) else {
            return false;
        };
        if fraction * 100.0 <= f64::from(high_hp) {
            return false;
        }
    }
    true
}

/// The random walk stops at the first buff that finds a target, even if the
/// cast is refused; with `every` (minion beside its leader) each further buff
/// is cast too.
pub(crate) fn try_idle_buff(world: &mut World, npc_oid: i32, every: bool) -> bool {
    let Some(template_id) = npc::npc_id_of(world, npc_oid) else {
        return false;
    };
    let Some(ai_skills) = world.data.npc_ai_skills.get(template_id).cloned() else {
        return false;
    };
    let mut found = false;
    for &(id, level) in ai_skills.get(AiSkillScope::Buff) {
        let Some(skill) = world.data.skill_data.get(id, level).cloned() else {
            continue;
        };
        if !check_use_conditions(world, npc_oid, &skill) {
            continue;
        }
        let Some(target) = skill_target_reconsider(world, npc_oid, &skill, true) else {
            continue;
        };
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.target = target;
        }
        if let Some(cast_target) = resolve_npc_cast_target(world, npc_oid, target, &skill) {
            start_cast(world, npc_oid, cast_target, &skill);
        }
        found = true;
        if !every {
            break;
        }
    }
    found
}

/// Skill conditions are checked only for players and owner-ordered summon
/// casts, never for monster AI or script casts.
pub(crate) fn cast_ordered_by_owner(
    world: &mut World,
    summon_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    if crate::game_loop::skills::conditions::check_cast(world, summon_oid, skill, target_oid)
        .is_err()
    {
        return false;
    }
    cast_checked(world, summon_oid, target_oid, skill)
}

fn has_skill_chance(world: &World, min: i32, max: i32) -> bool {
    let ceiling = world.draw_range(min, max);
    world.draw_chance(f64::from(ceiling))
}

fn pick(
    world: &World,
    ai_skills: &data::npc_ai_skills::NpcAiSkills,
    scope: AiSkillScope,
    npc_oid: i32,
) -> Option<Skill> {
    let bucket = ai_skills.get(scope);
    if bucket.is_empty() {
        return None;
    }
    let (id, level) = bucket[world.draw(bucket.len().to_i32()).to_usize()];
    let skill = world.data.skill_data.get(id, level)?;
    check_use_conditions(world, npc_oid, skill).then(|| skill.clone())
}

/// The only way to cast for a caller holding a skill: it applies the use
/// conditions first. Returns whether the cast started.
pub(crate) fn cast_checked(
    world: &mut World,
    npc_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    if !check_use_conditions(world, npc_oid, skill) {
        return false;
    }
    start_cast(world, npc_oid, target_oid, skill);
    true
}

pub(crate) fn cast_skill(
    world: &mut World,
    npc_oid: i32,
    target_oid: i32,
    skill_id: i32,
    level: i32,
) -> bool {
    let Some(skill) = skills::skill_by_id(world, skill_id, level) else {
        return false;
    };
    cast_checked(world, npc_oid, target_oid, &skill)
}

#[cfg(test)]
pub(crate) fn check_use_conditions_for_test(world: &World, npc_oid: i32, skill: &Skill) -> bool {
    check_use_conditions(world, npc_oid, skill)
}

pub(crate) fn check_use_conditions(world: &World, npc_oid: i32, skill: &Skill) -> bool {
    let Some(vitals) = world.objects.get_component::<Vitals>(&npc_oid) else {
        return false;
    };
    if vitals.dead || vitals.cur_mp < f64::from(skill.mp_consume) {
        return false;
    }
    if world.objects.has_component::<Casting>(&npc_oid) {
        return false;
    }
    if skill.magic_type == 1 {
        if abnormal::is_muted(world, npc_oid) {
            return false;
        }
    } else if abnormal::is_physical_muted(world, npc_oid) {
        return false;
    }
    if abnormal::is_blocked_from_actions(world, npc_oid) {
        return false;
    }
    if crate::game_loop::skills::effects::skill_use_blocked(world, npc_oid, skill) {
        return false;
    }
    if skill.fly.is_some() && super::ai::tactics::movement_disabled(world, npc_oid) {
        return false;
    }
    !skills::cast::is_reuse_locked(world, npc_oid, skill)
}

fn check_skill_target(world: &World, npc_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    let Some(vitals) = world.objects.get_component::<Vitals>(&target_oid) else {
        return false;
    };
    if vitals.dead {
        return false;
    }

    if resolve_npc_cast_target(world, npc_oid, target_oid, skill).is_none() {
        return false;
    }

    // A mob measures cast range in 3D (the player gate is 2D), with collision
    // radii.
    if skill.cast_range > 0 {
        let reach = f64::from(skill.cast_range)
            + collision_radius(world, npc_oid)
            + collision_radius(world, target_oid);
        if distance_3d(world, npc_oid, target_oid).is_none_or(|d| d > reach) {
            return false;
        }
    }

    if skill.is_continuous {
        if carries_abnormal(
            world,
            target_oid,
            &skill.abnormal_type,
            skill.abnormal_level,
        ) {
            return false;
        }
        if !(skill.is_debuff || skill.is_bad()) && is_auto_attackable_by_npc(world, target_oid) {
            return false;
        }
    }

    let heals = skill
        .effects
        .iter()
        .any(|e| matches!(e, data::model::skill::effects::SkillEffect::Heal { .. }));
    !(heals && vitals.cur_hp >= f64::from(vitals.max_hp))
}

/// A rooted mob cannot walk into range, so an out-of-range skill is dropped.
fn resolve_npc_cast_target(
    world: &World,
    npc_oid: i32,
    selected_oid: i32,
    skill: &Skill,
) -> Option<i32> {
    skills::cast::resolve_handler_target(
        world,
        npc_oid,
        selected_oid,
        skill.target_type,
        skill,
        abnormal::is_movement_disabled(world, npc_oid),
    )
}

pub(crate) fn start_cast(world: &mut World, npc_oid: i32, target_oid: i32, skill: &Skill) {
    // A moving attackable cannot cast; this is the only thing that stops a
    // running mage. [`cast_at`] still reports `true`, which ends the think.
    if world
        .objects
        .has_component::<data::model::components::space::Movement>(&npc_oid)
        && npc::npc_template(world, npc_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }

    // Attackables never get here moving; this pins a casting servitor or pet.
    super::ai::stop_npc(world, npc_oid);

    if skill.magic_type == 1 {
        servitor::recharge_spiritshots(world, npc_oid);
    }
    let Some((tx, ty, tz)) = position_of(world, target_oid) else {
        return;
    };
    let Some((cx, cy, cz)) = position_of(world, npc_oid) else {
        return;
    };

    let Some(combat) = world
        .objects
        .get_component::<data::model::components::stats::CombatStats>(&npc_oid)
    else {
        return;
    };
    let factor = if skill.magic_type == 1 {
        (f64::from(combat.m_atk_spd.max(1)) / 333.0).max(0.01)
    } else {
        (f64::from(combat.p_atk_spd.max(1)) / 300.0).max(0.01)
    };
    let hit_ms = if skill.magic_type == 2 || skill.magic_type == 4 || skill.magic_type == 21 {
        skill.hit_time
    } else {
        (f64::from(skill.hit_time) / factor).to_i32()
    };
    let cool_ms = data::model::formulas::timing::skill_time_at_speed(
        combat,
        skill,
        f64::from(skill.cool_time),
    );

    let heading = data::model::movement::calculate_heading(f64::from(tx - cx), f64::from(ty - cy));
    if let Some(pos) = world.objects.get_component_mut::<Position>(&npc_oid) {
        pos.heading = heading;
    }

    if !skill.without_action {
        crate::game_loop::skills::effects::control::stop_effects_on_action(world, npc_oid);
    }

    // Only the initial MP is consumed here; `mp_consume` is charged at landing,
    // so charging it now would bill twice.
    if skill.mp_initial_consume > 0 {
        crate::game_loop::helpers::spend_mp(world, npc_oid, f64::from(skill.mp_initial_consume));
    }

    let reuse_delay = set_skill_reuse(world, npc_oid, skill);

    let action_id = if servitor::owner_of(world, npc_oid).is_some() {
        world.data.action_data.skill_action_id(skill.id)
    } else {
        -1
    };
    if !skill.not_broadcastable
        && let Some(region) = position::region_cell_of(world, npc_oid)
    {
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::magic_skill_use_with_action(
                (npc_oid, cx, cy, cz),
                (target_oid, tx, ty, tz),
                skill.id,
                skill.level,
                hit_ms,
                reuse_delay,
                skill.reuse_delay_group,
                action_id,
                None,
            ),
        );
    }

    let seq = {
        let ai = world
            .objects
            .get_component_mut::<data::model::npc::NpcAi>(&npc_oid);
        match ai {
            Some(ai) => {
                ai.cast_seq += 1;
                ai.cast_seq
            }
            None => return,
        }
    };
    crate::game_loop::skills::cast::begin_cast(
        world, npc_oid, target_oid, skill, seq, hit_ms, 0, cool_ms,
    );
}

fn collision_radius(world: &World, oid: i32) -> f64 {
    combat::combatant(world, oid).map_or(0.0, |c| c.collision_radius)
}

/// `100.0` when unavailable, so heal and self-buff gates decline rather than
/// fire blind.
fn hp_percent(world: &World, oid: i32) -> f64 {
    crate::game_loop::helpers::hp_fraction(world, oid).map_or(100.0, |f| f * 100.0)
}

fn carries_abnormal(world: &World, oid: i32, abnormal_type: &str, level: i32) -> bool {
    !matches!(abnormal_type, "" | "NONE")
        && abnormal::has_abnormal_at_least(world, oid, abnormal_type, level)
}

/// Good skills are limited to faction mates and the caster, or a healer mob
/// would heal the player fighting it. A heal picks the lowest HP percentage.
fn skill_target_reconsider(
    world: &World,
    npc_oid: i32,
    skill: &Skill,
    inside_cast_range: bool,
) -> Option<i32> {
    let is_bad = if skill.is_continuous {
        skill.is_debuff
    } else {
        skill.is_bad()
    };

    if is_bad {
        let candidates: Vec<i32> = world
            .objects
            .get_component::<AggroList>(&npc_oid)
            .map_or_default(|a| a.0.keys().copied().collect());
        let valid: Vec<i32> = candidates
            .into_iter()
            .filter(|&oid| check_skill_target(world, npc_oid, oid, skill))
            .collect();
        return pick_random(world, &valid);
    }

    let range = if inside_cast_range {
        f64::from(skill.cast_range) + collision_radius(world, npc_oid)
    } else {
        2000.0
    };

    let mut valid: Vec<i32> = faction_mates_in_range(world, npc_oid, range)
        .into_iter()
        .filter(|&oid| check_skill_target(world, npc_oid, oid, skill))
        .collect();
    if check_skill_target(world, npc_oid, npc_oid, skill) {
        valid.push(npc_oid);
    }
    if valid.is_empty() {
        return None;
    }

    if skill
        .effects
        .iter()
        .any(|e| matches!(e, data::model::skill::effects::SkillEffect::Heal { .. }))
    {
        return valid
            .into_iter()
            .min_by(|&a, &b| hp_percent(world, a).total_cmp(&hp_percent(world, b)));
    }
    pick_random(world, &valid)
}

fn pick_random(world: &World, candidates: &[i32]) -> Option<i32> {
    match candidates.len() {
        0 => None,
        n => Some(candidates[world.draw(n.to_i32()).to_usize()]),
    }
}

fn faction_mates_in_range(world: &World, npc_oid: i32, range: f64) -> Vec<i32> {
    let Some(template_id) = npc::npc_id_of(world, npc_oid) else {
        return Vec::new();
    };
    let (Some(mine), Some(pos), Some(region)) = (
        world.data.npc_data.get(template_id),
        maybe_position(world, npc_oid),
        position::region_cell_of(world, npc_oid),
    ) else {
        return Vec::new();
    };
    if mine.clans.is_empty() {
        return Vec::new();
    }

    world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&other| other != npc_oid)
        .filter(|&other| {
            world
                .objects
                .get_component::<Vitals>(&other)
                .is_some_and(|v| !v.dead)
                && world
                    .objects
                    .get_component::<Position>(&other)
                    .is_some_and(|p| {
                        let d = distance_2d_xy(p.x, p.y, pos.x, pos.y);
                        d <= range
                    })
                && world
                    .objects
                    .get_component::<data::model::npc::Npc>(&other)
                    .and_then(|n| world.data.npc_data.get(n.npc_id))
                    .is_some_and(|theirs| mine.shares_clan_with(theirs))
        })
        .collect()
}

fn is_auto_attackable_by_npc(world: &World, target_oid: i32) -> bool {
    world.has::<Player>(target_oid)
}

pub(crate) fn cast_from_npc(
    world: &mut World,
    npc_object_id: i32,
    target_oid: i32,
    (skill_id, skill_level): (i32, i32),
) {
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, skill_level) else {
        tracing::warn!("NPC cast: skill {skill_id}/{skill_level} missing from skill data.");
        return;
    };
    crate::game_loop::skills::cast::trigger_cast(world, npc_object_id, target_oid, skill);
}
