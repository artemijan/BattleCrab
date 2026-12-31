use super::CastCtx;
use super::magic::{apply_magic_hit, magic_damage};
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::{abnormal, effects};
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::door::Door;
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets;
use network::server_packets::{SmParam, sm_ids};

pub(in crate::game_loop::skills) fn hp_drain(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    percentage: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let m_def = effects::target_m_def(world, target_oid);
    let mcrit = ctx.roll_mcrit(world, skill);
    let damage = magic_damage(world, ctx, skill, power, m_def, true, mcrit);

    // Only HP actually removed counts as drained: CP soaks first (players),
    // then it is clamped to the remaining HP, all read before the damage.
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| v.cur_hp.floor());
    let cur_combat = world
        .objects
        .get_component::<data::model::components::stats::PlayerVitals>(&target_oid)
        .map_or(0.0, |v| v.cur_cp.floor());
    let drain = if cur_combat > 0.0 {
        if damage < cur_combat {
            0.0
        } else {
            damage - cur_combat
        }
    } else if damage > cur_hp {
        cur_hp
    } else {
        damage
    };
    let heal = (percentage / 100.0) * drain;
    if heal > 0.0 && !effects::blocks_life_drain(world, target_oid) {
        helpers::absorb_into_hp(world, caster_oid, heal);
        if let Some(client_id) = helpers::client_for_player(world, caster_oid) {
            let cur = world
                .objects
                .get_component::<Vitals>(&caster_oid)
                .map_or(0, |v| v.cur_hp.to_i32());
            helpers::send_to_client(
                world,
                client_id,
                server_packets::status_update(
                    caster_oid,
                    true,
                    0,
                    &[(server_packets::status_update_type::CUR_HP, cur)],
                ),
            );
            crate::game_loop::party::notify_party_vitals(world, caster_oid);
        }
    }
    apply_magic_hit(world, ctx, skill, damage, mcrit);
}

pub(in crate::game_loop::skills) fn cp_heal_percent(world: &mut World, ctx: &CastCtx, power: f64) {
    restore_cp(world, ctx, |max_cp| max_cp * power / 100.0);
}

pub(in crate::game_loop::skills) fn cp_heal(world: &mut World, ctx: &CastCtx, power: f64) {
    restore_cp(world, ctx, |_| power);
}

fn restore_cp(world: &mut World, ctx: &CastCtx, amount_of: impl Fn(f64) -> f64) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let Some(cp) = healable_cp(world, target_oid) else {
        return;
    };
    let max_cp = f64::from(cp.max_cp);
    let ceiling = crate::game_loop::helpers::stat_value(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableCp,
        max_cp,
    );
    let potion = effects::potion_bonus(
        world,
        target_oid,
        data::model::stats::Stat::AdditionalPotionCp,
        world.skill_item_potion,
    );
    let amount = (amount_of(max_cp) + potion)
        .min((ceiling - cp.cur_cp).max(0.0))
        .max(0.0);
    if amount > 0.0 {
        if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
            v.cur_cp += amount;
        }
        effects::broadcast_vitals(world, target_oid);
    }
    if target_oid == caster_oid {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S1_CP_HAS_BEEN_RESTORED,
            &[SmParam::Int(amount.to_i32())],
        );
    } else {
        let caster_name = effects::caster_display_name(world, caster_oid);
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
            &[SmParam::Text(caster_name), SmParam::Int(amount.to_i32())],
        );
    }
}

fn heal_npc(world: &mut World, target_oid: i32, amount: f64) {
    {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        if vitals.dead {
            return;
        }
        vitals.cur_hp = (vitals.cur_hp + amount).min(f64::from(vitals.max_hp));
    }
    broadcast_hp_bar(world, target_oid, 0);
}

/// `caster_oid` is 0 when there is no healer.
pub(crate) fn broadcast_hp_bar(world: &mut World, target_oid: i32, caster_oid: i32) {
    let updates = if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        let Some(hp) = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| (v.cur_hp.to_i32(), v.max_hp))
        else {
            return;
        };
        vec![
            (server_packets::status_update_type::MAX_HP, hp.1),
            (server_packets::status_update_type::CUR_HP, hp.0),
        ]
    } else {
        crate::game_loop::stats::regen::npc_status_updates(world, target_oid)
    };
    if updates.is_empty() {
        return;
    }
    broadcast::broadcast_from(
        world,
        target_oid,
        &server_packets::status_update(
            target_oid,
            helpers::is_playable(world, target_oid),
            caster_oid,
            &updates,
        ),
    );
}

/// `Heal` names the effector only if it is a player, and Cubic Heal has its own
/// line; `HealPercent` and `Hp` name any other effector.
#[derive(Clone, Copy)]
enum HealLine {
    Restored,
    RestoredBy,
    Rejuvenating,
}

fn restored_line(caster_oid: i32, target_oid: i32) -> HealLine {
    if caster_oid == target_oid {
        HealLine::Restored
    } else {
        HealLine::RestoredBy
    }
}

/// The effector's name is a plain text parameter, not a player-name one.
fn notify_heal(world: &mut World, caster_oid: i32, target_oid: i32, healed: f64, line: HealLine) {
    // A heal can take the target back out of an HP-conditioned passive's range.
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
    let caster_name = effects::caster_display_name(world, caster_oid);
    let Some(client_id) = helpers::client_for_player(world, target_oid) else {
        return;
    };
    match line {
        HealLine::Rejuvenating => {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::REJUVENATING_HP);
        }
        HealLine::RestoredBy => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1,
            &[SmParam::Text(caster_name), SmParam::Int(healed.to_i32())],
        ),
        HealLine::Restored => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HP_HAS_BEEN_RESTORED,
            &[SmParam::Int(healed.to_i32())],
        ),
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0, |v| v.cur_hp.to_i32());
    helpers::send_to_client(
        world,
        client_id,
        server_packets::status_update(
            target_oid,
            true,
            caster_oid,
            &[(server_packets::status_update_type::CUR_HP, cur_hp)],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, target_oid);
}

/// `HEAL_EFFECT` and its flat add go in before the crit, so a crit triples the
/// flat add too.
fn scaled_heal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    mut amount: f64,
    forced_crit: bool,
) -> f64 {
    use data::model::stats::Stat;
    let CastCtx {
        caster_oid,
        target_oid,
        sps,
        bss,
        heal_caster,
        ..
    } = *ctx;
    let m_atk = effects::caster_m_atk(world, caster_oid);
    amount += formulas::heal::calc_heal(
        m_atk,
        sps,
        bss,
        skill.mp_consume,
        heal_caster,
        ctx.shots_bonus,
        formulas::heal::weapon_grade_mul(
            world
                .objects
                .get_component::<data::model::inventory::Inventory>(&caster_oid)
                .map(|inv| inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand))
                .and_then(|id| world.data.item_data.get(id))
                .map(|t| t.crystal_type),
        ),
    );
    amount *= helpers::stat_value(world, target_oid, Stat::HealEffect, 1.0);
    amount += helpers::stat_value(world, target_oid, Stat::HealEffectAdd, 0.0);
    let mcrit = skill.magic_type == 1 && ctx.roll_mcrit(world, skill);
    if mcrit || forced_crit {
        amount *= 3.0;
        helpers::send_sm_bare_to_player(world, caster_oid, sm_ids::M_CRITICAL);
        let popup = server_packets::ex_magic_attack_info(
            caster_oid,
            target_oid,
            server_packets::magic_attack_info::CRITICAL_HEAL,
        );
        if let Some(c) = helpers::client_for_player(world, caster_oid) {
            helpers::send_to_client(world, c, popup.clone());
        }
        if target_oid != caster_oid
            && let Some(c) = helpers::client_for_player(world, target_oid)
        {
            helpers::send_to_client(world, c, popup);
        }
    }
    amount
}

/// The CP line names any other effector, but the HP line only a player one.
pub(in crate::game_loop::skills) fn hp_cp_heal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    use data::model::stats::Stat;
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if heal_refused(world, target_oid) {
        return;
    }
    let mut amount = power;
    if !skill.is_static() {
        let forced_crit = skill.magic_type == 1
            && crate::game_loop::skills::abnormal::flags_of(world, caster_oid)
                & data::model::skill::effect_flag::HPCPHEAL_CRITICAL
                != 0;
        amount = scaled_heal(world, ctx, skill, amount, forced_crit);
    }
    let Some(vitals) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    let max_hp = effects::max_recoverable_hp(world, target_oid, vitals.max_hp);
    let mut additional_hp = effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionHp,
        world.skill_item_potion,
    );
    let mut additional_combat = effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionCp,
        world.skill_item_potion,
    );
    let heal_amount = amount.min(max_hp - vitals.cur_hp).max(0.0);
    if heal_amount != 0.0 {
        let new_hp = heal_amount + vitals.cur_hp;
        if new_hp + additional_hp > max_hp {
            additional_hp = (max_hp - new_hp).max(0.0);
        }
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
            v.cur_hp = new_hp + additional_hp;
        }
        crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, target_oid);
        if caster_oid != target_oid
            && world
                .objects
                .has_component::<data::model::Player>(&caster_oid)
        {
            let name = effects::caster_display_name(world, caster_oid);
            helpers::send_sm_to_player(
                world,
                target_oid,
                sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1,
                &[
                    SmParam::Text(name),
                    SmParam::Int((heal_amount + additional_hp).to_i32()),
                ],
            );
        } else {
            helpers::send_sm_to_player(
                world,
                target_oid,
                sm_ids::S1_HP_HAS_BEEN_RESTORED,
                &[SmParam::Int((heal_amount + additional_hp).to_i32())],
            );
        }
    }
    if let Some(cp) = world
        .objects
        .get_component::<PlayerVitals>(&target_oid)
        .copied()
    {
        let max_combat = crate::game_loop::helpers::stat_value(
            world,
            target_oid,
            Stat::MaxRecoverableCp,
            f64::from(cp.max_cp),
        );
        let cp_amount = (amount - heal_amount).min(max_combat - cp.cur_cp).max(0.0);
        if cp_amount != 0.0 {
            let new_cp = cp_amount + cp.cur_cp;
            if new_cp + additional_combat > max_combat {
                additional_combat = (max_combat - new_cp).max(0.0);
            }
            if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
                v.cur_cp = new_cp + additional_combat;
            }
            if caster_oid == target_oid {
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::S1_CP_HAS_BEEN_RESTORED,
                    &[SmParam::Int((cp_amount + additional_combat).to_i32())],
                );
            } else {
                let name = effects::caster_display_name(world, caster_oid);
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
                    &[
                        SmParam::Text(name),
                        SmParam::Int((cp_amount + additional_combat).to_i32()),
                    ],
                );
            }
        }
    }
    broadcast_hp_bar(world, target_oid, caster_oid);
    effects::broadcast_vitals(world, target_oid);
}

fn restore_recoverable_hp(world: &mut World, target_oid: i32, amount: f64) -> Option<f64> {
    let max_hp = world.comp_opt::<Vitals>(target_oid)?.max_hp;
    let ceiling = effects::max_recoverable_hp(world, target_oid, max_hp);
    let vitals = world.objects.get_component_mut::<Vitals>(&target_oid)?;
    let healed = amount.min((ceiling - vitals.cur_hp).max(0.0));
    vitals.cur_hp += healed;
    Some(healed)
}

pub(in crate::game_loop::skills) fn heal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if heal_refused(world, target_oid) {
        return;
    }
    let mut amount = power
        + effects::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionHp,
            world.skill_item_potion,
        );
    if !skill.is_static() {
        amount = scaled_heal(world, ctx, skill, amount, false);
    }
    if crate::game_loop::combat::is_npc_oid(target_oid) {
        heal_npc(world, target_oid, amount);
        return;
    }
    let Some(healed) = restore_recoverable_hp(world, target_oid, amount) else {
        return;
    };
    let line = if skill.id == 4051 {
        HealLine::Rejuvenating
    } else if caster_oid != target_oid
        && world
            .objects
            .has_component::<data::model::Player>(&caster_oid)
    {
        HealLine::RestoredBy
    } else {
        HealLine::Restored
    };
    notify_heal(world, caster_oid, target_oid, healed, line);
}

pub(in crate::game_loop::skills) fn heal_percent(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    use data::model::stats::Stat;
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if hp_effect_refused(world, target_oid) {
        return;
    }
    let Some(max_hp) = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| f64::from(v.max_hp))
    else {
        return;
    };
    let mut amount = max_hp * power / 100.0;
    amount += effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionHp,
        world.skill_item_potion,
    );
    if amount > 0.0 {
        let heal_effect = helpers::stat_value(world, target_oid, Stat::HealEffect, 1.0);
        if heal_effect > 1.0 {
            amount *= heal_effect;
        }
        let heal_effect_add = helpers::stat_value(world, target_oid, Stat::HealEffectAdd, 0.0);
        if heal_effect_add > 0.0 {
            amount += heal_effect_add;
        }
    }
    if amount < 0.0 {
        hp_effect_damage(world, caster_oid, target_oid, skill, -amount);
        return;
    }
    if crate::game_loop::combat::is_npc_oid(target_oid) {
        heal_npc(world, target_oid, amount);
        return;
    }
    let Some(healed) = restore_recoverable_hp(world, target_oid, amount) else {
        return;
    };
    notify_heal(
        world,
        caster_oid,
        target_oid,
        healed,
        restored_line(caster_oid, target_oid),
    );
}

pub(in crate::game_loop::skills) fn hp(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    amount: f64,
    percent: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    if hp_effect_refused(world, target_oid) {
        return;
    }
    let Some(v) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    let basic_amount = (amount
        + effects::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionHp,
            world.skill_item_potion,
        ))
    .to_i32();
    let basic = if percent {
        f64::from(helpers::whole_percent(v.max_hp, basic_amount))
    } else {
        f64::from(basic_amount)
    };
    let ceiling = effects::max_recoverable_hp(world, target_oid, v.max_hp);
    let gain = basic.min((ceiling - v.cur_hp).max(0.0));
    if gain < 0.0 {
        hp_effect_damage(world, caster_oid, target_oid, skill, -gain);
        return;
    }
    if gain > 0.0 {
        helpers::absorb_into_hp(world, target_oid, gain);
        effects::broadcast_vitals(world, target_oid);
    }
    notify_heal(
        world,
        caster_oid,
        target_oid,
        gain,
        restored_line(caster_oid, target_oid),
    );
}

fn hp_effect_refused(world: &World, target_oid: i32) -> bool {
    heal_refused(world, target_oid) || npc::is_raid_npc(world, target_oid)
}

/// The CP effects are refused by the HP block too.
fn heal_refused(world: &World, target_oid: i32) -> bool {
    is_dead_or_door(world, target_oid) || abnormal::is_hp_blocked(world, target_oid)
}

pub(crate) fn healable_cp(world: &World, target_oid: i32) -> Option<PlayerVitals> {
    if heal_refused(world, target_oid) {
        return None;
    }
    world.comp_opt::<PlayerVitals>(target_oid).copied()
}

pub(crate) fn is_dead_or_door(world: &World, target_oid: i32) -> bool {
    helpers::is_dead(world, target_oid) || world.has::<Door>(target_oid)
}

/// Not an attack, so no counter, absorb or reflect; the second damage message
/// for the hit follows.
fn hp_effect_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    damage: f64,
) {
    let hit = crate::game_loop::combat::DamageHit {
        magic: skill.magic_type == 1,
        cast_range: skill.cast_range,
        skill_id: skill.id,
        ..crate::game_loop::combat::DamageHit::SKILL
    };
    world.quest_attack_skill = Some(skill.id);
    crate::game_loop::combat::apply_physical_damage(world, caster_oid, target_oid, damage, hit);
    world.quest_attack_skill = None;
    crate::game_loop::combat::send_damage_message(
        world,
        caster_oid,
        target_oid,
        damage.to_i32(),
        hit,
    );
}
