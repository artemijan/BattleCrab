use super::broadcast_vitals;
use super::caster_display_name;
use super::player_or_npc_level;
use crate::game_loop::helpers;
use crate::game_loop::skills::abnormal;
use crate::game_loop::skills::instant::heal::{healable_cp, is_dead_or_door};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use network::server_packets;

pub(crate) fn mana_charge_of(world: &World, target_oid: i32, amount: f64) -> f64 {
    use data::model::stats::Stat;
    let Some(mods) = world.objects.get_component::<StatModifiers>(&target_oid) else {
        return amount;
    };
    data::model::stat_finalize::finalize(mods, Stat::ManaCharge, amount)
}

pub(crate) fn recharge_level_penalty(target_level: i32, skill_magic_level: i32) -> f64 {
    let diff = target_level - skill_magic_level;
    if diff <= 5 {
        return 1.0;
    }
    if diff >= 15 {
        return 0.0;
    }
    1.0 - (f64::from(diff - 5) / 10.0)
}

pub(crate) fn restore_mp(world: &mut World, caster_oid: i32, target_oid: i32, amount: f64) {
    use server_packets::{SmParam, sm_ids};
    if mp_effect_refused(world, target_oid) {
        return;
    }
    let Some(max_mp) = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| f64::from(v.max_mp))
    else {
        return;
    };
    let ceiling = crate::game_loop::helpers::stat_value(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableMp,
        max_mp,
    );
    let restored = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        let headroom = (ceiling - v.cur_mp).max(0.0);
        let restored = amount.min(headroom).max(0.0);
        if restored != 0.0 {
            v.cur_mp += restored;
        }
        restored
    };
    if restored != 0.0 {
        broadcast_vitals(world, target_oid);
    }
    if let Some(cid) = helpers::client_for_player(world, target_oid) {
        let pkt = if caster_oid == target_oid {
            server_packets::system_message_with(
                sm_ids::S1_MP_HAS_BEEN_RESTORED,
                &[SmParam::Int(restored.to_i32())],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::S2_MP_HAS_BEEN_RESTORED_BY_C1,
                &[
                    SmParam::Text(caster_display_name(world, caster_oid)),
                    SmParam::Int(restored.to_i32()),
                ],
            )
        };
        helpers::send_to_client(world, cid, pkt);
    }
}

fn mp_effect_refused(world: &World, target_oid: i32) -> bool {
    is_dead_or_door(world, target_oid) || abnormal::is_mp_blocked(world, target_oid)
}

/// With no party nothing happens (not a party of one). Only a member whose HP
/// goes up is clamped by the recoverable cap; losses are written as they are.
pub(crate) fn rebalance_party_hp(world: &mut World, caster_oid: i32, skill: &Skill) {
    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    let Some(members) = crate::game_loop::party::party_members(world, caster_oid) else {
        return;
    };
    let range = skill.affect_range;
    let in_range = |world: &World, oid: i32| -> bool {
        // A range of 0 means no distance filter.
        if range <= 0 {
            return true;
        }
        crate::game_loop::space::distance::within_3d_collision(
            world,
            caster_oid,
            oid,
            f64::from(range),
        )
    };

    let mut touched: Vec<i32> = Vec::new();
    for member in &members {
        for oid in std::iter::once(*member)
            .chain(crate::game_loop::servitor::pet_of(world, *member))
            .chain(crate::game_loop::servitor::servitors_of(world, *member))
        {
            let alive = world
                .objects
                .get_component::<Vitals>(&oid)
                .is_some_and(|v| !v.dead);
            if alive && in_range(world, oid) {
                touched.push(oid);
            }
        }
    }

    rebalance_hp(world, &touched);
}

pub(crate) fn rebalance_summon_hp(world: &mut World, caster_oid: i32, skill: &Skill) {
    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    let range = f64::from(skill.affect_range);
    let mut touched: Vec<i32> = crate::game_loop::servitor::servitors_of(world, caster_oid)
        .into_iter()
        .filter(|&oid| {
            !helpers::is_dead(world, oid)
                && (range <= 0.0
                    || crate::game_loop::space::distance::within_3d_collision(
                        world, caster_oid, oid, range,
                    ))
        })
        .collect();
    touched.push(caster_oid);
    rebalance_hp(world, &touched);
}

fn rebalance_hp(world: &mut World, touched: &[i32]) {
    let (mut full_hp, mut current_hp) = (0.0f64, 0.0f64);
    for &oid in touched {
        if let Some(v) = world.objects.get_component::<Vitals>(&oid) {
            full_hp += f64::from(v.max_hp);
            current_hp += v.cur_hp;
        }
    }
    if full_hp <= 0.0 {
        return;
    }
    let percent = current_hp / full_hp;

    for &oid in touched {
        let Some(v) = world.objects.get_component::<Vitals>(&oid).copied() else {
            continue;
        };
        let mut new_hp = f64::from(v.max_hp) * percent;
        if new_hp > v.cur_hp {
            let ceiling = super::max_recoverable_hp(world, oid, v.max_hp);
            if v.cur_hp > ceiling {
                new_hp = v.cur_hp;
            } else if new_hp > ceiling {
                new_hp = ceiling;
            }
        }
        if let Some(vit) = world.objects.get_component_mut::<Vitals>(&oid) {
            vit.cur_hp = new_hp.clamp(0.0, f64::from(vit.max_hp));
        }
        broadcast_vitals(world, oid);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ManaHealKind {
    Flat,
    ByLevel,
    Percent,
}

pub(crate) fn mana_heal(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    kind: ManaHealKind,
) {
    let max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| f64::from(v.max_mp));
    let amount = match kind {
        ManaHealKind::Percent => {
            (max_mp * power) / 100.0
                + super::potion_bonus(
                    world,
                    target_oid,
                    data::model::stats::Stat::AdditionalPotionMp,
                    world.skill_item_potion,
                )
        }
        // Static skills, such as mana potions, do not get `MANA_CHARGE`.
        ManaHealKind::Flat => {
            let power = power
                + super::potion_bonus(
                    world,
                    target_oid,
                    data::model::stats::Stat::AdditionalPotionMp,
                    world.skill_item_potion,
                );
            if skill.is_static() {
                power
            } else {
                mana_charge_of(world, target_oid, power)
            }
        }
        // `MANA_CHARGE` first, then the level-gap penalty.
        ManaHealKind::ByLevel => {
            let charged = mana_charge_of(world, target_oid, power);
            charged
                * recharge_level_penalty(player_or_npc_level(world, target_oid), skill.magic_level)
        }
    };
    restore_mp(world, caster_oid, target_oid, amount);
}

pub(crate) fn mp_restore(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    amount: f64,
    percent: bool,
) {
    if mp_effect_refused(world, target_oid) {
        return;
    }
    let max_mp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0, |v| v.max_mp);
    let basic_amount = (amount
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionMp,
            world.skill_item_potion,
        ))
    .to_i32();
    let amount = f64::from(if percent {
        helpers::whole_percent(max_mp, basic_amount)
    } else {
        basic_amount
    });
    if amount < 0.0 {
        helpers::spend_mp(world, target_oid, -amount);
        broadcast_vitals(world, target_oid);
        return;
    }
    restore_mp(world, caster_oid, target_oid, amount);
}

/// Heals the caster: the target is only the corpse being drained.
pub(crate) fn hp_by_level(world: &mut World, caster_oid: i32, power: f64) {
    use server_packets::{SmParam, sm_ids};
    let Some(v) = world.objects.get_component::<Vitals>(&caster_oid).copied() else {
        return;
    };
    // Clamps to max HP, not recoverable HP: the one heal that ignores that cap.
    let absorb = (v.cur_hp + power).min(f64::from(v.max_hp));
    let restored = (absorb - v.cur_hp).to_i32();
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&caster_oid) {
        v.cur_hp = absorb.max(0.0);
    }
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, caster_oid);
    helpers::send_sm_to_player(
        world,
        caster_oid,
        sm_ids::S1_HP_HAS_BEEN_RESTORED,
        &[SmParam::Int(restored)],
    );
    broadcast_vitals(world, caster_oid);
}

/// The HP block refuses CP too. `PER` sizes the gain off max CP but limits it
/// by the recoverable CP.
pub(crate) fn cp(world: &mut World, caster_oid: i32, target_oid: i32, amount: f64, percent: bool) {
    use server_packets::{SmParam, sm_ids};
    let Some(pv) = healable_cp(world, target_oid) else {
        return;
    };
    let basic_amount = (amount
        + super::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionCp,
            world.skill_item_potion,
        ))
    .to_i32();
    let basic = f64::from(if percent {
        helpers::whole_percent(pv.max_cp, basic_amount)
    } else {
        basic_amount
    });
    let ceiling = crate::game_loop::helpers::stat_value(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableCp,
        f64::from(pv.max_cp),
    );
    let headroom = (ceiling - pv.cur_cp).max(0.0);
    let delta = if basic >= 0.0 {
        basic.min(headroom)
    } else {
        basic
    };
    if delta != 0.0 {
        if let Some(v) = world
            .objects
            .get_component_mut::<data::model::components::stats::PlayerVitals>(&target_oid)
        {
            v.cur_cp = (v.cur_cp + delta).clamp(0.0, f64::from(v.max_cp));
        }
        broadcast_vitals(world, target_oid);
    }
    if delta < 0.0 {
        return;
    }
    if caster_oid == target_oid {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S1_CP_HAS_BEEN_RESTORED,
            &[SmParam::Int(delta.to_i32())],
        );
    } else {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
            &[
                SmParam::Text(caster_display_name(world, caster_oid)),
                SmParam::Int(delta.to_i32()),
            ],
        );
    }
}

/// Not a heal: no `HEAL_EFFECT`, no recoverable cap, no system message. `SET`
/// treats a negative value as "leave it", and no write kills.
pub(crate) fn modify_vital(
    world: &mut World,
    target_oid: i32,
    mode: data::model::skill::effects::VitalModify,
    hp: i32,
    mp: i32,
    cp: i32,
) {
    use data::model::components::stats::PlayerVitals;
    use data::model::skill::effects::VitalModify;
    if crate::game_loop::npc::is_raid_npc(world, target_oid)
        || crate::game_loop::npc::minions::is_raid_minion(world, target_oid)
        || helpers::is_dead(world, target_oid)
    {
        return;
    }
    let next = |cur: f64, max: i32, value: i32| -> Option<f64> {
        let v = match mode {
            VitalModify::Diff => cur + f64::from(value),
            VitalModify::Set if value >= 0 => f64::from(value),
            VitalModify::Set => return None,
            VitalModify::Per => cur + f64::from(max) * (f64::from(value) / 100.0),
        };
        Some(v.clamp(0.0, f64::from(max)))
    };
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target_oid)
        && let Some(v) = next(pv.cur_cp, pv.max_cp, cp)
    {
        pv.cur_cp = v;
    }
    if let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) {
        if let Some(v) = next(vitals.cur_hp, vitals.max_hp, hp) {
            vitals.cur_hp = v;
        }
        if let Some(v) = next(vitals.cur_mp, vitals.max_mp, mp) {
            vitals.cur_mp = v;
        }
    }
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    crate::game_loop::skills::instant::heal::broadcast_hp_bar(world, target_oid, 0);
    broadcast_vitals(world, target_oid);
}

/// With `heal` set, a max HP/MP/CP buff also tops the vital up by `amount`,
/// flat or as a share of the raised max. The write is deferred 100 ms.
pub(crate) fn max_vital_heal(world: &mut World, target_oid: i32, skill: &Skill) {
    use data::model::skill::effects::SkillEffect;
    if !skill
        .effects
        .iter()
        .any(|e| matches!(e, SkillEffect::MaxVitalHeal { .. }))
    {
        return;
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(100),
        crate::game_loop::scheduler::ScheduledTask::MaxVitalHeal {
            object_id: target_oid,
            skill_id: skill.id,
            skill_level: skill.level,
            sub_level: skill.sub_level,
        },
    );
}

/// HP is skipped while the bearer is HP-blocked; MP and CP are not.
pub(crate) fn run_max_vital_heal(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    sub_level: i32,
) {
    use data::model::components::stats::PlayerVitals;
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::Stat;
    let skill = crate::game_loop::skills::skill_variant(world, skill_id, skill_level, sub_level);
    let heals: Vec<(Stat, bool, f64)> = skill
        .into_iter()
        .flat_map(|s| s.effects.iter())
        .filter_map(|e| match e {
            SkillEffect::MaxVitalHeal { stat, per, amount } => Some((*stat, *per, *amount)),
            _ => None,
        })
        .collect();
    if heals.is_empty() || crate::game_loop::helpers::is_dead(world, target_oid) {
        return;
    }
    let hp_blocked = crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid);
    let next = |cur: f64, max: i32, per: bool, amount: f64| {
        let v = if per {
            cur + f64::from(max) * (amount / 100.0)
        } else {
            cur + amount
        };
        v.clamp(0.0, f64::from(max))
    };
    for (stat, per, amount) in heals {
        match stat {
            Stat::MaxHp if !hp_blocked => {
                if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                    v.cur_hp = next(v.cur_hp, v.max_hp, per, amount);
                }
            }
            Stat::MaxMp => {
                if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                    v.cur_mp = next(v.cur_mp, v.max_mp, per, amount);
                }
            }
            Stat::MaxCp => {
                if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
                    pv.cur_cp = next(pv.cur_cp, pv.max_cp, per, amount);
                }
            }
            _ => {}
        }
    }
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    crate::game_loop::skills::instant::heal::broadcast_hp_bar(world, target_oid, 0);
    broadcast_vitals(world, target_oid);
}
