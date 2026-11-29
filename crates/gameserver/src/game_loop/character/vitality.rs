//! The vitality system — port of the `PlayerStat` vitality half plus
//! `Attackable.getVitalityPoints`.
//!
//! Vitality — Essence's Sayha's Grace — is a per-character pool (0..=3 500 000,
//! `characters.vitality_points`) that monster kills drain and that multiplies
//! exp/sp while any of it is left (`RateVitalityExpMultiplier` = ×3 on this
//! dist). `EnableVitality = True` here, so the whole system is live.
//!
//! Java splits this across `PlayerStat` (the pool + the bonus multipliers) and
//! `Attackable` (how much a given kill costs); both live here, since the Rust
//! `Player` is a plain component rather than an object with a stat sub-object.
//!
//! **Verified inert, not a gap:** `Stat.VITALITY_CONSUME_RATE` (a per-player
//! multiplier on the consumed amount) and `Stat.BONUS_EXP`/`BONUS_SP` (skill-
//! and item-granted flat exp/sp bonuses) are not in the modelled `Stat` set, so
//! each reads as its identity (1 / 0 / 0). **That is exact on this dist**: a
//! sweep of `data/stats/skills` finds **zero** skills granting any of the
//! three, so nothing could ever move them off their identity. They are noted
//! at the two arithmetic sites for whoever ports a later chronicle, not left
//! as TODOs — there is no work here to do.
//!
//! The daily (+`MAX/4`) and weekly (full) refills that
//! `DailyTaskManager.resetVitalityDaily`/`resetVitalityWeekly` apply at 06:30
//! land in [`reset_vitality`] (G33), driven by the `daily_tasks` scheduler — so
//! vitality no longer only ever drains.

use crate::game_loop::helpers::send_to_player;
use crate::model::components::player::{LIMITED_SAYHA_GRACE_ENDTIME, PlayerVariables};
use crate::model::components::social::PartyRef;
use crate::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS, Player};
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Java `Player.isLucky()` — the newbie skill that, under level 10, exempts a
/// character from both the death exp penalty and vitality consumption. Shared
/// with the death path rather than reimplemented: two copies of one predicate
/// is two places for the level bound to drift.
use crate::game_loop::combat::death::is_lucky;
use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;

/// `PlayerStat.getVitalityPoints` — the stored pool, clamped. (Java's
/// subclass branch is absent: no subclasses on this dist, `class_index` is
/// always 0.)
pub(crate) fn vitality_points(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| {
            p.vitality_points
                .clamp(MIN_VITALITY_POINTS, MAX_VITALITY_POINTS)
        })
        .unwrap_or(0)
}

/// `PlayerStat.getVitalityExpBonus` — the exp/sp multiplier vitality itself
/// contributes:
///
/// ```java
/// if (getVitalityPoints() > 0) return getValue(Stat.VITALITY_EXP_RATE, RatesConfig.RATE_VITALITY_EXP_MULTIPLIER);
/// if (getActiveChar().getLimitedSayhaGraceEndTime() > System.currentTimeMillis()) return RatesConfig.RATE_LIMITED_SAYHA_GRACE_EXP_MULTIPLIER;
/// return 1;
/// ```
///
/// Essence reads the stat with `getValue` (`base · mul + add`) where
/// Salvation read `getMul`, so a flat `VITALITY_EXP_RATE` now counts too. An
/// empty pool still pays while a Limited Sayha's Grace is running.
pub(crate) fn vitality_exp_bonus(world: &World, object_id: i32) -> f64 {
    if vitality_points(world, object_id) > 0 {
        return crate::game_loop::helpers::stat_value(
            world,
            object_id,
            crate::model::stats::Stat::VitalityExpRate,
            world.cfg.rates.rate_vitality_exp_multiplier,
        );
    }
    let limited_until = world
        .objects
        .get_component::<PlayerVariables>(&object_id)
        .map_or(0, |v| v.get_long(LIMITED_SAYHA_GRACE_ENDTIME, 0));
    if limited_until > commons::util::now_millis() {
        world.cfg.rates.rate_limited_sayha_grace_exp_multiplier
    } else {
        1.0
    }
}

/// `PlayerStat.getExpBonusMultiplier`: start at 1, add the vitality bonus's
/// and `BONUS_EXP`'s excess over 1, floor at 1, and clamp to `MaxExpBonus`
/// when that is positive.
pub(crate) fn exp_bonus_multiplier(world: &World, object_id: i32) -> f64 {
    bonus_multiplier(
        world,
        object_id,
        crate::model::stats::Stat::BonusExp,
        world.cfg.character.max_bonus_exp,
    )
}

/// `PlayerStat.getSpBonusMultiplier`, the same shape over `BONUS_SP` and
/// `MaxSpBonus`.
pub(crate) fn sp_bonus_multiplier(world: &World, object_id: i32) -> f64 {
    bonus_multiplier(
        world,
        object_id,
        crate::model::stats::Stat::BonusSp,
        world.cfg.character.max_bonus_sp,
    )
}

fn bonus_multiplier(
    world: &World,
    object_id: i32,
    stat: crate::model::stats::Stat,
    max: f64,
) -> f64 {
    let vitality = vitality_exp_bonus(world, object_id);
    let skills = 1.0 + crate::game_loop::helpers::stat_value(world, object_id, stat, 0.0) / 100.0;
    let mut bonus = 1.0;
    if vitality > 1.0 {
        bonus += vitality - 1.0;
    }
    if skills > 1.0 {
        bonus += skills - 1.0;
    }
    bonus = bonus.max(1.0);
    if max > 0.0 {
        bonus = bonus.min(max);
    }
    bonus
}

/// `PlayerStat.setVitalityPoints(value)`, the one-argument overload: clamp,
/// store, and — new in Essence — push `ExVitalityPointInfo`. No messages, no
/// UserInfo. Returns false when there is no player to store on.
fn store_vitality_points(world: &mut World, object_id: i32, value: i32) -> bool {
    let points = value.clamp(MIN_VITALITY_POINTS, MAX_VITALITY_POINTS);
    let Some(p) = world.objects.get_component_mut::<Player>(&object_id) else {
        return false;
    };
    p.vitality_points = points;
    send_to_player(
        world,
        object_id,
        crate::network::enter_world::ex_vitality_point_info(points),
    );
    true
}

/// `PlayerStat.setVitalityPoints(value, quiet)` — clamp, store, and (unless
/// quiet) tell the player what changed. Returns true if the pool moved.
///
/// The notification set is Java's, in Java's order: the increased/decreased
/// line first, the store (whose own `ExVitalityPointInfo` goes out here), the
/// at-maximum / fully-exhausted edge line, then `ExVitalityPointInfo` again,
/// the `broadcastUserInfo` pair (Java scopes it to the `VITA_FAME` component;
/// this port resends the whole packet — the same approach the rest of the
/// port takes to component-scoped UserInfo updates), and finally the party
/// window's vitality field. Essence sends the edge lines whether or not the
/// change is quiet.
///
/// It closes, like Java, with the InventoryUpdate of every item whose skill
/// carries a `VITALITY_POINT_UP` effect (the client greys them out at the
/// cap) — [`send_vitality_items_update`].
///
/// **Deliberate deviation, at operator request:** the
/// `YOUR_SAYHA_S_GRACE_HAS_DECREASED` line is *not* sent. It used to fire on
/// essentially every kill; Essence routes kills through the one-argument store
/// instead, so the line is now reachable only from a non-quiet admin set.
pub(crate) fn set_vitality_points(
    world: &mut World,
    object_id: i32,
    value: i32,
    quiet: bool,
) -> bool {
    let points = value.clamp(MIN_VITALITY_POINTS, MAX_VITALITY_POINTS);
    let current = vitality_points(world, object_id);
    if points == current || world.objects.get_component::<Player>(&object_id).is_none() {
        return false;
    }

    // Java also sends `YOUR_SAYHA_S_GRACE_HAS_DECREASED` on the `points <
    // current` leg; suppressed here on purpose (see the doc comment above).
    if !quiet && points > current {
        send_sm(world, object_id, sm_ids::YOUR_SAYHA_S_GRACE_HAS_INCREASED);
    }

    store_vitality_points(world, object_id, points);

    if points == MIN_VITALITY_POINTS {
        send_sm(
            world,
            object_id,
            sm_ids::YOUR_SAYHA_S_GRACE_IS_FULLY_EXHAUSTED,
        );
    } else if points == MAX_VITALITY_POINTS {
        send_sm(world, object_id, sm_ids::YOUR_SAYHA_S_GRACE_IS_AT_MAXIMUM);
    }

    send_to_player(
        world,
        object_id,
        crate::network::enter_world::ex_vitality_point_info(points),
    );
    // Java `broadcastUserInfo(UserInfoType.VITA_FAME)`: UserInfo to self *and*
    // CharInfo to everyone who can see them.
    super::player_info::broadcast_user_info(world, object_id);
    notify_party_vitality(world, object_id);
    send_vitality_items_update(world, object_id);
    true
}

/// The InventoryUpdate `PlayerStat.setVitalityPoints` and
/// `VitalityPointUp` close with: every inventory item whose template has a
/// skill with a `VITALITY_POINT_UP` effect, in inventory order. Nothing when
/// there are none.
pub(crate) fn send_vitality_items_update(world: &mut World, object_id: i32) {
    let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&object_id)
    else {
        return;
    };
    let changes: Vec<_> = inv
        .items()
        .iter()
        .filter(|item| {
            world.data.item_data.get(item.item_id).is_some_and(|t| {
                t.item_skills.iter().any(|&(id, level)| {
                    world.data.skill_data.get(id, level).is_some_and(|s| {
                        s.has_effect(|e| {
                            matches!(
                                e,
                                crate::model::skill::effects::SkillEffect::VitalityPointUp { .. }
                            )
                        })
                    })
                })
            })
        })
        .map(|item| crate::model::inventory::ItemChange::Modified(*item))
        .collect();
    if !changes.is_empty() {
        super::inventory::send_inventory_update(world, object_id, changes);
    }
}

/// `Player.setLimitedSayhaGraceEndTime`: only a later end time than the stored
/// one is kept; the boost and vitality tooltips refresh. `false` when the
/// stored time is already at least as late.
pub(crate) fn set_limited_sayha_grace_end_time(
    world: &mut World,
    object_id: i32,
    end_time: i64,
) -> bool {
    let Some(vars) = world
        .objects
        .get_component_mut::<PlayerVariables>(&object_id)
    else {
        return false;
    };
    if end_time <= vars.get_long(LIMITED_SAYHA_GRACE_ENDTIME, 0) {
        return false;
    }
    vars.set(LIMITED_SAYHA_GRACE_ENDTIME, end_time);
    send_vitality_boost(world, object_id);
    true
}

/// `Player.setSayhaGraceSupportEndTime`: only when no support is still
/// running, store the new end and refresh the boost and vitality tooltips.
pub(crate) fn set_sayha_grace_support_end_time(world: &mut World, object_id: i32, end_time: i64) {
    use crate::model::components::player::SAYHA_GRACE_SUPPORT_ENDTIME;
    let Some(vars) = world
        .objects
        .get_component_mut::<PlayerVariables>(&object_id)
    else {
        return;
    };
    if vars.get_long(SAYHA_GRACE_SUPPORT_ENDTIME, 0) >= commons::util::now_millis() {
        return;
    }
    vars.set(SAYHA_GRACE_SUPPORT_ENDTIME, end_time);
    send_vitality_boost(world, object_id);
}

/// `Player.sendUserBoostStat`: the three `ExUserBoostStat` rows and the
/// vitality tooltip, 300 ms out and folded into one while a send is pending.
/// A full `UserInfo` asks for it (`UserInfo.runImpl`, on its `VITA_FAME`
/// block), as does every `ExpModify` pump.
pub(crate) fn send_user_boost_stat(world: &mut World, object_id: i32) {
    use crate::model::components::stats::UserBoostStatPending;
    if world
        .objects
        .has_component::<UserBoostStatPending>(&object_id)
    {
        return;
    }
    world
        .objects
        .add_components(&object_id, UserBoostStatPending);
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(300),
        crate::scheduler::ScheduledTask::UserBoostStat { object_id },
    );
}

/// The task body: Java builds each `ExUserBoostStat` from the player's stats
/// as they stand when it runs.
pub(crate) fn run_user_boost_stat(world: &mut World, object_id: i32) {
    use crate::model::stat_finalize::finalize;
    use crate::model::stats::Stat;
    world
        .objects
        .remove_component::<crate::model::components::stats::UserBoostStatPending>(&object_id);
    let Some(mods) = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&object_id)
    else {
        return;
    };
    let value = |stat: Stat| finalize(mods, stat, 0.0);
    let vitality_percent = (vitality_exp_bonus(world, object_id) * 100.0) as i32;
    let rows = [
        (
            crate::network::enter_world::BOOST_VITALITY,
            u8::from(vitality_percent > 0),
            if vitality_percent > 0 {
                vitality_percent
            } else {
                0
            },
        ),
        (
            BOOST_BUFFS,
            value(Stat::BonusExpBuffs) as i32 as u8,
            (value(Stat::ActiveBonusExp) * 10.0) as i32,
        ),
        (
            BOOST_PASSIVE,
            value(Stat::BonusExpPassives) as i32 as u8,
            ((value(Stat::BonusExp) - value(Stat::ActiveBonusExp)) * 10.0) as i32,
        ),
    ];
    for (kind, count, bonus) in rows {
        send_to_player(
            world,
            object_id,
            crate::network::enter_world::ex_user_boost_stat(kind, count, bonus as i16),
        );
    }
    if world.cfg.character.enable_vitality {
        send_vitality_effect_info(world, object_id);
    }
}

/// `BonusExpType.BUFFS` and `PASSIVE` — the other two `ExUserBoostStat` rows.
const BOOST_BUFFS: u8 = 2;
const BOOST_PASSIVE: u8 = 3;

/// `ExUserBoostStat(VITALITY)` then `ExVitalityEffectInfo`, the pair
/// `setSayhaGraceSupportEndTime`/`setLimitedSayhaGraceEndTime` send.
fn send_vitality_boost(world: &World, object_id: i32) {
    let bonus = vitality_exp_bonus(world, object_id);
    let percent = (bonus * 100.0) as i32;
    send_to_player(
        world,
        object_id,
        crate::network::enter_world::ex_user_boost_stat(
            crate::network::enter_world::BOOST_VITALITY,
            u8::from(percent > 0),
            if percent > 0 { percent as i16 } else { 0 },
        ),
    );
    send_vitality_effect_info(world, object_id);
}

/// `new ExVitalityEffectInfo(player)`.
fn send_vitality_effect_info(world: &World, object_id: i32) {
    let bonus = vitality_exp_bonus(world, object_id);
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let items_used = world
        .objects
        .get_component::<PlayerVariables>(&object_id)
        .map_or(0, |v| {
            v.get_int(crate::model::components::player::VITALITY_ITEMS_USED, 0)
        });
    send_to_player(
        world,
        object_id,
        crate::network::enter_world::ex_vitality_effect_info(
            p,
            bonus,
            items_used,
            world.cfg.rates.vitality_max_items_allowed,
        ),
    );
}

/// `PlayerStat.updateVitalityPoints(value, useRates, quiet)` — apply a *delta*
/// to the pool, optionally through the gain/lost rate config.
///
/// `value` is signed: negative consumes (a monster kill), positive restores (a
/// vitality item, the daily refill). Returns true if the pool moved.
///
/// Like Java, this ends in the **one-argument** store: the gauge packet and,
/// when the pool hits empty, the exhausted line — nothing else. Java's
/// `quiet` parameter is unused there too, so it is not taken.
pub(crate) fn update_vitality_points(
    world: &mut World,
    object_id: i32,
    value: i32,
    use_rates: bool,
) -> bool {
    // `Player.updateVitalityPoints`: the Season Pass sustention holds the
    // pool where it is.
    if crate::game_loop::character::hunt_pass::sustention_on(world, object_id) {
        return false;
    }
    if value == 0 || !world.cfg.character.enable_vitality {
        return false;
    }

    let mut points = value as f64;
    if use_rates {
        if is_lucky(world, object_id) {
            return false;
        }
        if points < 0.0 {
            // `double consumeRate = getMul(VITALITY_CONSUME_RATE, 1); if
            // (consumeRate <= 0) return; points *= consumeRate;` — the
            // Vitality Replenishing Herb family (skill 2580, -10 %) is what
            // grants it. The note that used to sit here said no skill on this
            // dist does; the herbs drop from the Schuttgart golems
            // (22801-22808), which this dist spawns, so it was reachable all
            // along.
            let rate = consume_rate(world, object_id);
            if rate <= 0.0 {
                // Java's early return. It is **shape, not behaviour**: falling
                // through with `points *= 0.0` reaches the same place, since a
                // zero delta leaves the total unchanged and this function
                // reports "nothing happened" for that. Kept so the two read
                // alike, not because a test can tell them apart.
                return false;
            }
            points *= rate;
        }
        // Java's two branches read `points > 0` *after* the consume scaling, so
        // a rate that flipped the sign would take the other branch; kept as-is.
        if points > 0.0 {
            points *= world.cfg.rates.rate_vitality_gain;
        } else {
            points *= world.cfg.rates.rate_vitality_lost;
        }
    }

    let current = vitality_points(world, object_id);
    let target = if points > 0.0 {
        (current as f64 + points).min(MAX_VITALITY_POINTS as f64)
    } else {
        (current as f64 + points).max(MIN_VITALITY_POINTS as f64)
    };
    if (target - current as f64).abs() <= 1e-6 {
        return false;
    }
    let target = target as i32;
    if !store_vitality_points(world, object_id, target) {
        return false;
    }
    if target == MIN_VITALITY_POINTS {
        send_sm(
            world,
            object_id,
            sm_ids::YOUR_SAYHA_S_GRACE_IS_FULLY_EXHAUSTED,
        );
    }
    true
}

/// `Attackable.getVitalityPoints(level, exp, isBoss)` — what a kill costs, as a
/// **negative** delta (Java returns `-points`; a zero means "no change").
///
/// `npc_level`/`exp_reward` are the killed monster's; `player_level` the
/// killer's. Essence drops Salvation's level-85 split: the divisor is always
/// `VitalityConsumeByMob`/`ByBoss` (2250 / 1125), and a kill costs at least 5
/// points below level 40 and at least 100 from 40 up.
pub(crate) fn kill_vitality_delta(
    world: &World,
    npc_level: i32,
    npc_exp_reward: f64,
    player_level: i32,
    exp: f64,
    is_boss: bool,
) -> i32 {
    let consume_by_boss = world.cfg.npc.vitality_consume_by_boss;
    if npc_level <= 0 || npc_exp_reward <= 0.0 || (is_boss && consume_by_boss == 0) {
        return 0;
    }
    let level_gap = (player_level - npc_level).max(1) as f64;
    let divisor = if is_boss {
        consume_by_boss as f64
    } else {
        world.cfg.npc.vitality_consume_by_mob as f64
    };
    // Java: `Math.max((int) ((exp / divisor) * levelGap), level < 40 ? 5 : 100)`
    // — the int cast truncates before the max.
    let points = ((exp / divisor) * level_gap) as i32;
    -points.max(if player_level < 40 { 5 } else { 100 })
}

// ---------------------------------------------------------------------------
// Local send helpers (the same shape `reco.rs` uses)
// ---------------------------------------------------------------------------

/// The `PartySmallWindowUpdate` vitality piggyback (Java adds the
/// `VITALITY_POINTS` component type and broadcasts to the other members).
fn notify_party_vitality(world: &World, object_id: i32) {
    if world
        .objects
        .get_component::<PartyRef>(&object_id)
        .is_none()
    {
        return;
    }
    crate::game_loop::party::notify_party_vitality_points(world, object_id);
}

/// The daily-add step (`MAX_VITALITY_POINTS / 4`, Java `resetVitalityDaily`).
const VITALITY_DAILY_ADD: i32 = MAX_VITALITY_POINTS / 4;

/// Java `DailyTaskManager.resetVitalityDaily` / `resetVitalityWeekly`: the daily
/// refill that keeps vitality from only ever draining (G33). Called by the
/// daily-reset task. On `weekly` the pool is set to max; otherwise `MAX/4` is
/// added. Applies to online players (through `set_vitality_points`, so the
/// gauge and notices update) and the offline population (a DB `CASE WHEN`).
/// No-op unless `enable_vitality`.
pub(crate) fn reset_vitality(world: &mut World, weekly: bool) {
    if !world.cfg.character.enable_vitality {
        return;
    }

    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        let target = if weekly {
            MAX_VITALITY_POINTS
        } else {
            vitality_points(world, oid) + VITALITY_DAILY_ADD
        };
        // Java passes `quiet = false` — players see the vitality-increased line.
        set_vitality_points(world, oid, target, false);
    }

    // Offline characters + every subclass row (Java's two `CASE WHEN` UPDATEs).
    let _ = world
        .db
        .send(crate::db::DbCommand::ResetVitality { weekly });
}

/// `getMul(Stat.VITALITY_CONSUME_RATE, 1)` — the multiplier on vitality
/// **loss**, 1.0 for a character with no such buff up.
fn consume_rate(world: &World, object_id: i32) -> f64 {
    world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&object_id)
        .map_or(1.0, |mods| {
            crate::model::stat_finalize::finalize(
                mods,
                crate::model::stats::Stat::VitalityConsumeRate,
                1.0,
            )
        })
}
