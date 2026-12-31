//! Trigger skills: the on-magic, on-kill, on-avoid, on-damage, on-death-blow,
//! on-HP-change and item-option triggers. `CallSkill` and the listeners of
//! started effects live in the child modules.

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

/// Whether a trigger of `chance` percent does not fire this time. A certain one
/// spends no roll.
fn chance_misses(world: &World, chance: i32) -> bool {
    chance < 100 && world.roll(100) > chance
}

/// Java's `CommonSkill` enum — the ids `TriggerSkillByMagicType` refuses to
/// react to: system casts (curses, grade penalties, crafting, transforms…)
/// that are not the bearer *acting*.
const COMMON_SKILL_IDS: [i32; 42] = [
    4215, 4515, 246, 247, 4289, 325, 5965, 2025, 5182, 3630, 3631, 5074, 5075, 2139, 6209, 6213,
    172, 194, 239, 248, 617, 1320, 1405, 2341, 14571, 19034, 19035, 32117, 32119, 32120, 32122,
    19009, 17192, 17943, 17966, 6054, 4270, 6201, 6202, 6203, 18103, 5103,
];

/// `OnCreatureSkillFinishCast` — every `TriggerSkillByMagicType` started on the
/// caster hears the finished cast (`TriggerSkillByMagicType.onSkillUseEvent`).
/// `target` is the event's target: the cast's own target for a real cast, the
/// trigger's target for a `triggerCast`.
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
        // `onStart` never subscribes such an effect.
        if chance == 0 || skill_id == 0 || skill_level == 0 || magic_types.is_empty() {
            continue;
        }
        // `target == null || !target.isCreature()`.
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
        // Checked after the roll and the target, as Java orders it.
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
                    // At the cap and still cooling: the topped-out copy is
                    // taken off rather than left to run.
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
        // `replace`: the target's copy comes off silently first, so the cast
        // below restarts it instead of being refused as a non-upgrade.
        if replace && !crate::game_loop::skills::cast::is_skill_disabled(world, caster, &fired) {
            super::handle_buff_finish(world, resolved, skill_id, super::FinishType::Silent);
        }
        crate::game_loop::skills::cast::trigger_cast(world, caster, resolved, fired);
    }
}

/// `TriggerSkillBySkill.onSkillUseEvent`.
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
    // `onStart` never subscribes such an effect.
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
    // "Remove existing effect, otherwise time will not be renewed at max
    // level." Unlike `TriggerSkillByMagicType`, unconditionally.
    if replace {
        super::handle_buff_finish(world, resolved, skill_id, super::FinishType::Silent);
    }
    crate::game_loop::skills::cast::trigger_cast(world, caster, resolved, fired);
}

/// The skills whose effects are *started* on `oid`, in a stable order. Java
/// subscribes a damage trigger in its effect's `onStart`, so these are the
/// carriers: every live non-passive buff (toggles included), and every
/// passive skill the creature holds — `Creature.addSkill` starts a passive's
/// effects through `applyEffects(…, passive = true)` → `EffectList.addPassive`,
/// which checks nothing. `<passiveConditions>` gate only the stat pump
/// (`CreatureStat.recalculateStats`), never a passive's `onStart`.
///
/// A player's passives come from the book plus the transient clan and augment
/// grants; an NPC's (servitors and pets included) from its template's skill
/// list, with no inventory to satisfy an equipment condition.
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
    // J, fixed: Java's `addPassive` starts every effect of a passive
    // unchecked, so a passive whose `<passiveConditions>` fail (a dagger-only
    // mastery without a dagger) still listens through its trigger effects;
    // only the stat pump re-checks. The port keeps a passive whose
    // conditions fail out of the started set, as the conditions mean.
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

/// `OnCreatureKilled` — every `TriggerSkillByKill` started on the killer hears
/// the kill (`TriggerSkillByKill.onCreatureKilled`). Java notifies it from
/// `Creature.doDie` right after the victim's `OnCreatureDeath` listeners.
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
        // Rolled even at 100.
        if world.roll(100) > chance {
            continue;
        }
        if !attacker_type_matches(world, victim, victim_type) {
            continue;
        }
        let Some(skill) = skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        // `triggerCast(event.getAttacker(), event.getAttacker(), …)`.
        crate::game_loop::skills::cast::trigger_cast(world, killer, killer, skill);
    }
}

/// `OnCreatureAttackAvoid` — every `TriggerSkillByAvoid` started on the
/// dodger hears the miss (`TriggerSkillByAvoid.onAvoidEvent`). Java's only
/// callers are the auto-attack hit timers, none of them a DOT.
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
        // No disabled check and no replace: the held copy only steps the
        // level up.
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

/// The skill a trigger casts, `(id, level)`, and whom its `targetType` picks
/// for `bearer` with `selected` as the selection.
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

/// Whom a damage trigger's `targetType` picks for `bearer` with `selected` as
/// the selection, asked with its [`targeting_skill`].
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

/// `event.getAttacker().getInstanceType().isType(_attackerType)`.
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
            // A summon is an NPC entity here but `Summon`, not `Attackable`,
            // in Java's hierarchy.
            && !crate::game_loop::helpers::is_playable(world, oid)
        }
    }
}

/// `getAttacker().getLevel()` against the `min`/`maxAttackerLevel` window.
fn attacker_level_fits(world: &World, oid: i32, trigger: &DamageTrigger) -> bool {
    let level = super::creature_level(world, oid);
    level >= trigger.min_attacker_level && level <= trigger.max_attacker_level
}

/// The skill both handlers hand to `TargetHandler.getTarget`: the plain
/// `skillId`, or the ladder's first rung.
fn targeting_skill(world: &World, trigger: &DamageTrigger) -> Option<Skill> {
    let (id, level) = trigger
        .trigger_skills
        .first()
        .copied()
        .unwrap_or((trigger.skill_id, trigger.skill_level));
    skill_by_id(world, id, level)
}

/// The shared tail of both handlers once the target is resolved: pick the
/// skill to fire and `triggerCast` it. `caster_of` is the one difference —
/// the dealt side always casts as the attacker, the received side as the
/// target when the fired skill is `SELF`-targeted.
///
/// Without `triggerSkills`: the target's existing copy of the skill decides —
/// it is re-cast only at a higher level, and `skillLevelScaleTo` steps that
/// level up one per fire. With a ladder: the target's current rung is removed
/// silently and the next one cast; standing on the top rung fires nothing.
fn fire_trigger(
    world: &mut World,
    trigger: &DamageTrigger,
    target: i32,
    // `Some(attacker)` on the dealt side: Java checks the attacker's
    // `isSkillDisabled(buffInfo.getSkill())` before scaling there only.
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
            // `stopSkillEffects(SkillFinishType.SILENT, id)`.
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

/// `OnCreatureDamageDealt` — every `TriggerSkillByDamageDealt` started on the
/// attacker hears the hit (`TriggerSkillByDamageDealt.onAttackEvent`).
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
        // Equality, not "crits allowed": `isCritical=false` fires on
        // non-crits only.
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
        // One short-circuiting condition in Java, so the roll is spent only
        // when the damage floor passes — and `Rnd.get(100) > chance` lets
        // `chance` itself through.
        if damage < f64::from(trigger.min_damage)
            || world.roll(100) > trigger.chance
            || !attacker_type_matches(world, attacker, trigger.attacker_type)
        {
            continue;
        }
        // `getActiveWeaponItem()` is null for an NPC, so a weapon-gated
        // trigger never fires from one.
        if allow_weapons > 0 && !attacker_weapon_allowed(world, attacker, allow_weapons) {
            continue;
        }
        let Some(resolved) = damage_trigger_target(world, &trigger, attacker, target) else {
            continue;
        };
        fire_trigger(world, &trigger, resolved, Some(attacker), |_| attacker);
    }
}

/// `TriggerSkillBySkillDamage.onAttackEvent`. `hit.skill_id` is the event's
/// skill (0 for a plain swing).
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
    // A scale past the last level leaves no skill to trigger.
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

/// `OnCreatureDamageReceived` — every `TriggerSkillByDamageReceived` started
/// on the victim hears the hit (`onDamageReceivedEvent`). The target handler
/// runs from the *victim's* side with the attacker as the selection, so `SELF`
/// is the bearer and `ENEMY` whoever hit them.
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
        // `hpPercent` is an *upper* bound: the bearer must be at or below it.
        // `getCurrentHpPercent()` is `(int) (curHp * 100 / maxHp)`, so 50.9 %
        // still passes an `hpPercent` of 50 (round 7: the port compared the
        // unrounded share).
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
        // `triggerCast(triggerSkill.getTargetType() == SELF ? target :
        // event.getAttacker(), target, triggerSkill)`.
        fire_trigger(world, &trigger, resolved, None, |fired| {
            if fired.target_type == TargetType::Self_ {
                resolved
            } else {
                attacker
            }
        });
    }
}

/// `TriggerSkillByDeathBlow.onDamageReceivedEvent` — on the same event as
/// [`fire_damage_received_triggers`], for a hit of at least the bearer's
/// current HP. Unlike the damage twins it hears `DoT` ticks too and always casts
/// as the bearer.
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

/// `event.getAttacker().getActiveWeaponItem().getItemType().mask() & _allowWeapons`.
fn attacker_weapon_allowed(world: &World, attacker_oid: i32, mask: u32) -> bool {
    let Some(inv) = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&attacker_oid)
    else {
        return false;
    };
    data::model::equip_conditions::weapon_condition_passes(mask, inv, &world.data.item_data)
}

/// The augment **activation** skills — Java's `_triggerSkills` map, checked at
/// its two firing sites.
///
/// Java writes the same loop twice with different predicates, so this takes the
/// predicate as `want`:
///
/// - `Creature.onHitTarget` (auto-attack): `ATTACK` on a **non-critical** hit,
///   `CRITICAL` on a critical one — so the two are mutually exclusive there and
///   a crit never fires an `ATTACK` proc.
/// - `SkillCaster` (a finished cast, `!skill.isStatic()`): `MAGIC` when the cast
///   skill is magic, `ATTACK` when it is physical.
///
/// `ATTACK` therefore fires from both sites, which is Java's shape and not a
/// duplicate: a physical *skill* and a plain swing are different events.
///
/// The roll is Java's `Rnd.get(100) < chance` — an integer roll against a
/// `double` chance, so a `chance` of 1.0 is a 1-in-100 proc, not 1-in-1.
///
/// Each proc is `SkillCaster.triggerCast(caster, target, skill, null, false)`:
/// it waits in the hit target's queue, and the fired skill resolves its own
/// `targetType` against the bearer's selection — a self-buff proc lands on
/// the bearer, a debuff proc on whoever they have selected.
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

/// `Creature.onHitTarget`'s trigger loop — the auto-attack half.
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

/// `SkillCaster.callSkill`'s trigger loop — the finished-cast half, run once
/// per affected target before the skill's own effects land. `magic_type` is
/// the cast skill's, so `1` is magic and `0` physical; a **static** skill (2)
/// fires nothing, which is Java's `!skill.isStatic()` gate around the block.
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

/// `OnCreatureHpChange` — every `TriggerSkillByHpPercent` started on the
/// creature hears it (`TriggerSkillByHpPercent.onHpChange`).
pub(crate) fn fire_hp_change_triggers(world: &mut World, oid: i32) {
    use crate::game_loop::skills::abnormal::has_buff;
    // The common case, cheaply: nothing on the creature carries one.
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

/// Whether any skill [`started_skills`] could return carries an effect
/// matching `pred` — the same sources (buffs, then the book with its clan and
/// augment grants, or an NPC's template list), without building the list or
/// checking passive conditions. The cheap gate for the per-event hooks.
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
