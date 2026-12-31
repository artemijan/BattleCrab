//! HP, MP-free healing and HP drain: `Heal`, `HealPercent`, `HpCpHeal`, the CP
//! heals, `Hp`, `HpDrain`, and the heal messages and HP bar they send.

use super::CastCtx;
use super::magic::{apply_magic_hit, magic_damage};
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::{abnormal, effects};
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::stats::Vitals;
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

    // `HpDrain.instant()`: the drained HP is what's actually removed
    // — CP absorbs first (player targets only; NPCs have no CP),
    // then it's clamped to the target's remaining HP. Java reads both
    // as truncated ints, pre-damage.
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.cur_hp.floor())
        .unwrap_or(0.0);
    let cur_cp = world
        .objects
        .get_component::<data::model::components::stats::PlayerVitals>(&target_oid)
        .map(|v| v.cur_cp.floor())
        .unwrap_or(0.0);
    let drain = if cur_cp > 0.0 {
        if damage < cur_cp {
            0.0
        } else {
            damage - cur_cp
        }
    } else if damage > cur_hp {
        cur_hp
    } else {
        damage
    };
    // Heal the caster by `percentage`% of the drain, overheal-clamped.
    let heal = (percentage / 100.0) * drain;
    if heal > 0.0 && !effects::blocks_life_drain(world, target_oid) {
        helpers::absorb_into_hp(world, caster_oid, heal);
        if let Some(client_id) = helpers::client_for_player(world, caster_oid) {
            let cur = world
                .objects
                .get_component::<Vitals>(&caster_oid)
                .map(|v| v.cur_hp as i32)
                .unwrap_or(0);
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
    restore_cp(world, ctx, |max_cp| {
        if power == 100.0 {
            max_cp
        } else {
            max_cp * power / 100.0
        }
    });
}

/// `CpHeal.instant` — a flat `power` of CP.
pub(in crate::game_loop::skills) fn cp_heal(world: &mut World, ctx: &CastCtx, power: f64) {
    restore_cp(world, ctx, |_| power);
}

/// The body `CpHeal` and `CpHealPercent` share: the dead / door /
/// `isHpBlocked` guards, the clamp to `MAX_RECOVERABLE_CP`, and the restored
/// message, which Java sends even when nothing was restored.
///
/// A potion or elixir adds `ADDITIONAL_POTION_CP` to the amount before the
/// clamp.
fn restore_cp(world: &mut World, ctx: &CastCtx, amount_of: impl Fn(f64) -> f64) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    use data::model::components::stats::PlayerVitals;
    if heal_refused(world, target_oid) {
        return;
    }
    let Some(cp) = world
        .objects
        .get_component::<PlayerVitals>(&target_oid)
        .copied()
    else {
        // NPCs have no CP pool at all.
        return;
    };
    let max_cp = cp.max_cp as f64;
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
    if target_oid != caster_oid {
        let caster_name = effects::caster_display_name(world, caster_oid);
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
            &[SmParam::Text(caster_name), SmParam::Int(amount as i32)],
        );
    } else {
        helpers::send_sm_to_player(
            world,
            target_oid,
            sm_ids::S1_CP_HAS_BEEN_RESTORED,
            &[SmParam::Int(amount as i32)],
        );
    }
}

/// Heal an NPC: clamp against its own max, then refresh the HP bar for
/// everyone watching (Java `broadcastStatusUpdate`). Without the broadcast the
/// server-side heal is invisible — the bar never moves.
///
/// No system messages: there is nobody to send them to. A dead or already-gone
/// target is a no-op, which is why every caller returns straight after.
fn heal_npc(world: &mut World, target_oid: i32, amount: f64) {
    {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        if vitals.dead {
            return;
        }
        vitals.cur_hp = (vitals.cur_hp + amount).min(vitals.max_hp as f64);
    }
    broadcast_hp_bar(world, target_oid, 0);
}

/// The HP bar (`MAX_HP`/`CUR_HP` `StatusUpdate`) to everyone near the object.
/// `caster_oid` is the healer of Java's `broadcastStatusUpdate(effector)`, 0
/// for none.
/// A non-player's carries the MP pair when it changed since its last one
/// (`computeStatusUpdate`, see `regen::npc_status_updates`).
pub(crate) fn broadcast_hp_bar(world: &mut World, target_oid: i32, caster_oid: i32) {
    let updates = if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        let Some(hp) = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| (v.cur_hp as i32, v.max_hp))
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

/// Which line the healed player reads. `Heal` names the effector only when
/// it is a *player* (an NPC's or summon's heal reads as the plain count) and
/// says `REJUVENATING_HP` for Cubic Heal (4051); `HealPercent` and `Hp` name
/// any other effector.
enum HealLine {
    Restored,
    RestoredBy,
    Rejuvenating,
}

/// `HealPercent`/`Hp`'s choice: `effector != effected` names the effector.
fn restored_line(caster_oid: i32, target_oid: i32) -> HealLine {
    if caster_oid != target_oid {
        HealLine::RestoredBy
    } else {
        HealLine::Restored
    }
}

/// Java `Heal`'s message tail: tell the healed player how much landed and who
/// did it, refresh their HP bar, and push the new vitals to their party.
///
/// The effector's name goes in as Java's `addString` (a text parameter, not
/// the pc-name one). Offline targets fall through silently.
fn notify_heal(world: &mut World, caster_oid: i32, target_oid: i32, healed: f64, line: HealLine) {
    // A heal can lift the target back **out** of an HP-conditioned passive's
    // band (Final Frenzy / Final Fortress), which Java notices through
    // `ON_CREATURE_HP_CHANGE`. Both heal writes funnel through here.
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
            &[SmParam::Text(caster_name), SmParam::Int(healed as i32)],
        ),
        HealLine::Restored => helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HP_HAS_BEEN_RESTORED,
            &[SmParam::Int(healed as i32)],
        ),
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.cur_hp as i32)
        .unwrap_or(0);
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

/// The non-static tail `Heal` and `HpCpHeal` share: `+ staticShotBonus +
/// sqrt(mAtkMul · mAtk)`, the recipient's `HEAL_EFFECT` / `HEAL_EFFECT_ADD`
/// (before the crit, so a crit triples the flat add too), the class-balance
/// `PlayerHealingSkillMultipliers` term (1 on this dist), then the magic
/// crit's ×3 with its `M_CRITICAL` line and `ExMagicAttackInfo` popups.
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
        // `Stat.SHOTS_BONUS` scales the spiritshot branch's mAtk multiplier —
        // an enchanted weapon heals for more (`ShotsBonusFinalizer`).
        ctx.shots_bonus,
        // `effector.getActiveWeaponInstance()` — the right hand.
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
    // "Heal critic, since CT2.3 Gracia Final." `skill.isMagic() &&
    // calcCrit(…)`, rolled here and nowhere else in the heal; `forced_crit`
    // is `HpCpHeal`'s second way in, tested after the roll.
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

/// `HpCpHeal`: a heal whose overflow past the HP cap spills into CP. The CP
/// line names the effector whenever it is someone else — an NPC or summon
/// too — while the HP line does so only for a player effector.
///
/// Java adds `ADDITIONAL_POTION_HP` / `_CP` when a potion or elixir carries
/// it; the `AdditionalPotion*` effects that grant them are not ported yet, as
/// for `Heal` and `restore_cp`.
pub(in crate::game_loop::skills) fn hp_cp_heal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
) {
    use data::model::components::stats::PlayerVitals;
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
        // `|| effector.isAffected(EffectFlag.HPCPHEAL_CRITICAL)`, still under
        // `skill.isMagic()`.
        let forced_crit = skill.magic_type == 1
            && crate::game_loop::skills::abnormal::flags_of(world, caster_oid)
                & data::model::skill::effect_flag::HPCPHEAL_CRITICAL
                != 0;
        amount = scaled_heal(world, ctx, skill, amount, forced_crit);
    }
    let Some(vitals) = world.objects.get_component::<Vitals>(&target_oid).copied() else {
        return;
    };
    let max_hp = crate::game_loop::helpers::stat_value(
        world,
        target_oid,
        Stat::MaxRecoverableHp,
        vitals.max_hp as f64,
    );
    // "Additional potion HP/CP": a potion or elixir's bonus rides on top of
    // each half, trimmed to what the recoverable cap leaves.
    let mut additional_hp = effects::potion_bonus(
        world,
        target_oid,
        Stat::AdditionalPotionHp,
        world.skill_item_potion,
    );
    let mut additional_cp = effects::potion_bonus(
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
                    SmParam::Int((heal_amount + additional_hp) as i32),
                ],
            );
        } else {
            helpers::send_sm_to_player(
                world,
                target_oid,
                sm_ids::S1_HP_HAS_BEEN_RESTORED,
                &[SmParam::Int((heal_amount + additional_hp) as i32)],
            );
        }
    }
    if let Some(cp) = world
        .objects
        .get_component::<PlayerVitals>(&target_oid)
        .copied()
    {
        let max_cp = crate::game_loop::helpers::stat_value(
            world,
            target_oid,
            Stat::MaxRecoverableCp,
            cp.max_cp as f64,
        );
        let cp_amount = (amount - heal_amount).min(max_cp - cp.cur_cp).max(0.0);
        if cp_amount != 0.0 {
            let new_cp = cp_amount + cp.cur_cp;
            if new_cp + additional_cp > max_cp {
                additional_cp = (max_cp - new_cp).max(0.0);
            }
            if let Some(v) = world.objects.get_component_mut::<PlayerVitals>(&target_oid) {
                v.cur_cp = new_cp + additional_cp;
            }
            if caster_oid != target_oid {
                let name = effects::caster_display_name(world, caster_oid);
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1,
                    &[
                        SmParam::Text(name),
                        SmParam::Int((cp_amount + additional_cp) as i32),
                    ],
                );
            } else {
                helpers::send_sm_to_player(
                    world,
                    target_oid,
                    sm_ids::S1_CP_HAS_BEEN_RESTORED,
                    &[SmParam::Int((cp_amount + additional_cp) as i32)],
                );
            }
        }
    }
    // `broadcastStatusUpdate`: the bar for everyone watching, and the
    // healed player's own pools and party row.
    broadcast_hp_bar(world, target_oid, caster_oid);
    effects::broadcast_vitals(world, target_oid);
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
    // A potion or elixir's `ADDITIONAL_POTION_HP`, ahead of the shot terms.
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
    // `Heal.java`: `min(amount, max(0, getMaxRecoverableHp() -
    // getCurrentHp()))` — the ceiling is the *recoverable* cap, not
    // the pool, which is what Noblesse Harmony/Symphony lower.
    let ceiling = {
        let base = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| v.max_hp as f64)
            .unwrap_or(0.0);
        crate::game_loop::helpers::stat_value(
            world,
            target_oid,
            data::model::stats::Stat::MaxRecoverableHp,
            base,
        )
    };
    let healed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        let amount = amount.min((ceiling - vitals.cur_hp).max(0.0));
        vitals.cur_hp += amount;
        amount
    };
    // Cubic Heal has its own line; otherwise only a *player* effector is
    // named.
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
        .map(|v| v.max_hp as f64)
    else {
        return;
    };
    // Java `full = power == 100.0`, else `maxHp * power / 100`; then a
    // potion's `ADDITIONAL_POTION_HP`, and on a positive amount `HEAL_EFFECT`
    // (only above 1) and `HEAL_EFFECT_ADD` (only above 0).
    use data::model::stats::Stat;
    let mut amount = if power == 100.0 {
        max_hp
    } else {
        max_hp * power / 100.0
    };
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
    let ceiling =
        crate::game_loop::helpers::stat_value(world, target_oid, Stat::MaxRecoverableHp, max_hp);
    let healed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&target_oid) else {
            return;
        };
        // `getMaxRecoverableHp()`, not the pool.
        let amount = amount.min((ceiling - vitals.cur_hp).max(0.0));
        vitals.cur_hp += amount;
        amount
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
    // `int basicAmount = _amount`, plus a potion's `ADDITIONAL_POTION_HP`
    // (the `+=` truncates it back to an int). `PER`: `(getMaxHp() *
    // basicAmount) / 100` — int arithmetic, truncated.
    let basic_amount = (amount
        + effects::potion_bonus(
            world,
            target_oid,
            data::model::stats::Stat::AdditionalPotionHp,
            world.skill_item_potion,
        )) as i32;
    let basic = if percent {
        f64::from(v.max_hp * basic_amount / 100)
    } else {
        f64::from(basic_amount)
    };
    let ceiling = crate::game_loop::helpers::stat_value(
        world,
        target_oid,
        data::model::stats::Stat::MaxRecoverableHp,
        v.max_hp as f64,
    );
    let gain = basic.min((ceiling - v.cur_hp).max(0.0));
    if gain < 0.0 {
        hp_effect_damage(world, caster_oid, target_oid, skill, -gain);
        return;
    }
    if gain > 0.0 {
        helpers::absorb_into_hp(world, target_oid, gain);
        effects::broadcast_vitals(world, target_oid);
    }
    // The restored line, sent even for 0.
    notify_heal(
        world,
        caster_oid,
        target_oid,
        gain,
        restored_line(caster_oid, target_oid),
    );
}

/// `Hp`/`HealPercent.instant`'s opening gate, ahead of both the heal and the
/// damage branch: `isDead() || isDoor() || isHpBlocked() || isRaid()`.
fn hp_effect_refused(world: &World, target_oid: i32) -> bool {
    heal_refused(world, target_oid) || npc::is_raid_npc(world, target_oid)
}

/// The opening gate of `Heal`, `HpCpHeal`, `CpHeal`, `CpHealPercent` and `Cp`:
/// `effected.isDead() || effected.isDoor() || effected.isHpBlocked()` (the CP
/// effects read the *HP* block too).
pub(crate) fn heal_refused(world: &World, target_oid: i32) -> bool {
    is_dead_or_door(world, target_oid) || abnormal::is_hp_blocked(world, target_oid)
}

pub(crate) fn is_dead_or_door(world: &World, target_oid: i32) -> bool {
    helpers::is_dead(world, target_oid) || world.has::<Door>(target_oid)
}

/// `Hp`/`HealPercent`'s negative branch: `effected.reduceCurrentHp(damage,
/// effector, skill, false, false, false, false)` — not `doAttack`, so no
/// counter, absorb or reflect — then `effector.sendDamageMessage(effected,
/// skill, (int) damage, false, false)`, the second damage line for the hit.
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
        damage as i32,
        hit,
    );
}
