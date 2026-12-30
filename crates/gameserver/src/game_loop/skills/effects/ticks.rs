use super::SkillHit;
use super::apply_skill_damage;
use super::apply_skill_effects;
use super::broadcast_target_buffs;
use super::broadcast_vitals;
use super::buffs_snapshot;
use super::dot_interval_ticks;
use super::dot_tick_damage;
use super::fear_action;
use super::recompute_max_vitals;
use super::recompute_npc_buffed_stats;
use super::refresh_abnormal_visuals;
use super::remove_attack_traits;
use super::remove_defence_traits;
use super::remove_skill_rates;
use super::set_collision_grown;
use super::stop_bot_report_punishment;
use super::stop_fake_death;
use crate::game_loop::moderation::bot_report;
use crate::game_loop::{helpers, skills};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use data::model::punishment::PunishmentType;
use data::model::skill::Skill;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use network::server_packets;

/// `DamOverTime.onActionTime` — one poison/bleed tick. Deals
/// `power * getTicksMultiplier()` from `caster` to `target` for each of the
/// skill's DoT effects, then reschedules itself. The chain stops (Java's
/// fixed-rate task cancelled by `BuffFinishTask`) when the buff is no longer
/// present — its `BuffExpire` removes it at `abnormalTime` — or the target is
/// dead. `can_kill == false` clamps each tick to leave the target at 1 HP
/// (Java: "Fix for players dying by DOTs"). A non-toggle DoT never
/// self-cancels on the tick's own return value (`BuffInfo.onTick` only cancels
/// toggles), so the reschedule is unconditional while the buff lives.
pub(crate) fn handle_dam_over_time_tick(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    chain: u64,
) {
    // Buff gone (expired / removed / dispelled), or landed again since this
    // chain was armed → end the tick chain. The chain names its `BuffInfo`:
    // another caster's copy of the same poison ticks on a chain of its own.
    let Some(effector) = super::damage::tick_chain_owner(world, target_oid, skill_id, chain) else {
        return;
    };
    // Dead target → stop (Java `onActionTime`: `isDead()` bails).
    if helpers::is_dead(world, target_oid) {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    // `BuffInfo.onTick`: a buff hidden by an herb or an irreplaceable buff
    // (`!_isInUse`) does nothing on its ticks, but the ticking goes on.
    let in_use = world
        .objects
        .get_component::<Buffs>(&target_oid)
        .and_then(|b| {
            b.0.iter()
                .find(|x| x.skill_id == skill_id && x.effector_oid == effector)
        })
        .is_none_or(|b| b.in_use);
    if !in_use {
        super::schedule_dam_over_time(world, caster_oid, target_oid, &skill, chain);
        return;
    }
    // Effector name for the damage message (`Player.sendDamageMessage`); empty
    // for an NPC effector (no client to message — the base no-op).

    let ratio_ms = world.cfg.character.effect_tick_ratio_ms;
    let mut interval = 0;
    // Set when a tick returns Java's `false` for a *toggle*, which cancels it
    // (`BuffInfo.onTick` only honours the return value for toggles).
    let mut deactivate_toggle = false;
    let is_toggle = skill.operate_type == data::model::skill::target::OperateType::Toggle;

    // `BuffInfo._item` — whether a potion or elixir landed this buff, for the
    // over-time heals' `ADDITIONAL_POTION_*` bonus.
    let item_potion = world
        .objects
        .get_component::<Buffs>(&target_oid)
        .and_then(|b| {
            b.0.iter()
                .find(|x| x.skill_id == skill_id && x.effector_oid == effector)
        })
        .is_some_and(|b| b.item_potion);
    for effect in &skill.effects {
        match effect {
            SkillEffect::HealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                deactivate_toggle |= heal_over_time_tick(
                    world,
                    target_oid,
                    *power,
                    *ticks,
                    ratio_ms,
                    item_potion,
                    is_toggle,
                );
            }
            // `Fear.onActionTime` — keep running. Java passes `null` for the
            // effector here (not the caster it had at `onStart`), so every
            // repeat steers by the victim's current heading: they keep going
            // the way the first shove threw them instead of being re-aimed
            // away from a caster who may be dead, gone or long out of range.
            SkillEffect::Fear { ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                fear_action(world, None, target_oid);
            }
            SkillEffect::ChameleonRest { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                deactivate_toggle |=
                    chameleon_rest_tick(world, target_oid, *power, *ticks, ratio_ms, is_toggle);
            }
            // `CallSkillOnActionTime.onActionTime` — the aura pulse. A dead
            // effector returns `false`, which retires the toggle.
            SkillEffect::CallSkillOnActionTime {
                skill_id,
                skill_level,
                skill_sub_level,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                if helpers::is_dead(world, caster_oid) {
                    deactivate_toggle |= is_toggle;
                    continue;
                }
                super::triggers::call_skill::call_skill_on_action_time(
                    world,
                    caster_oid,
                    *skill_id,
                    *skill_level,
                    *skill_sub_level,
                );
            }
            // `Synergy.onActionTime`: `false` only for a dead effector, else
            // `skill.isToggle()`.
            SkillEffect::Synergy {
                required_slots,
                optional_slots,
                party_buff_skill_id,
                skill_level_scale_to,
                min_slot,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let keep = super::triggers::call_skill::synergy_tick(
                    world,
                    caster_oid,
                    target_oid,
                    required_slots,
                    optional_slots,
                    *party_buff_skill_id,
                    *skill_level_scale_to,
                    *min_slot,
                );
                deactivate_toggle |= is_toggle && !keep;
            }
            // `SkillTurningOverTime.onActionTime` returns `false` every tick,
            // which retires a toggle carrier after its first pulse — Java's
            // shape, kept (no toggle carries it on this dist).
            SkillEffect::SkillTurningOverTime {
                chance,
                static_chance,
                ticks,
            } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                // The same body as `SkillTurning.instant`.
                super::control::skill_turning(
                    world,
                    caster_oid,
                    target_oid,
                    &skill,
                    *chance,
                    *static_chance,
                );
                deactivate_toggle |= is_toggle;
            }
            SkillEffect::RecoverVitalityInPeaceZone { amount, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                recover_vitality_tick(world, target_oid, *amount);
            }
            SkillEffect::ManaHealOverTime { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                mana_heal_over_time_tick(world, target_oid, *power, *ticks, ratio_ms, item_potion);
            }
            SkillEffect::Relax { power, ticks } if *ticks > 0 => {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                deactivate_toggle |=
                    relax_tick(world, target_oid, *power, *ticks, ratio_ms, is_toggle);
            }
            // `ManaDamOverTime.onActionTime` — MP upkeep. Shares this arm with
            // `MpConsumePerLevel` (the fighter-toggle upkeep effect): Java's
            // formula for the latter is `power * getTicksMultiplier()` whenever
            // the skill has no `abnormalTime`, which is every instance in this
            // datapack (all 19 are toggles/`AU` skills), so the two are
            // computed identically here. Split them out if a skill ever pairs
            // `MpConsumePerLevel` with an `abnormalTime` (the level-scaled
            // `((level-1)/7.5) * base * abnormalTime` branch) — no skill in
            // this datapack does, so that branch is unreachable rather than
            // pending.
            SkillEffect::ManaDamOverTime { power, ticks }
            | SkillEffect::MpConsumePerLevel { power, ticks }
            // `FakeDeath.onActionTime` is the same `power * getTicksMultiplier()`
            // MP drain, with the same toggle self-deactivate on empty MP.
            | SkillEffect::FakeDeath { power, ticks }
                if *ticks > 0 =>
            {
                interval = dot_interval_ticks(*ticks, ratio_ms);
                let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else { continue };
                let drain = dot_tick_damage(*power, *ticks, ratio_ms);
                if drain > v.cur_mp && is_toggle {
                    // Out of MP: the toggle switches itself off.
                    helpers::send_sm_bare_to_player(world, target_oid, server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP);
                    deactivate_toggle = true;
                    continue;
                }
                helpers::spend_mp(world, target_oid, drain);
                broadcast_vitals(world, target_oid);
            }
            _ => {}
        }

        // `DamOverTime`, `DamOverTimePercent` and `MagicalDamageOverTime`
        // `.onActionTime`: the same body around three tick sizes — a flat
        // power, a share of the current HP, a magic hit.
        let (power, ticks, can_kill, kind) = match effect {
            SkillEffect::DamOverTime {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, Tick::Flat),
            SkillEffect::DamOverTimePercent {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, Tick::Percent),
            SkillEffect::MagicalDamageOverTime {
                power,
                ticks,
                can_kill,
            } => (*power, *ticks, *can_kill, Tick::Magic),
            _ => continue,
        };
        if ticks <= 0 {
            continue;
        }
        interval = dot_interval_ticks(ticks, ratio_ms);
        match dot_tick(
            world, caster_oid, target_oid, &skill, power, ticks, can_kill, kind, ratio_ms,
            is_toggle,
        ) {
            DotTickEnd::Next => {}
            DotTickEnd::DeactivateToggle => deactivate_toggle = true,
            DotTickEnd::TargetDied => return,
        }
    }
    if deactivate_toggle {
        // Java's `false` return cancels a toggle's effect outright; the tick
        // chain then ends with the buff.
        handle_buff_finish_of(
            world,
            target_oid,
            skill_id,
            Some(effector),
            FinishType::Removed,
        );
        return;
    }
    if interval > 0 {
        world.scheduler.schedule(
            world.tick + interval,
            ScheduledTask::DamOverTimeTick {
                caster: caster_oid,
                target: target_oid,
                skill_id,
                skill_level,
                chain,
            },
        );
    }
}

/// `HealOverTime.onActionTime`. `power` is negative for the upkeep
/// toggles, so this both heals and drains.
///
/// Returns whether a toggle carrier deactivates.
fn heal_over_time_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    item_potion: bool,
    is_toggle: bool,
) -> bool {
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return false;
    };
    // Java's ceiling is **`getMaxRecoverableHp()`**, not `getMaxHp()`
    // — `getValue(MAX_RECOVERABLE_HP, getMaxHp())`. `LimitHp`'s two
    // carriers, Noblesse Harmony (1326) and Noblesse Symphony
    // (1327), are both learnable, so a regeneration running on a
    // capped target has to stop at the cap like an instant heal
    // does.
    let max_hp = crate::game_loop::skills::effects::max_recoverable(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableHp,
        v.max_hp as f64,
    );
    // Java's early bails: at full HP a healing tick is skipped, and
    // a draining one is skipped when it would take the target to 0.
    // (With a negative power the second test is `hp + |power| <= 0`,
    // which never fires — ported as written rather than "fixed".)
    if power > 0.0 {
        if v.cur_hp >= max_hp {
            return is_toggle;
        }
    } else if v.cur_hp - power <= 0.0 {
        return is_toggle;
    }
    // A potion's `ADDITIONAL_POTION_HP / ticks`.
    let tick_power = power
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionHp,
            item_potion,
        ) / f64::from(ticks);
    let mut hp = v.cur_hp + dot_tick_damage(tick_power, ticks, ratio_ms);
    // Cap at max when healing, floor at 1 when draining — a HoT
    // upkeep never kills its owner.
    hp = if power > 0.0 {
        hp.min(max_hp)
    } else {
        hp.max(1.0)
    };
    if let Some(vit) = world.objects.get_component_mut::<Vitals>(&target_oid) {
        vit.cur_hp = hp;
    }
    broadcast_vitals(world, target_oid);
    false
}

/// `ChameleonRest.onActionTime` — Relax's stand-up and out-of-MP
/// stops, **without** its HP-full stop: you are resting to hide,
/// not to heal, so a full HP bar does not retire it.
///
/// Returns whether a toggle carrier deactivates.
fn chameleon_rest_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    is_toggle: bool,
) -> bool {
    if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
    {
        return is_toggle;
    }
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return false;
    };
    let drain = dot_tick_damage(power, ticks, ratio_ms);
    // Java compares before spending and bails on `>`, so a tick that
    // costs exactly the remaining MP still runs. The message goes
    // out whatever the carrier; the `false` stops only a toggle.
    if drain > v.cur_mp {
        helpers::send_sm_bare_to_player(
            world,
            target_oid,
            server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP,
        );
        return is_toggle;
    }
    helpers::spend_mp(world, target_oid, drain);
    broadcast_vitals(world, target_oid);
    false
}

/// `RecoverVitalityInPeaceZone.onActionTime`: a living player in a
/// peace zone gains `amount`, capped at the maximum and set quietly
/// (`setVitalityPoints(v, true)`). Its `false` returns only stop a
/// toggle, and every carrier is a timed buff, so a tick outside town
/// just does nothing. Its `onExit` bonus (`amount × 100`) is paid
/// on expiry by `handle_buff_finish`.
fn recover_vitality_tick(world: &mut World, target_oid: i32, amount: f64) {
    if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && !helpers::is_dead(world, target_oid)
        && crate::game_loop::space::zones::in_peace_zone(world, target_oid)
    {
        let points = (f64::from(crate::game_loop::character::vitality::vitality_points(
            world, target_oid,
        )) + amount)
            .min(f64::from(data::model::MAX_VITALITY_POINTS));
        crate::game_loop::character::vitality::set_vitality_points(
            world,
            target_oid,
            points as i32,
            true,
        );
    }
}

/// `ManaHealOverTime.onActionTime` — the mirror of the MP-drain arm of
/// [`handle_dam_over_time_tick`]. Java's two early-outs are asymmetric: a
/// **positive** power stops once MP is already full, a negative one stops
/// when the tick would take MP to zero or below, and the write floors at 1
/// rather than 0 — a drain wearing this handler can never empty the pool.
fn mana_heal_over_time_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    item_potion: bool,
) {
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    if v.dead {
        return;
    }
    // `getMaxRecoverableMp()` — `MAX_RECOVERABLE_MP` over `maxMp`.
    let ceiling = crate::game_loop::skills::effects::max_recoverable(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableMp,
        v.max_mp as f64,
    );
    if power > 0.0 {
        if v.cur_mp >= ceiling {
            return;
        }
    } else if v.cur_mp - power <= 0.0 {
        return;
    }
    let tick_power = power
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionMp,
            item_potion,
        ) / f64::from(ticks);
    let delta = dot_tick_damage(tick_power, ticks, ratio_ms);
    let restored = if power > 0.0 {
        (v.cur_mp + delta).min(ceiling)
    } else {
        (v.cur_mp + delta).max(1.0)
    };
    if let Some(vit) = world.objects.get_component_mut::<Vitals>(&target_oid) {
        vit.cur_mp = restored;
    }
    broadcast_vitals(world, target_oid);
}

/// `Relax.onActionTime` — the `ManaDamOverTime` MP upkeep, plus the two extra
/// stop conditions the plain upkeep effects do not have.
///
/// Returns whether a toggle carrier deactivates.
fn relax_tick(
    world: &mut World,
    target_oid: i32,
    power: f64,
    ticks: i32,
    ratio_ms: i64,
    is_toggle: bool,
) -> bool {
    // "the holder stood up" — Java returns `false` outright, which
    // cancels the toggle. Standing is how a player turns Relax off.
    if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && !crate::game_loop::character::sit_stand::is_sitting(world, target_oid)
    {
        return is_toggle;
    }
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return false;
    };
    // Java's `(curHp + 1) > maxRecoverableHp`: the point of Relax is
    // to regenerate, so it retires itself once there is nothing left
    // to heal — with its own message, distinct from running dry.
    // The ceiling is the **recoverable** one, so a Relax under
    // Noblesse Harmony retires at 70 % rather than grinding on to a
    // full bar it can never reach.
    let recoverable_hp = crate::game_loop::skills::effects::max_recoverable(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableHp,
        v.max_hp as f64,
    );
    if v.cur_hp + 1.0 > recoverable_hp && is_toggle {
        helpers::send_sm_bare_to_player(
            world,
            target_oid,
            server_packets::sm_ids::THAT_SKILL_HAS_BEEN_DE_ACTIVATED_AS_HP_WAS_FULLY_RECOVERED,
        );
        return true;
    }
    let drain = dot_tick_damage(power, ticks, ratio_ms);
    if drain > v.cur_mp && is_toggle {
        helpers::send_sm_bare_to_player(
            world,
            target_oid,
            server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP,
        );
        return true;
    }
    helpers::spend_mp(world, target_oid, drain);
    broadcast_vitals(world, target_oid);
    false
}

/// The three tick sizes of the damage-over-time effects: a flat power, a
/// share of the current HP, a magic hit.
enum Tick {
    Flat,
    Percent,
    Magic,
}

/// How one damage-over-time tick ended for the tick loop.
enum DotTickEnd {
    /// On to the next effect.
    Next,
    /// A toggle that would bleed its bearer out switches off.
    DeactivateToggle,
    /// The tick killed the target: the chain stops.
    TargetDied,
}

/// One `DamOverTime`/`DamOverTimePercent`/`MagicalDamageOverTime` tick:
/// sized by its [`Tick`] kind, clamped by `canKill`, dealt through the shared
/// victim-side path.
fn dot_tick(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    ticks: i32,
    can_kill: bool,
    kind: Tick,
    ratio_ms: i64,
    is_toggle: bool,
) -> DotTickEnd {
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.cur_hp)
        .unwrap_or(0.0);
    let mut damage = match kind {
        Tick::Flat => dot_tick_damage(power, ticks, ratio_ms),
        Tick::Percent => dot_tick_damage(cur_hp * power, ticks, ratio_ms),
        Tick::Magic => {
            let hit = crate::game_loop::skills::instant::magic::magical_dot_damage(
                world, caster_oid, target_oid, skill, power,
            );
            dot_tick_damage(hit, ticks, ratio_ms)
        }
    };
    if damage >= cur_hp - 1.0 {
        // A toggle that would bleed its bearer out switches off instead.
        if is_toggle {
            helpers::send_sm_bare_to_player(
                world,
                target_oid,
                server_packets::sm_ids::YOUR_SKILL_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_HP,
            );
            return DotTickEnd::DeactivateToggle;
        }
        // `!canKill`: a tick may never drop the target below 1 HP.
        if !can_kill {
            if cur_hp <= 1.0 {
                return DotTickEnd::Next;
            }
            damage = cur_hp - 1.0;
        }
    }
    if damage > 0.0 {
        // Java `effector.doAttack(damage, effected, skill, isDOT=true, …,
        // critical=false, …)`: no crit line; reuses the shared victim-side
        // path (CP soak / NPC hate / AI wake / death).
        apply_skill_damage(
            world,
            caster_oid,
            target_oid,
            SkillHit {
                damage,
                is_magic: skill.magic_type == 1,
                is_dot: true,
                skill_id: skill.id,
                cast_range: skill.cast_range,
                ..Default::default()
            },
        );
        // A `canKill` tick can kill outright — stop then.
        if helpers::is_dead(world, target_oid) {
            return DotTickEnd::TargetDied;
        }
    }
    DotTickEnd::Next
}

/// Arm `GetMomentum`'s own fixed-rate tick (`BuffInfo.scheduleEffects` gives
/// each ticking effect its own task, so it does not ride the skill's DoT
/// interval). A `ticks` of 0 never ticks.
pub(crate) fn schedule_get_momentum(world: &mut World, target_oid: i32, skill: &Skill, chain: u64) {
    let Some(ticks) = skill.effects.iter().find_map(|e| match e {
        SkillEffect::GetMomentum { ticks } if *ticks > 0 => Some(*ticks),
        _ => None,
    }) else {
        return;
    };
    let interval = dot_interval_ticks(ticks, world.cfg.character.effect_tick_ratio_ms);
    world.scheduler.schedule(
        world.tick + interval,
        ScheduledTask::GetMomentumTick {
            target: target_oid,
            skill_id: skill.id,
            skill_level: skill.level,
            chain,
        },
    );
}

/// `GetMomentum.onActionTime`, then the next tick while the buff lives. Its
/// return value is `skill.isToggle()`, so it never cancels a toggle.
pub(crate) fn handle_get_momentum_tick(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    chain: u64,
) {
    if !super::damage::tick_chain_live(world, target_oid, skill_id, chain) {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    super::get_momentum(world, target_oid);
    schedule_get_momentum(world, target_oid, &skill, chain);
}

/// Java `EffectList.stopEffects(Predicate)` — take off every buff the predicate
/// selects, and return how many were removed.
///
/// Eight call sites had open-coded the same three steps: read `Buffs`, collect
/// the matching `skill_id`s into a `Vec`, then loop [`handle_buff_expire`] over
/// it. Only the predicate ever differed, and the `Vec` is not an incidental
/// detail — it is what ends the immutable borrow of `Buffs` before the loop
/// starts mutating the world, so open-coding it invites someone to "simplify"
/// the collect away into a borrow error, or worse, to iterate a list that the
/// expiry is concurrently editing.
///
/// The predicate takes `&World` because several callers decide from the skill
/// table (`removed_on_damage`, `stay_after_death`, `operate_type`) rather than
/// from the buff row alone.
pub(crate) fn expire_buffs_where(
    world: &mut World,
    object_id: i32,
    matches: impl Fn(&World, &ActiveBuff) -> bool,
) -> usize {
    // Each picked `BuffInfo` by its key, so the copy the predicate chose is
    // the one that goes — not another caster's copy of the same skill.
    let keys: Vec<(i32, i32)> = buffs_snapshot(world, object_id, |buff| {
        matches(world, buff).then_some((buff.skill_id, buff.effector_oid))
    });
    let count = keys.len();
    for (skill_id, effector) in keys {
        handle_buff_finish_of(
            world,
            object_id,
            skill_id,
            Some(effector),
            FinishType::Removed,
        );
    }
    count
}

/// Java `Creature.stopAllEffects()` — drop every *timed* buff, keeping passives.
///
/// The passive filter is the whole point: passives carry grade penalties and
/// clan/residence pumps that Java never clears here, so a caller that forgets
/// it silently strips them.
pub(crate) fn expire_active_buffs(world: &mut World, object_id: i32) -> usize {
    super::suppress::forget(world, object_id, |_| true);
    expire_buffs_where(world, object_id, |_, buff| !buff.passive)
}

/// `Playable.doDie`'s effect stop: while the creature holds one of the
/// `sparing` effect flags, only the effects carrying it stop
/// (`stopEffects(EffectFlag.…)`); otherwise every timed effect stops but those
/// whose skill lasts through death
/// (`stopAllEffectsExceptThoseThatLastThroughDeath`). Passives always stay.
pub(crate) fn stop_effects_on_death(world: &mut World, object_id: i32, sparing: u64) {
    let spared = crate::game_loop::skills::abnormal::flags_of(world, object_id) & sparing != 0;
    if !spared {
        super::suppress::forget(world, object_id, |_| true);
    }
    expire_buffs_where(world, object_id, |world, buff| {
        !buff.passive
            && if spared {
                buff.effect_flags & sparing != 0
            } else {
                !world
                    .data
                    .skill_data
                    .get(buff.skill_id, buff.skill_level)
                    .is_some_and(|s| s.stay_after_death)
            }
    });
}

/// Java `SkillFinishType`: how a buff ended, which decides the line its
/// bearer reads (`BuffInfo.finishEffects`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FinishType {
    /// Ran its course (`BuffFinishTask`): "S1 has worn off."
    Normal,
    /// Taken off — dispelled, replaced, stopped by an action, death:
    /// "The effect of S1 has been removed."
    Removed,
    /// Taken off without a word (a trigger ladder stepping up a rung).
    Silent,
    /// Switched off by a cancel, to come back ([`super::suppress`]): reads as
    /// removed, but the skill's END scope waits for the real end.
    Suppressed,
}

/// One buff row as the `BuffInfo` messages need it: skill id and level,
/// `isInUse()`, `isDisplayedForEffected()`, the enchant sub-level the skill
/// name carries, and the effector — with the skill id, the key of the
/// `BuffInfo` (two casters' copies of one skill are two rows). Passive
/// stand-ins are left out — Java keeps passives off the active list, so they
/// never message.
pub(crate) type BuffMessageRow = (i32, i32, bool, bool, i32, i32);

pub(crate) fn buff_message_rows(world: &World, object_id: i32) -> Vec<BuffMessageRow> {
    buffs_snapshot(world, object_id, |b| {
        (!b.passive).then_some((
            b.skill_id,
            b.skill_level,
            b.in_use,
            b.displayed,
            b.sub_level,
            b.effector_oid,
        ))
    })
}

/// `BuffInfo.finishEffects`' closing line to the effected player: nothing for
/// a silent finish, a buff not displayed for its bearer, or a skill hiding
/// its messages; "S1 has been aborted." for a toggle; "The effect of S1 has
/// been removed." for a removal; "S1 has worn off." for one that ran out.
fn notify_buff_finished(
    world: &World,
    object_id: i32,
    (skill_id, skill_level, _, displayed, sub_level, _): BuffMessageRow,
    finish: FinishType,
) {
    use data::model::skill::target::OperateType;
    use network::server_packets::sm_ids;
    if finish == FinishType::Silent || !displayed {
        return;
    }
    let Some(skill) = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, sub_level)
    else {
        return;
    };
    if skill.hiding_messages {
        return;
    }
    let sm = if skill.operate_type == OperateType::Toggle {
        sm_ids::S1_HAS_BEEN_ABORTED
    } else if matches!(finish, FinishType::Removed | FinishType::Suppressed) {
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    } else {
        sm_ids::S1_HAS_WORN_OFF
    };
    helpers::send_sm_to_player(world, object_id, sm, &[skill.name_param()]);
}

/// `BuffInfo.initializeEffects`' "S1's effect can be felt." and
/// `BuffInfo.setInUse`'s pair: a buff coming (back) into use is felt —
/// unless it is an aura or not displayed for its bearer — and one put out of
/// use (hidden by an herb or an irreplaceable buff) reads as removed, or
/// aborted for a toggle. A skill hiding its messages says nothing.
pub(crate) fn notify_buff_in_use(
    world: &World,
    object_id: i32,
    (skill_id, skill_level, _, displayed, sub_level, effector): BuffMessageRow,
    in_use: bool,
) {
    use data::model::skill::target::OperateType;
    use network::server_packets::sm_ids;
    let Some(skill) = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, sub_level)
    else {
        return;
    };
    if skill.hiding_messages {
        return;
    }
    let sm = if in_use {
        // `!_hideStartMessage`: a buff restored at login stays quiet when it
        // comes back into use too.
        let hidden = world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&object_id)
            .and_then(|b| {
                b.0.iter()
                    .find(|b| b.skill_id == skill_id && b.effector_oid == effector)
            })
            .is_some_and(|b| b.hide_start_message);
        if skill.is_aura() || !displayed || hidden {
            return;
        }
        sm_ids::S1_S_EFFECT_CAN_BE_FELT
    } else if skill.operate_type == OperateType::Toggle {
        sm_ids::S1_HAS_BEEN_ABORTED
    } else {
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    };
    helpers::send_sm_to_player(world, object_id, sm, &[skill.name_param()]);
}

/// The lines a change to the bearer's buff list owes them, measured against
/// the rows read before it (`before`): each buff gone — replaced by stacking,
/// dropped by a slot cap — reads as removed, each one hidden as removed too;
/// then the buff that just `landed` (`Some((skill_id, effector, announce))`)
/// is felt, unless it landed hidden or `announce` is off (a buff restored at
/// login, Java's `hideStartMessage`); then each buff brought back into use is
/// felt. A re-cast of a buff already on removes the old copy first, as Java's
/// stacking does. Rows match by `BuffInfo` key (skill id and effector): a
/// second caster's copy of a poison landing beside the first removes nothing.
pub(crate) fn notify_buff_list_change(
    world: &World,
    object_id: i32,
    before: &[BuffMessageRow],
    landed: Option<(i32, i32, bool)>,
) {
    let after = buff_message_rows(world, object_id);
    let now = |row: &BuffMessageRow| after.iter().find(|r| r.0 == row.0 && r.5 == row.5).copied();
    let landed_key = landed.map(|(id, effector, _)| (id, effector));
    for &row in before {
        match now(&row) {
            Some(_) if landed_key == Some((row.0, row.5)) => {
                notify_buff_finished(world, object_id, row, FinishType::Removed);
            }
            None => notify_buff_finished(world, object_id, row, FinishType::Removed),
            Some(r) if row.2 && !r.2 => notify_buff_in_use(world, object_id, r, false),
            _ => {}
        }
    }
    if let Some((id, effector, true)) = landed
        && let Some(r) = after.iter().find(|r| r.0 == id && r.5 == effector).copied()
        && r.2
    {
        notify_buff_in_use(world, object_id, r, true);
    }
    for &row in before {
        if !row.2
            && landed_key != Some((row.0, row.5))
            && let Some(r) = now(&row)
            && r.2
        {
            notify_buff_in_use(world, object_id, r, true);
        }
    }
}

/// [`handle_buff_finish`] for a buff taken off (`SkillFinishType.REMOVED`) —
/// what every removal but a natural expiry and the silent trigger ladders is.
/// Java `stopSkillEffects(type, skillId)`: the first `BuffInfo` of the skill.
pub(crate) fn handle_buff_expire(world: &mut World, player_object_id: i32, skill_id: i32) {
    handle_buff_finish(world, player_object_id, skill_id, FinishType::Removed);
}

/// Java `EffectList.remove` — take the buff off and run everything that hangs
/// off its removal, ending with `applyEffectScope(EffectScope.END, …)`.
/// `BuffFinishTask` (`ScheduledTask::BuffExpire`) calls it with
/// [`FinishType::Normal`] when a buff's `abnormalTime` elapses. A buff already
/// gone (re-cast/replaced) is a no-op, matching the scheduler's dead-id
/// contract.
///
/// The END scope is applied *here* rather than inside the removal body because
/// that body has several early exits (the NPC path returns before the player
/// broadcasts); hanging the end-effects off the wrapper means every removal
/// route fires them exactly once, which is what Java's single call site does.
///
/// By skill id alone this is Java's `getBuffInfoBySkillId` — the first
/// `BuffInfo` of the skill; [`handle_buff_finish_of`] names the caster's.
pub(crate) fn handle_buff_finish(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    finish: FinishType,
) {
    handle_buff_finish_of(world, player_object_id, skill_id, None, finish);
}

/// [`handle_buff_finish`] for one `BuffInfo`: the copy of `skill_id` that
/// `effector` landed (`Some`), or the first of the skill (`None`). Two
/// casters' copies of a subordinate abnormal are two `BuffInfo`s, and taking
/// one off leaves the other.
pub(crate) fn handle_buff_finish_of(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: Option<i32>,
    finish: FinishType,
) {
    if finish == FinishType::Removed {
        super::suppress::forget(world, player_object_id, |b| b.skill_id == skill_id);
    }
    // Read before the removal — the buff has to still be there to know whether
    // this call is the one that actually took it off.
    let Some((effector, skill_level, sub_level)) = world
        .objects
        .get_component::<Buffs>(&player_object_id)
        .and_then(|b| {
            b.0.iter()
                .find(|b| b.skill_id == skill_id && effector.is_none_or(|e| e == b.effector_oid))
        })
        .map(|b| (b.effector_oid, b.skill_level, b.sub_level))
    else {
        return;
    };
    // The `<endEffects>` of the skill as it was cast (`info.getSkill()`): Shilen's
    // Breath steps down to a different level from each of its own.
    let ending = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, sub_level)
        .filter(|s| !s.end_effects.is_empty())
        .cloned();
    // The finishing buff's row, for its own line, and the rest, to catch a
    // hidden buff the removal brings back into use.
    let (finishing, others): (Vec<BuffMessageRow>, Vec<BuffMessageRow>) =
        buff_message_rows(world, player_object_id)
            .into_iter()
            .partition(|r| r.0 == skill_id && r.5 == effector);

    // `RecoverVitalityInPeaceZone.onExit`'s `amount × 100` bonus. J, fixed:
    // Java's `EffectList.removeActive` drops the `BuffInfo` before `onExit`
    // looks it up with `getBuffInfoBySkillId`, so the bonus never fires. The
    // carriers promise it ("When the buff expires, you also receive a fixed
    // boost regardless of zone", Noelle's Gift 16423), so the port pays it to
    // a player whose buff ran its course — not one dispelled or killed.
    let expiry_vitality: f64 = if finish == FinishType::Normal {
        world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&player_object_id)
            .and_then(|b| {
                b.0.iter()
                    .find(|b| b.skill_id == skill_id && b.effector_oid == effector)
            })
            .and_then(|b| world.data.skill_data.get(skill_id, b.skill_level))
            .map_or(0.0, |s| {
                s.effects
                    .iter()
                    .filter_map(|e| match e {
                        SkillEffect::RecoverVitalityInPeaceZone { amount, .. } => {
                            Some(amount * 100.0)
                        }
                        _ => None,
                    })
                    .sum()
            })
    } else {
        0.0
    };
    handle_buff_expire_inner(world, player_object_id, skill_id, effector);
    if expiry_vitality != 0.0
        && world
            .objects
            .has_component::<data::model::Player>(&player_object_id)
    {
        let points = (f64::from(crate::game_loop::character::vitality::vitality_points(
            world,
            player_object_id,
        )) + expiry_vitality)
            .min(f64::from(data::model::MAX_VITALITY_POINTS));
        crate::game_loop::character::vitality::set_vitality_points(
            world,
            player_object_id,
            points as i32,
            true,
        );
    }
    {
        crate::game_loop::skills::limits::on_removed(world, player_object_id, skill_id);
        if let Some(&row) = finishing.first() {
            notify_buff_finished(world, player_object_id, row, finish);
        }
        notify_buff_list_change(world, player_object_id, &others, None);
        // `updateEffectList` → `recalculateStats`, as on a landing.
        crate::game_loop::stats::passive_skills::refresh_world_gated_passives(
            world,
            player_object_id,
        );
    }

    // Anchor (1170) is the learnable carrier: its first stage holds the body
    // rigid and this fires skill 6091 for the paralysis its own description
    // promises. Applied after the removal, so a called skill that re-buffs the
    // same target cannot race it.
    if let Some(ending) = ending.filter(|_| finish != FinishType::Suppressed) {
        let called = Skill {
            self_continuous: false,
            effects: ending.end_effects.clone(),
            ..ending
        };
        apply_skill_effects(world, player_object_id, player_object_id, &called);
    }
}

fn handle_buff_expire_inner(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
) {
    // Forced/unconditional removal — also used by dispel/cure, which strip a
    // buff before its timer. The natural-timeout path gates on `expires_at_tick`
    // at the scheduler dispatch so a stale `BuffExpire` from a re-cast can't drop
    // the refreshed buff early. Everything below reads the one `BuffInfo` going
    // — `effector`'s copy of the skill — not another caster's copy.
    let Some(expiring) = world
        .objects
        .get_component::<Buffs>(&player_object_id)
        .and_then(|b| {
            b.0.iter()
                .find(|x| x.skill_id == skill_id && x.effector_oid == effector)
        })
        .map(|x| {
            (
                x.skill_level,
                x.effect_flags,
                !x.abnormal_visuals.is_empty(),
            )
        })
    else {
        return;
    };
    let (expiring_level, expiring_flags, had_visuals) = expiring;
    // `Grow.onExit` — put the normal collision cylinder back. Runs on every
    // removal path (timeout, dispel, death), which is what Java's `onExit`
    // does too: the swell must not outlive the buff that caused it.
    if world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Grow)))
    {
        set_collision_grown(world, player_object_id, false);
    }
    // `Distrust.onExit`.
    if world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Distrust)))
    {
        super::control::distrust_exit(world, player_object_id);
    }
    // `AirBind.onExit`: the bound mark goes. Its `notifyAction(THINK)` for an
    // NPC is the AI's next tick.
    if world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::AirBind)))
    {
        world
            .objects
            .remove_component::<data::model::components::combat::AirBound>(&player_object_id);
    }
    // `AbnormalShield.onExit`: the blocks left go with it.
    if expiring_has(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::AbnormalShield { .. })
    }) {
        world
            .objects
            .remove_component::<data::model::components::combat::AbnormalShieldBlocks>(
                &player_object_id,
            );
    }
    // `Betray.onExit`: the servitor lets go of its owner (`setIntention(IDLE)`).
    if expiring_has(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::Betray)
    }) && crate::game_loop::servitor::owner_of(world, player_object_id).is_some()
    {
        crate::game_loop::servitor::summon_idle(world, player_object_id);
    }
    // `BlockActions.onExit`, the summon branch (the player one is below).
    if expiring_has(world, skill_id, expiring_level, |e| {
        matches!(e, SkillEffect::BlockActions { .. })
    }) {
        super::control::block_actions_summon_exit(world, player_object_id, effector);
    }

    resurrection_special_exit(world, player_object_id, skill_id, effector);
    // `SkillEvasion.onExit` — `removeSkillEvasionTypeValue(magicType, amount)`:
    // the first equal entry leaves the bucket, and an emptied bucket goes.
    // Merged onto a per-bucket map rather than a `Stat`, so it needs its own
    // unmerge; without it Ultimate Evasion's 40 % dodge would be permanent.
    // The amount is the expiring level's (Ultimate Evasion is 25 at level 1
    // and 40 at level 2).
    if let Some(evasions) = world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .map(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    SkillEffect::SkillEvasion { magic_type, amount } => {
                        Some((*magic_type, *amount))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        && !evasions.is_empty()
        && let Some(mods) = world
            .objects
            .get_component_mut::<StatModifiers>(&player_object_id)
    {
        for (magic_type, amount) in evasions {
            if let Some(bucket) = mods.skill_evasion.get_mut(&magic_type) {
                if let Some(i) = bucket.iter().position(|&v| v == amount) {
                    bucket.remove(i);
                }
                if bucket.is_empty() {
                    mods.skill_evasion.remove(&magic_type);
                }
            }
        }
    }
    // The bot-report punishments' `onExit`: each undoes what its `onStart`
    // began. Java's handlers stop the punishment / clear the PvP flag; the buff
    // itself is the timer, so this is the only thing that ends them.
    if let Some(effects) = world
        .data
        .skill_data
        .get(skill_id, 1)
        .map(|s| s.effects.clone())
    {
        for effect in &effects {
            match effect {
                SkillEffect::BlockChat => {
                    stop_bot_report_punishment(world, player_object_id, PunishmentType::ChatBan)
                }
                SkillEffect::BlockParty => {
                    stop_bot_report_punishment(world, player_object_id, PunishmentType::PartyBan)
                }
                SkillEffect::BlockAction { blocked_actions } => {
                    if blocked_actions.contains(&bot_report::PARTY_ACTION_BLOCK_ID) {
                        stop_bot_report_punishment(
                            world,
                            player_object_id,
                            PunishmentType::PartyBan,
                        );
                    }
                    if blocked_actions.contains(&bot_report::CHAT_BLOCK_ID) {
                        stop_bot_report_punishment(
                            world,
                            player_object_id,
                            PunishmentType::ChatBan,
                        );
                    }
                }
                // `Flag.onExit` → `updatePvPFlag(0)`.
                SkillEffect::PvpFlag => {
                    crate::game_loop::combat::pvp::update_pvp_flag(world, player_object_id, 0);
                }
                _ => {}
            }
        }
    }
    // `GiveItemByExp.onExit` — `PLAYER_VALUES.remove(player)`.
    if world.data.skill_data.get(skill_id, 1).is_some_and(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::GiveItemByExp { .. }))
    }) {
        world
            .objects
            .remove_component::<data::model::components::skills::GiveItemByExpProgress>(
                &player_object_id,
            );
    }
    // `TargetMe.onExit` — `setLockedTarget(null)`. The lock is what stops the
    // victim clicking a different NPC ("Failed to change enmity"), so it must
    // go the moment the taunt does (G34 S4).
    if world
        .data
        .skill_data
        .get(skill_id, 1)
        .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::TargetMe)))
    {
        world
            .objects
            .remove_component::<data::model::components::combat::LockedTarget>(&player_object_id);
    }
    // `TransferDamageToPlayer.onExit` — `setTransferDamageTo(null)`, whoever
    // set it.
    if world.data.skill_data.get(skill_id, 1).is_some_and(|s| {
        s.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::TransferDamageToPlayer))
    }) {
        world
            .objects
            .remove_component::<data::model::components::combat::TransferDamageTo>(
                &player_object_id,
            );
    }
    // `DefenceTrait.onExit` — unmerge before the buff row goes, while the skill
    // is still resolvable. Covers the NPC branch below as well as the player
    // one, and every removal route (timeout, dispel, death) funnels here.
    if let Some(effects) = world
        .data
        .skill_data
        .get(skill_id, expiring_level)
        .map(|s| s.effects.clone())
    {
        for effect in &effects {
            match effect {
                SkillEffect::DefenceTrait { traits } => {
                    remove_defence_traits(world, player_object_id, traits)
                }
                SkillEffect::AttackTrait { traits } => {
                    remove_attack_traits(world, player_object_id, traits)
                }
                _ => {}
            }
        }
    }
    // `MagicMpCost.onExit` / `Reuse.onExit`.
    if let Some(skill) = skills::skill_by_id(world, skill_id, expiring_level) {
        remove_skill_rates(world, player_object_id, &skill);
    }
    // Did the buff about to go carry a visual? If not, the set can't change and
    // no `ExUserInfoAbnormalVisualEffect` is due (Java's same rule) —
    // `had_visuals`, read off the expiring entry above.
    // NPC: drop the buff and recompute from the template (no icons/broadcast).
    if crate::game_loop::combat::is_npc_oid(player_object_id) {
        expire_on_npc(
            world,
            player_object_id,
            skill_id,
            effector,
            expiring_level,
            expiring_flags,
            had_visuals,
        );
        return;
    }
    expire_on_player(
        world,
        player_object_id,
        skill_id,
        effector,
        expiring_level,
        expiring_flags,
        had_visuals,
    );
}

/// `ResurrectionSpecial.onExit` — the auto-resurrect. The buff does nothing
/// while it is up; what fires it is being *stripped*, which is what death
/// does. Java's order: the bearer's player in an olympiad match → nothing;
/// then the `instanceId` allow-list against the **caster's** instance
/// template; then the proposal.
fn resurrection_special_exit(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
) {
    if let Some(res) = world.data.skill_data.get(skill_id, 1).and_then(|s| {
        s.effects.iter().find_map(|e| match e {
            SkillEffect::ResurrectionSpecial {
                power,
                hp_percent,
                mp_percent,
                cp_percent,
                instance_ids,
            } => Some((
                *power,
                *hp_percent,
                *mp_percent,
                *cp_percent,
                instance_ids.clone(),
            )),
            _ => None,
        })
    }) {
        let (power, hp, mp, cp, instance_ids) = res;
        // `effected.asPlayer()` — a pet's is its owner.
        let pet_owner = if world
            .objects
            .has_component::<data::model::components::summons::PetOf>(&player_object_id)
        {
            crate::game_loop::servitor::owner_of(world, player_object_id)
        } else {
            None
        };
        // `effector.asPlayer()`: whoever cast the buff (Salvation 1410 and the
        // Marks of Resurrection land on someone else). A buff whose caster has
        // left the world (or is no player) falls back to the bearer, which is
        // what a self-buff's caster is.
        let caster = Some(effector)
            .filter(|caster| world.objects.has_component::<data::model::Player>(caster))
            .unwrap_or(player_object_id);
        // `target.isInOlympiadMode()` — an auto-resurrect inside a match
        // would decide it.
        let in_olympiad =
            crate::game_loop::olympiad::in_match(world, pet_owner.unwrap_or(player_object_id));
        // `!_instanceId.isEmpty() && (instance == null ||
        // !_instanceId.contains(instance.getTemplateId()))`, on
        // `caster.getInstanceWorld()`.
        let instance_allowed = instance_ids.is_empty()
            || world
                .instances
                .get(helpers::instance_of(world, caster))
                .is_some_and(|i| instance_ids.contains(&i.template_id));
        if !in_olympiad && instance_allowed {
            // `target.reviveRequest(caster, false, …)` for a player; a dead
            // pet's goes out in its owner's name,
            // `target.reviveRequest(target, true, …)`.
            let reviver = if world
                .objects
                .has_component::<data::model::components::summons::PetOf>(&player_object_id)
            {
                pet_owner.unwrap_or(player_object_id)
            } else {
                caster
            };
            crate::game_loop::death::revive_request(
                world,
                reviver,
                player_object_id,
                power,
                hp,
                mp,
                cp,
                skill_id,
                0, // no affectRange bypass — this is a self-revive, not a mass one
            );
        }
    }
}

/// The NPC (and summon) removal: the `onExit` hooks that need the flags,
/// then drop the buff, recompute from the template and refresh what the
/// clients show of it.
fn expire_on_npc(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
    expiring_level: i32,
    expiring_flags: u64,
    had_visuals: bool,
) {
    // `Fear.onExit`: `if (!effected.isPlayer()) notifyEvent(EVT_THINK)` —
    // a mob left mid-flight is still on `MOVE_TO`, whose think arm does
    // nothing, so without this it would keep walking out its last leg
    // before ever re-engaging. Reading the flag *before* the buff is
    // dropped is what makes this specific to fear rather than to any
    // expiring NPC buff.
    // `Compelling.onExit` makes the same `notifyAction(THINK)` call.
    let was_afraid = expiring_flags & data::model::skill::effect_flag::FEAR != 0
        || expiring_has(world, skill_id, expiring_level, |e| {
            matches!(e, SkillEffect::Compelling)
        });
    // `Transformation.onExit` / `ChangeBody.onExit` on a summon or an
    // NPC: `stopTransformation(false)` (see `remove_transform_state`).
    if crate::game_loop::admin::transforms::transform_id_of(world, player_object_id) != 0
        && expiring_has(world, skill_id, expiring_level, is_transform_effect)
    {
        crate::game_loop::admin::transforms::remove_transform_state(world, player_object_id);
    }
    if let Some(b) = world.objects.get_component_mut::<Buffs>(&player_object_id)
        && let Some(at) =
            b.0.iter()
                .position(|x| x.skill_id == skill_id && x.effector_oid == effector)
    {
        b.0.remove(at);
    }
    if was_afraid
        && let Some(ai) = world
            .objects
            .get_component_mut::<data::model::npc::NpcAi>(&player_object_id)
        && ai.intention == data::model::npc::NpcIntention::MoveTo
    {
        ai.intention = data::model::npc::NpcIntention::Active;
    }
    let changed = recompute_npc_buffed_stats(world, player_object_id);
    if had_visuals {
        crate::game_loop::npc::object_info::update_abnormal_visual_effects(world, player_object_id);
    }
    super::icons::update_effect_icons(world, player_object_id);
    broadcast_target_buffs(world, player_object_id);
    // The expiry has to reach the client too, or the mob or summon keeps
    // showing the buffed speed after the buff is gone.
    if changed {
        super::damage::broadcast_npc_modified_stats(world, player_object_id);
    }
}

/// The player removal through the stat context, with the `onExit` hooks
/// that need the buff gone first and the self/onlooker broadcasts.
fn expire_on_player(
    world: &mut World,
    player_object_id: i32,
    skill_id: i32,
    effector: i32,
    expiring_level: i32,
    expiring_flags: u64,
    had_visuals: bool,
) {
    // `Transformation` buffs carry no stat modifier — `remove_buff` below is a
    // no-op for them — so the revert lives here: drop the display id/collision/
    // granted skills before the generic removal, and defer the extra self
    // packets (AVE + SkillList) to piggyback on the `broadcast_user_info` call
    // a few lines down rather than sending a second `UserInfo`.
    // `recalculateStats(true)`'s copy of the old maps, for the
    // `broadcastModifiedStats` diff below.
    let stats_before =
        crate::game_loop::character::player_info::stat_snapshot(world, player_object_id);
    let skill_level = Some(expiring_level);
    let is_transform = expiring_has(world, skill_id, expiring_level, is_transform_effect);
    if is_transform {
        crate::game_loop::admin::transforms::remove_transform_state(world, player_object_id);
    }
    let hides = skill_level.is_some_and(|lvl| {
        world
            .data
            .skill_data
            .get(skill_id, lvl)
            .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Hide)))
    });
    // `BlockActions.onExit`: a player's intention goes to ACTIVE, so an attack
    // order given before the stun is not carried out after it.
    let blocked_actions = skill_level.is_some_and(|lvl| {
        world.data.skill_data.get(skill_id, lvl).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::BlockActions { .. }))
        })
    });
    // `DisableSkill.onExit` — the locks to lift.
    let reenable: Vec<i32> = skill_level
        .and_then(|lvl| world.data.skill_data.get(skill_id, lvl))
        .map(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    SkillEffect::DisableSkill { skill_ids } => Some(skill_ids.clone()),
                    _ => None,
                })
                .flatten()
                .collect()
        })
        .unwrap_or_default();
    // `ReplaceSkillBySkill.onExit` — the swaps to undo.
    let replacements = skill_level
        .map(|lvl| crate::game_loop::skills::replace::effects_of(world, skill_id, lvl))
        .unwrap_or_default();
    // `Disarmor.onExit` — the slots to unblock and re-equip.
    let disarmor_slots: Vec<i64> = skill_level
        .and_then(|lvl| world.data.skill_data.get(skill_id, lvl))
        .map(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    SkillEffect::Disarmor { slot } => Some(*slot),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let disarms = skill_level.is_some_and(|lvl| {
        world
            .data
            .skill_data
            .get(skill_id, lvl)
            .is_some_and(|s| s.effects.iter().any(|e| matches!(e, SkillEffect::Disarm)))
    });
    let shares_with_servitors = skill_level.is_some_and(|lvl| {
        world.data.skill_data.get(skill_id, lvl).is_some_and(|s| {
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::ServitorShare { .. }))
        })
    });
    // `FakeDeath.onExit` — stand back up. Read the flag off the *expiring buff*
    // (not the skill template) so this fires only for fake death, and keeps
    // working for a buff whose skill row is no longer loadable — the same
    // source `Fear`'s own `onExit` and `break_fake_death_on_damage` use.
    let was_fake_dead = expiring_flags & data::model::skill::effect_flag::FAKE_DEATH != 0;
    if was_fake_dead {
        stop_fake_death(world, player_object_id);
    }
    // `removeActive`: `if (info == _shortBuff) shortBuffStatusUpdate(null)`.
    super::icons::reset_short_buff_on_removal(world, player_object_id, skill_id);
    crate::game_loop::stats::context::with_stat_ctx(world, player_object_id, |ctx| {
        ctx.remove_of(skill_id, effector)
    });
    // Reverting a MaxHp/MaxMp/MaxCp buff shrinks the bar (and clamps current).
    recompute_max_vitals(world, player_object_id);
    // `Hide.onExit`, once the buff and its STEALTH visual are gone.
    if hides {
        super::control::hide_exit(world, player_object_id);
    }
    if blocked_actions
        && world
            .objects
            .has_component::<data::model::Player>(&player_object_id)
    {
        // `setIntention(ACTIVE)` → a player's IDLE: the intention goes, and
        // with it a move clicked during the stun (`changeIntention` forgets
        // `_nextIntention`).
        crate::game_loop::combat::set_player_idle_intention(world, player_object_id);
    }
    // `ServitorShare.onExit`: the servitors give the share back.
    if shares_with_servitors {
        crate::game_loop::servitor::recompute_servitors(world, player_object_id);
    }
    if disarms {
        crate::game_loop::items::disarm_exit(world, player_object_id);
    }
    for slot in disarmor_slots {
        crate::game_loop::items::disarmor_exit(world, player_object_id, slot);
    }
    for effect in &replacements {
        crate::game_loop::skills::replace::exit(world, player_object_id, effect);
    }
    if !reenable.is_empty() {
        crate::game_loop::skills::cast::enable_known_skills(world, player_object_id, &reenable);
    }
    // `updateEffectList` → `recalculateStats(true)` →
    // `broadcastModifiedStats`: the blocks of the stats the removal moved back.
    // A transformation's `onUntransform` ends in a full `broadcastUserInfo()`.
    if is_transform {
        crate::game_loop::character::player_info::broadcast_user_info(world, player_object_id);
    } else {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world,
            player_object_id,
            stats_before,
        );
    }
    if is_transform {
        crate::game_loop::admin::transforms::refresh_transform_visuals(world, player_object_id);
    }
    if had_visuals {
        refresh_abnormal_visuals(world, player_object_id);
    }
    super::icons::update_effect_icons(world, player_object_id);
}

/// Whether the expiring buff's skill, at `level`, carries an effect `pred`
/// picks out.
fn expiring_has(world: &World, skill_id: i32, level: i32, pred: fn(&SkillEffect) -> bool) -> bool {
    world
        .data
        .skill_data
        .get(skill_id, level)
        .is_some_and(|s| s.effects.iter().any(pred))
}

/// Whether an effect is a `Transformation` or `ChangeBody` one — whose
/// `onExit` is `stopTransformation(false)`.
fn is_transform_effect(e: &SkillEffect) -> bool {
    matches!(
        e,
        SkillEffect::Transform { .. } | SkillEffect::ChangeBody { .. }
    )
}
