use crate::game_loop::combat::DamageHit;
use crate::game_loop::skills::{has_effect, skill_by_id};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::Buffs;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::skill::effects::{AttackerType, DamageTrigger, SkillEffect};
use data::model::skill::target::TargetType;

pub(crate) mod call_skill;
pub(crate) mod listeners;

fn known_buffs(buffs: &Buffs) -> Vec<(i32, i32)> {
    buffs
        .0
        .iter()
        .filter(|a| !a.passive)
        .map(|a| (a.skill_id, a.skill_level))
        .collect()
}

fn chance_misses(world: &World, chance: i32) -> bool {
    chance < 100 && world.roll(100) > chance
}

/// System casts (curses, grade penalties, crafting, transforms) are not the
/// bearer acting, so magic-type triggers ignore them.
const COMMON_SKILL_IDS: [i32; 42] = [
    4215, 4515, 246, 247, 4289, 325, 5965, 2025, 5182, 3630, 3631, 5074, 5075, 2139, 6209, 6213,
    172, 194, 239, 248, 617, 1320, 1405, 2341, 14571, 19034, 19035, 32117, 32119, 32120, 32122,
    19009, 17192, 17943, 17966, 6054, 4270, 6201, 6202, 6203, 18103, 5103,
];

/// `target` is the cast's own target for a real cast, and the trigger's target
/// for a triggered one.
pub(crate) fn fire_magic_type_triggers(
    world: &mut World,
    caster: i32,
    target: i32,
    cast_skill: &Skill,
) {
    let listeners: Vec<SkillEffect> = started_skills(world, caster)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| {
            matches!(
                e,
                SkillEffect::TriggerSkillByMagicType { .. }
                    | SkillEffect::TriggerSkillBySkill { .. }
            )
        })
        .collect();
    for effect in listeners {
        if let SkillEffect::TriggerSkillBySkill { .. } = effect {
            fire_by_skill(world, caster, target, cast_skill, &effect);
            continue;
        }
        let SkillEffect::TriggerSkillByMagicType {
            magic_types,
            chance,
            skill_id,
            skill_level,
            skill_level_scale_to,
            target_type,
            replace,
        } = effect
        else {
            continue;
        };
        if chance == 0 || skill_id == 0 || skill_level == 0 || magic_types.is_empty() {
            continue;
        }
        if crate::game_loop::skills::cast::target_state(world, target).is_none() {
            continue;
        }
        if !magic_types.contains(&cast_skill.magic_type) {
            continue;
        }
        if chance_misses(world, chance) {
            continue;
        }
        let Some((base, resolved)) =
            skill_and_target(world, (skill_id, skill_level), caster, target, target_type)
        else {
            continue;
        };
        if COMMON_SKILL_IDS.contains(&cast_skill.id) {
            continue;
        }
        let held = (skill_level_scale_to > 0)
            .then(|| crate::game_loop::skills::effects::maybe_buff_level(world, resolved, skill_id))
            .flatten();
        let fired = match held {
            None => base,
            Some(have) => {
                let Some(stepped) =
                    skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1))
                else {
                    continue;
                };
                let held_disabled = skill_by_id(world, skill_id, have).is_some_and(|h| {
                    crate::game_loop::skills::cast::is_skill_disabled(world, caster, &h)
                });
                if held_disabled {
                    if replace && have == skill_level_scale_to {
                        super::handle_buff_finish(
                            world,
                            resolved,
                            skill_id,
                            super::FinishType::Silent,
                        );
                    }
                    continue;
                }
                stepped
            }
        };
        // With `replace`, the target's copy comes off silently first, or the
        // cast is refused as a non-upgrade instead of restarting it.
        if replace && !crate::game_loop::skills::cast::is_skill_disabled(world, caster, &fired) {
            super::handle_buff_finish(world, resolved, skill_id, super::FinishType::Silent);
        }
        crate::game_loop::skills::cast::trigger_cast(world, caster, resolved, fired);
    }
}

fn fire_by_skill(
    world: &mut World,
    caster: i32,
    target: i32,
    cast_skill: &Skill,
    effect: &SkillEffect,
) {
    let &SkillEffect::TriggerSkillBySkill {
        cast_skill_id,
        cast_skill_level,
        chance,
        skill_id,
        skill_level,
        skill_level_scale_to,
        target_type,
        replace,
    } = effect
    else {
        return;
    };
    if chance == 0 || skill_id == 0 || skill_level == 0 || cast_skill_id == 0 {
        return;
    }
    if cast_skill_id != cast_skill.id
        || (cast_skill_level > 0 && cast_skill_level != cast_skill.level)
    {
        return;
    }
    if crate::game_loop::skills::cast::target_state(world, target).is_none() {
        return;
    }
    if chance_misses(world, chance) {
        return;
    }
    let Some(base) = skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        caster,
        target,
        target_type,
        &base,
        false,
    ) else {
        return;
    };
    let held = (skill_level_scale_to > 0)
        .then(|| crate::game_loop::skills::effects::maybe_buff_level(world, resolved, skill_id))
        .flatten();
    let fired = match held {
        None => base,
        Some(have) => {
            let Some(stepped) = skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1))
            else {
                return;
            };
            let held_disabled = skill_by_id(world, skill_id, have).is_some_and(|h| {
                crate::game_loop::skills::cast::is_skill_disabled(world, caster, &h)
            });
            if held_disabled {
                if replace && have == skill_level_scale_to {
                    super::handle_buff_finish(world, resolved, skill_id, super::FinishType::Silent);
                }
                return;
            }
            stepped
        }
    };
    // Removed unconditionally, unlike the magic-type trigger, or the time is
    // not renewed at max level.
    if replace {
        super::handle_buff_finish(world, resolved, skill_id, super::FinishType::Silent);
    }
    crate::game_loop::skills::cast::trigger_cast(world, caster, resolved, fired);
}

pub(crate) fn started_skills(world: &World, oid: i32) -> Vec<Skill> {
    use data::model::components::skills::{ClanSkills, OptionSkills, SkillBook};
    use data::model::skill::target::OperateType;

    let mut out: Vec<Skill> = world
        .objects
        .get_component::<Buffs>(&oid)
        .map_or_default(known_buffs)
        .into_iter()
        .filter_map(|(id, level)| skill_by_id(world, id, level))
        .collect();

    let mut held: Vec<(i32, i32)> = Vec::new();
    if let Some(book) = world.objects.get_component::<SkillBook>(&oid) {
        held.extend(book.0.iter().map(|(&id, &lvl)| (id, lvl)));
        if let Some(c) = world.objects.get_component::<ClanSkills>(&oid) {
            held.extend(c.0.iter().map(|(&id, &lvl)| (id, lvl)));
        }
        if let Some(o) = world.objects.get_component::<OptionSkills>(&oid) {
            held.extend(o.0.iter().map(|(&id, &lvl)| (id, lvl)));
        }
    } else if let Some(t) = crate::game_loop::npc::npc_template(world, oid) {
        held.extend(t.skill_list.iter().copied());
    }
    held.sort_unstable();
    // A passive whose `<passiveConditions>` fail does not listen through its
    // trigger effects.
    let target = crate::game_loop::skills::conditions::passive_target(world, oid);
    out.extend(held.into_iter().filter_map(|(id, level)| {
        world
            .data
            .skill_data
            .get(id, level)
            .filter(|s| s.operate_type == OperateType::Passive)
            .filter(|s| {
                crate::game_loop::skills::conditions::passive_stat_gate(world, oid, target, s)
            })
            .cloned()
    }));
    out
}

pub(crate) fn fire_kill_triggers(world: &mut World, killer: i32, victim: i32) {
    let listeners: Vec<SkillEffect> = started_skills(world, killer)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByKill { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByKill {
            chance,
            skill_id,
            skill_level,
            victim_type,
        } = effect
        else {
            continue;
        };
        if chance == 0 || skill_id == 0 || skill_level == 0 {
            continue;
        }
        if world.roll(100) > chance {
            continue;
        }
        if !attacker_type_matches(world, victim, victim_type) {
            continue;
        }
        let Some(skill) = skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        crate::game_loop::skills::cast::trigger_cast(world, killer, killer, skill);
    }
}

pub(crate) fn fire_avoid_triggers(world: &mut World, attacker: i32, dodger: i32) {
    let listeners: Vec<SkillEffect> = started_skills(world, dodger)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByAvoid { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByAvoid {
            chance,
            skill_id,
            skill_level,
            target_type,
            skill_level_scale_to,
        } = effect
        else {
            continue;
        };
        if chance == 0 || skill_id == 0 || skill_level == 0 {
            continue;
        }
        if chance_misses(world, chance) {
            continue;
        }
        let Some((base, resolved)) = skill_and_target(
            world,
            (skill_id, skill_level),
            dodger,
            attacker,
            target_type,
        ) else {
            continue;
        };
        let held = (skill_level_scale_to > 0)
            .then(|| crate::game_loop::skills::effects::maybe_buff_level(world, resolved, skill_id))
            .flatten();
        let fired = match held {
            None => base,
            Some(have) => match skill_by_id(world, skill_id, skill_level_scale_to.min(have + 1)) {
                Some(stepped) => stepped,
                None => continue,
            },
        };
        crate::game_loop::skills::cast::trigger_cast(world, attacker, resolved, fired);
    }
}

fn skill_and_target(
    world: &World,
    (skill_id, skill_level): (i32, i32),
    bearer: i32,
    selected: i32,
    target_type: TargetType,
) -> Option<(Skill, i32)> {
    use crate::game_loop::skills::cast::resolve_handler_target;
    let skill = skill_by_id(world, skill_id, skill_level)?;
    let target = resolve_handler_target(world, bearer, selected, target_type, &skill, false)?;
    Some((skill, target))
}

fn damage_trigger_target(
    world: &World,
    trigger: &DamageTrigger,
    bearer: i32,
    selected: i32,
) -> Option<i32> {
    use crate::game_loop::skills::cast::resolve_handler_target;
    let skill = targeting_skill(world, trigger)?;
    resolve_handler_target(world, bearer, selected, trigger.target_type, &skill, false)
}

fn attacker_type_matches(world: &World, oid: i32, wanted: AttackerType) -> bool {
    match wanted {
        AttackerType::Creature => true,
        AttackerType::Playable => crate::game_loop::helpers::is_playable(world, oid),
        AttackerType::Player => world
            .objects
            .get_component::<data::model::Player>(&oid)
            .is_some(),
        AttackerType::Attackable => {
            crate::game_loop::npc::npc_template(world, oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
            // A summon is an NPC entity here but does not count as attackable.
            && !crate::game_loop::helpers::is_playable(world, oid)
        }
    }
}

fn attacker_level_fits(world: &World, oid: i32, trigger: &DamageTrigger) -> bool {
    let level = super::creature_level(world, oid);
    level >= trigger.min_attacker_level && level <= trigger.max_attacker_level
}

fn targeting_skill(world: &World, trigger: &DamageTrigger) -> Option<Skill> {
    let (id, level) = trigger
        .trigger_skills
        .first()
        .copied()
        .unwrap_or((trigger.skill_id, trigger.skill_level));
    skill_by_id(world, id, level)
}

/// Without a ladder, the target's copy is re-cast only at a higher level. With
/// one, the current rung is removed and the next cast, and the top rung fires
/// nothing.
fn fire_trigger(
    world: &mut World,
    trigger: &DamageTrigger,
    target: i32,
    // `Some(attacker)` on the dealt side only: the attacker's disabled skill is
    // checked before scaling there.
    scale_gate: Option<i32>,
    caster_of: impl Fn(&Skill) -> i32,
) {
    let skill = if trigger.trigger_skills.is_empty() {
        let buff_level =
            crate::game_loop::skills::effects::maybe_buff_level(world, target, trigger.skill_id);
        let skill = match buff_level {
            Some(have) if trigger.skill_level_scale_to > 0 => {
                if let Some(attacker) = scale_gate
                    && skill_by_id(world, trigger.skill_id, have).is_some_and(|held| {
                        crate::game_loop::skills::cast::is_skill_disabled(world, attacker, &held)
                    })
                {
                    return;
                }
                skill_by_id(
                    world,
                    trigger.skill_id,
                    trigger.skill_level_scale_to.min(have + 1),
                )
            }
            _ => skill_by_id(world, trigger.skill_id, trigger.skill_level),
        };
        let Some(skill) = skill else {
            return;
        };
        if buff_level.is_some_and(|have| have >= skill.level) {
            return;
        }
        skill
    } else {
        let ladder = &trigger.trigger_skills;
        let mut next = ladder[0];
        for (i, &(id, _)) in ladder.iter().enumerate() {
            if crate::game_loop::skills::effects::maybe_buff_level(world, target, id).is_none() {
                continue;
            }
            let Some(&up) = ladder.get(i + 1) else {
                return;
            };
            super::handle_buff_finish(world, target, id, super::FinishType::Silent);
            next = up;
            break;
        }
        let Some(skill) = skill_by_id(world, next.0, next.1) else {
            return;
        };
        skill
    };
    let caster = caster_of(&skill);
    crate::game_loop::skills::cast::trigger_cast(world, caster, target, skill);
}

pub(crate) fn fire_damage_dealt_triggers(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
) {
    let listeners: Vec<SkillEffect> = started_skills(world, attacker)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| {
            matches!(
                e,
                SkillEffect::TriggerSkillByDamageDealt { .. }
                    | SkillEffect::TriggerSkillBySkillDamage { .. }
            )
        })
        .collect();
    for effect in listeners {
        if let SkillEffect::TriggerSkillBySkillDamage {
            attack_skill_id,
            trigger,
        } = &effect
        {
            fire_by_skill_damage(
                world,
                attacker,
                target,
                damage,
                hit,
                *attack_skill_id,
                trigger,
            );
            continue;
        }
        let SkillEffect::TriggerSkillByDamageDealt {
            trigger,
            is_critical,
            allow_normal_attack,
            allow_skill_attack,
            allow_reflect,
            allow_weapons,
        } = effect
        else {
            continue;
        };
        if hit.dot
            || trigger.chance == 0
            || (trigger.trigger_skills.is_empty()
                && (trigger.skill_id == 0 || trigger.skill_level == 0))
            || (!allow_normal_attack && !allow_skill_attack)
        {
            continue;
        }
        // Equality, not "crits allowed": `isCritical` false fires on non-crits
        // only.
        if is_critical != hit.critical {
            continue;
        }
        if (!allow_skill_attack && hit.skill) || (!allow_normal_attack && !hit.skill) {
            continue;
        }
        if !allow_reflect && hit.reflect {
            continue;
        }
        if attacker == target || !attacker_level_fits(world, attacker, &trigger) {
            continue;
        }
        // `roll > chance` lets `chance` itself through.
        if damage < f64::from(trigger.min_damage)
            || world.roll(100) > trigger.chance
            || !attacker_type_matches(world, attacker, trigger.attacker_type)
        {
            continue;
        }
        if allow_weapons > 0 && !attacker_weapon_allowed(world, attacker, allow_weapons) {
            continue;
        }
        let Some(resolved) = damage_trigger_target(world, &trigger, attacker, target) else {
            continue;
        };
        fire_trigger(world, &trigger, resolved, Some(attacker), |_| attacker);
    }
}

/// `hit.skill_id` is 0 for a plain swing.
fn fire_by_skill_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: f64,
    hit: DamageHit,
    attack_skill_id: i32,
    trigger: &DamageTrigger,
) {
    if hit.dot
        || trigger.chance == 0
        || trigger.skill_id == 0
        || trigger.skill_level == 0
        || attack_skill_id == 0
    {
        return;
    }
    if !hit.skill || hit.skill_id != attack_skill_id {
        return;
    }
    if attacker == target || !attacker_level_fits(world, attacker, trigger) {
        return;
    }
    if damage < f64::from(trigger.min_damage)
        || chance_misses(world, trigger.chance)
        || !attacker_type_matches(world, attacker, trigger.attacker_type)
    {
        return;
    }
    let Some((base, resolved)) = skill_and_target(
        world,
        (trigger.skill_id, trigger.skill_level),
        attacker,
        target,
        trigger.target_type,
    ) else {
        return;
    };
    let fired = if trigger.skill_level_scale_to > 0
        && let Some(have) =
            crate::game_loop::skills::effects::maybe_buff_level(world, resolved, trigger.skill_id)
    {
        match skill_by_id(
            world,
            trigger.skill_id,
            trigger.skill_level_scale_to.min(have + 1),
        ) {
            Some(s) => s,
            None => return,
        }
    } else {
        base
    };
    crate::game_loop::skills::cast::trigger_cast(world, attacker, resolved, fired);
}

/// The target is picked from the victim's side: `SELF` is the bearer, `ENEMY`
/// whoever hit them.
pub(crate) fn fire_damage_received_triggers(
    world: &mut World,
    victim: i32,
    attacker: i32,
    damage: f64,
    hit: DamageHit,
) {
    let listeners: Vec<SkillEffect> = started_skills(world, victim)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByDamageReceived { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByDamageReceived {
            trigger,
            hp_percent,
        } = effect
        else {
            continue;
        };
        if hit.dot
            || trigger.chance == 0
            || (trigger.trigger_skills.is_empty()
                && (trigger.skill_id == 0 || trigger.skill_level == 0))
        {
            continue;
        }
        if attacker == victim || !attacker_level_fits(world, attacker, &trigger) {
            continue;
        }
        if damage < f64::from(trigger.min_damage) {
            continue;
        }
        // Unlike the dealt side, a certain trigger spends no roll.
        if chance_misses(world, trigger.chance) {
            continue;
        }
        // `hpPercent` is an upper bound on the truncated HP percent, so 50.9 %
        // still passes 50.
        if hp_percent < 100 {
            let share = world
                .objects
                .get_component::<Vitals>(&victim)
                .filter(|v| v.max_hp > 0)
                .map_or(100, |v| (v.cur_hp * 100.0 / f64::from(v.max_hp)).to_i32());
            if share > hp_percent {
                continue;
            }
        }
        if !attacker_type_matches(world, attacker, trigger.attacker_type) {
            continue;
        }
        let Some(resolved) = damage_trigger_target(world, &trigger, victim, attacker) else {
            continue;
        };
        fire_trigger(world, &trigger, resolved, None, |fired| {
            if fired.target_type == TargetType::Self_ {
                resolved
            } else {
                attacker
            }
        });
    }
}

/// Unlike the damage triggers, this one hears `DoT` ticks too and always casts as
/// the bearer.
pub(crate) fn fire_death_blow_triggers(world: &mut World, victim: i32, attacker: i32, damage: f64) {
    let listeners: Vec<DamageTrigger> = started_skills(world, victim)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter_map(|e| match e {
            SkillEffect::TriggerSkillByDeathBlow { trigger } => Some(trigger),
            _ => None,
        })
        .collect();
    for trigger in listeners {
        let cur_hp = world
            .objects
            .get_component::<Vitals>(&victim)
            .map_or(0.0, |v| v.cur_hp);
        if damage < cur_hp || trigger.chance == 0 || trigger.skill_level == 0 {
            continue;
        }
        if attacker == victim || !attacker_level_fits(world, attacker, &trigger) {
            continue;
        }
        if chance_misses(world, trigger.chance)
            || !attacker_type_matches(world, attacker, trigger.attacker_type)
        {
            continue;
        }
        let Some(skill) = skill_by_id(world, trigger.skill_id, trigger.skill_level) else {
            continue;
        };
        let Some(resolved) = crate::game_loop::skills::cast::resolve_handler_target(
            world,
            victim,
            attacker,
            trigger.target_type,
            &skill,
            false,
        ) else {
            continue;
        };
        crate::game_loop::skills::cast::trigger_cast(world, victim, resolved, skill);
    }
}

fn attacker_weapon_allowed(world: &World, attacker_oid: i32, mask: u32) -> bool {
    let Some(inv) = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&attacker_oid)
    else {
        return false;
    };
    data::model::equip_conditions::weapon_condition_passes(mask, inv, &world.data.item_data)
}

/// `ATTACK` fires both from a plain swing and from a physical skill, which is
/// not a duplicate. A `chance` of 1.0 is 1 in 100, not certain.
fn fire_option_triggers(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    want: impl Fn(data::option_data::OptionSkillType) -> bool,
) {
    let Some(reg) = world
        .objects
        .get_component::<data::model::components::skills::OptionTriggers>(&caster_oid)
    else {
        return;
    };
    if reg.0.is_empty() {
        return;
    }
    let candidates: Vec<data::option_data::OptionTrigger> =
        reg.0.values().filter(|t| want(t.kind)).copied().collect();

    for t in candidates {
        if t.skill_id == 0 || t.skill_level == 0 {
            continue;
        }
        if f64::from(world.roll(100)) >= t.chance {
            continue;
        }
        let Some(skill) = skill_by_id(world, t.skill_id, t.skill_level) else {
            continue;
        };
        crate::game_loop::skills::cast::trigger_cast_at_own_target(
            world, caster_oid, target_oid, skill,
        );
    }
}

pub(crate) fn fire_option_attack_triggers(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    crit: bool,
) {
    use data::option_data::OptionSkillType;
    fire_option_triggers(world, attacker_oid, target_oid, |kind| {
        if crit {
            kind == OptionSkillType::Critical
        } else {
            kind == OptionSkillType::Attack
        }
    });
}

pub(crate) fn fire_option_cast_triggers(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    magic_type: i32,
) {
    use data::option_data::OptionSkillType;
    if magic_type == 2 {
        return;
    }
    fire_option_triggers(world, caster_oid, target_oid, |kind| match kind {
        OptionSkillType::Magic => magic_type == 1,
        OptionSkillType::Attack => magic_type == 0,
        OptionSkillType::Critical => false,
    });
}

pub(crate) fn fire_hp_change_triggers(world: &mut World, oid: i32) {
    use crate::game_loop::skills::abnormal::has_buff;
    if !holds_effect(world, oid, |e| {
        matches!(e, SkillEffect::TriggerSkillByHpPercent { .. })
    }) {
        return;
    }
    let listeners: Vec<SkillEffect> = started_skills(world, oid)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter(|e| matches!(e, SkillEffect::TriggerSkillByHpPercent { .. }))
        .collect();
    for effect in listeners {
        let SkillEffect::TriggerSkillByHpPercent {
            skill: (skill_id, skill_level),
            percent_from,
            percent_to,
        } = effect
        else {
            continue;
        };
        let Some(hp_percent) = world
            .objects
            .get_component::<Vitals>(&oid)
            .map(|v| data::model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp))
        else {
            continue;
        };
        if hp_percent >= percent_from && hp_percent <= percent_to {
            if !has_buff(world, oid, skill_id)
                && let Some(fired) =
                    crate::game_loop::skills::skill_variant(world, skill_id, skill_level, 0)
                        .cloned()
            {
                crate::game_loop::skills::cast::trigger_cast(world, oid, oid, fired);
            }
        } else {
            super::expire_buffs_where(world, oid, |_, b| b.skill_id == skill_id);
        }
    }
}

/// Passive conditions are not checked: a cheap gate only, which may say yes
/// where [`started_skills`] would not.
fn holds_effect(world: &World, oid: i32, pred: fn(&SkillEffect) -> bool) -> bool {
    use data::model::components::skills::{ClanSkills, OptionSkills, SkillBook};
    let carries = |id: i32, level: i32| has_effect(world, id, level, pred);
    let in_map = |m: Option<&rustc_hash::FxHashMap<i32, i32>>| {
        m.is_some_and(|m| m.iter().any(|(&id, &level)| carries(id, level)))
    };
    world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|x| carries(x.skill_id, x.skill_level)))
        || in_map(world.objects.get_component::<SkillBook>(&oid).map(|b| &b.0))
        || in_map(
            world
                .objects
                .get_component::<ClanSkills>(&oid)
                .map(|c| &c.0),
        )
        || in_map(
            world
                .objects
                .get_component::<OptionSkills>(&oid)
                .map(|o| &o.0),
        )
        || (!world.objects.has_component::<SkillBook>(&oid)
            && crate::game_loop::npc::npc_template(world, oid)
                .is_some_and(|t| t.skill_list.iter().any(|&(id, level)| carries(id, level))))
}
