//! The Essence class point pools (`Player.setDeathPoints` and its siblings):
//! the setters with their status gauges, the enter-world restore and logout
//! store, and the per-hit and per-kill gains `Creature` hands out.
//!
//! What *spends* the points (the `Modify*Points` effects and the
//! `*PointsSkillCondition`s) is skill work and lands in E7.

use super::class_change::{ClassKind, class_kind};
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::player::{
    ASSASSINATION_POINT_COUNT, BEAST_POINT_COUNT, ClassPoints, DEATH_POINT_COUNT,
    LIGHT_POINT_COUNT, PlayerVariables, WOLF_POINT_COUNT,
};
use crate::model::skill::condition::PointPool;
use crate::network::server_packets::{self, status_update_type as su};
use crate::world::World;

/// `Player.DEATH_POINTS_PASSIVE` — its level sets the death-point cap.
const DEATH_POINTS_PASSIVE: i32 = 45352;
/// `Player.DEVASTATING_MIND` — the buff whose level tracks every 100 points.
const DEVASTATING_MIND: i32 = 45300;
/// `CommonSkill.BRUTALITY` — while it runs, an Assassin's kills pay 10 000.
const BRUTALITY: i32 = 87366;

/// The player's pools, created with Java's defaults on first touch. `None`
/// for anything that is not a player.
fn points_mut(world: &mut World, oid: i32) -> Option<&mut ClassPoints> {
    if !world.objects.has_component::<Player>(&oid) {
        return None;
    }
    if !world.objects.has_component::<ClassPoints>(&oid) {
        world.objects.add_components(&oid, ClassPoints::default());
    }
    world.objects.get_component_mut::<ClassPoints>(&oid)
}

/// The player's pools as they stand, Java's defaults if never touched.
pub(crate) fn points(world: &World, oid: i32) -> ClassPoints {
    world
        .objects
        .get_component::<ClassPoints>(&oid)
        .cloned()
        .unwrap_or_default()
}

/// One `StatusUpdate` being built: Java's `LinkedHashMap`, so a second `put`
/// of a type replaces its value in place.
#[derive(Default)]
struct Gauges {
    updates: Vec<(u8, i32)>,
    visible: bool,
}

impl Gauges {
    /// `StatusUpdate.addUpdate`, including the playable visibility rule.
    fn put(&mut self, kind: u8, value: i32) {
        match self.updates.iter_mut().find(|(k, _)| *k == kind) {
            Some(entry) => entry.1 = value,
            None => self.updates.push((kind, value)),
        }
        if matches!(kind, su::CUR_DP | su::CUR_BP) {
            self.visible = true;
        }
    }
}

/// `Creature.computeStatusUpdate` for a pool gauge: the entry goes in only if
/// it moved since the last one sent. A maximum that moved drags its current
/// value in with it (DP, BP and AP), and the AP one sends `ExMax` first.
fn compute(world: &World, oid: i32, points: &mut ClassPoints, gauges: &mut Gauges, kind: u8) {
    let value = match kind {
        su::CUR_DP => points.death,
        su::MAX_DP => points.max_death,
        su::CUR_BP => points.beast,
        su::MAX_BP => points.max_beast,
        su::CUR_AP => points.assassination,
        su::MAX_AP => points.max_assassination,
        su::CUR_LP => points.light,
        su::MAX_LP => points.max_light,
        su::CUR_WP => points.wolf,
        _ => points.max_wolf,
    };
    if points.sent.get(&kind) == Some(&value) {
        return;
    }
    points.sent.insert(kind, value);
    gauges.put(kind, value);
    match kind {
        su::MAX_DP => gauges.put(su::CUR_DP, points.death),
        su::MAX_BP => gauges.put(su::CUR_BP, points.beast),
        su::MAX_AP => {
            helpers::send_to_player(world, oid, server_packets::ex_max());
            gauges.put(su::CUR_AP, points.assassination);
        }
        _ => {}
    }
}

/// Write `value` into one pool through `set`, then send its `(max, cur)`
/// gauge pair the way every setter ends.
fn store_and_send(
    world: &mut World,
    oid: i32,
    (max_kind, cur_kind): (u8, u8),
    set: impl FnOnce(&mut ClassPoints),
) {
    let Some(mut points) = points_mut(world, oid).map(|p| {
        set(p);
        p.clone()
    }) else {
        return;
    };
    let mut gauges = Gauges::default();
    compute(world, oid, &mut points, &mut gauges, max_kind);
    compute(world, oid, &mut points, &mut gauges, cur_kind);
    if let Some(p) = world.objects.get_component_mut::<ClassPoints>(&oid) {
        p.sent = points.sent;
    }
    // Java sends the packet even when nothing moved.
    helpers::send_to_player(
        world,
        oid,
        server_packets::status_update_visible(oid, gauges.visible, &gauges.updates),
    );
}

/// `Player.setDeathPoints`: the cap follows Death Points (45352) at 500, 700
/// or 1000 per level, the value is clamped into it, and Devastating Mind
/// (45300) is re-cast at one level per 100 points, or taken off below 100.
pub(crate) fn set_death_points(world: &mut World, oid: i32, value: i32) {
    let cap =
        match crate::game_loop::skills::cast::known_skill_level(world, oid, DEATH_POINTS_PASSIVE) {
            Some(1) => Some(500),
            Some(2) => Some(700),
            Some(3) => Some(1000),
            _ => None,
        };
    let Some(death) = points_mut(world, oid).map(|p| {
        if let Some(cap) = cap {
            p.max_death = cap;
        }
        p.death = value.clamp(0, p.max_death.max(0));
        p.death
    }) else {
        return;
    };

    let expected = death / 100;
    let current = crate::game_loop::skills::effects::maybe_buff_level(world, oid, DEVASTATING_MIND);
    if expected > 0 {
        if current != Some(expected) {
            crate::game_loop::skills::effects::handle_buff_expire(world, oid, DEVASTATING_MIND);
            if let Some(skill) =
                crate::game_loop::skills::skill_by_id(world, DEVASTATING_MIND, expected)
            {
                crate::game_loop::skills::effects::apply_skill_effects(world, oid, oid, &skill);
            }
        }
    } else if current.is_some() {
        crate::game_loop::skills::effects::handle_buff_expire(world, oid, DEVASTATING_MIND);
    }

    store_and_send(world, oid, (su::MAX_DP, su::CUR_DP), |_| {});
}

/// `Player.calculateMaxBeastPoints`: 1000 for a base class; from the first
/// transfer on, `1000 + 377.24 × CON bonus` (or `975 × CON bonus` from CON
/// 45), four times that after the second; plus `BEAST_POINTS_ADD`
/// (`ModifyBeastPointsMax`). The current value is not re-clamped.
pub(crate) fn calculate_max_beast_points(world: &mut World, oid: i32) {
    use crate::model::stats::BaseStat;

    let Some(class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return;
    };
    let class_level = helpers::class_level(world, class_id);
    let mut base = 1000.0;
    if class_level > 1 {
        let con = world
            .objects
            .get_component::<crate::model::components::stats::BaseStats>(&oid)
            .map_or(0, |b| b.con);
        let con_bonus = world.data.stat_bonus.bonus(BaseStat::Con, con).max(1.0);
        base += 377.24 * con_bonus;
        if con >= 45 {
            base = 975.0 * con_bonus;
        }
        if class_level > 2 {
            base *= 4.0;
        }
    }
    let add = helpers::stat_value(world, oid, crate::model::stats::Stat::BeastPointsAdd, 0.0);
    if let Some(p) = points_mut(world, oid) {
        p.max_beast = (base + add) as i32;
    }
}

pub(crate) fn set_beast_points(world: &mut World, oid: i32, value: i32) {
    store_and_send(world, oid, (su::MAX_BP, su::CUR_BP), |p| {
        p.beast = value.clamp(0, p.max_beast.max(0));
    });
}

pub(crate) fn set_assassination_points(world: &mut World, oid: i32, value: i32) {
    store_and_send(world, oid, (su::MAX_AP, su::CUR_AP), |p| {
        p.assassination = value.clamp(0, p.max_assassination.max(0));
    });
}

pub(crate) fn set_light_points(world: &mut World, oid: i32, value: i32) {
    store_and_send(world, oid, (su::MAX_LP, su::CUR_LP), |p| {
        p.light = value.clamp(0, p.max_light.max(0));
    });
}

pub(crate) fn set_wolf_points(world: &mut World, oid: i32, value: i32) {
    store_and_send(world, oid, (su::MAX_WP, su::CUR_WP), |p| {
        p.wolf = value.clamp(0, p.max_wolf.max(0));
    });
}

/// The `Modify*Points` effects: `player.setXPoints(getXPoints() + amount)`,
/// or for the `…Max` ones `setMaxXPoints(getMaxXPoints() + amount)` and then
/// `setXPoints(getXPoints())`. A non-player target has no pools.
pub(crate) fn modify(world: &mut World, oid: i32, pool: PointPool, amount: i32, max: bool) {
    if !world.objects.has_component::<Player>(&oid) {
        return;
    }
    let cur = points(world, oid);
    if max && let Some(p) = points_mut(world, oid) {
        match pool {
            PointPool::Light => p.max_light += amount,
            PointPool::Wolf => p.max_wolf += amount,
            PointPool::Assassination => p.max_assassination += amount,
            // No instant `…Max` effect exists for these two.
            PointPool::Death | PointPool::Beast => {}
        }
    }
    let delta = if max { 0 } else { amount };
    match pool {
        PointPool::Death => set_death_points(world, oid, cur.death + delta),
        PointPool::Beast => set_beast_points(world, oid, cur.beast + delta),
        PointPool::Assassination => set_assassination_points(world, oid, cur.assassination + delta),
        PointPool::Light => set_light_points(world, oid, cur.light + delta),
        PointPool::Wolf => set_wolf_points(world, oid, cur.wolf + delta),
    }
}

fn is_divine_templar(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| {
            world
                .data
                .categories
                .contains("HIGH_ELF_TEMPLAR", p.class_id)
        })
}

fn stored(world: &World, oid: i32, key: &str) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(key, 0))
}

/// `EnterWorld`'s pool restore, one line per class kind. The death, beast,
/// light and wolf pools are set twice, first to a seed and then to the
/// stored value, so the stored value's gauge always reaches the client even
/// when it equals the default. An Assassin's pool only exists from the third
/// transfer.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    let kind = class_kind(world, oid);
    let fourth = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| {
            world
                .data
                .categories
                .contains("FOURTH_CLASS_GROUP", p.class_id)
        });
    if kind == Some(ClassKind::DeathKnight) {
        set_death_points(world, oid, 500);
        set_death_points(world, oid, stored(world, oid, DEATH_POINT_COUNT));
    } else if kind == Some(ClassKind::Vanguard) {
        calculate_max_beast_points(world, oid);
        set_beast_points(world, oid, 1000);
        set_beast_points(world, oid, stored(world, oid, BEAST_POINT_COUNT));
    } else if kind == Some(ClassKind::Assassin) && fourth {
        set_assassination_points(world, oid, stored(world, oid, ASSASSINATION_POINT_COUNT));
    } else if is_divine_templar(world, oid) {
        set_light_points(world, oid, 1);
        set_light_points(world, oid, stored(world, oid, LIGHT_POINT_COUNT));
    } else if kind == Some(ClassKind::Warg) {
        set_wolf_points(world, oid, 1000);
        set_wolf_points(world, oid, stored(world, oid, WOLF_POINT_COUNT));
    }
}

/// `Player.deleteMe`'s pool store: each line writes its own pool, and a
/// Divine Templar writes light points whatever its line.
pub(crate) fn on_leave_world(world: &mut World, oid: i32) {
    let kind = class_kind(world, oid);
    let templar = is_divine_templar(world, oid);
    let p = points(world, oid);
    let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) else {
        return;
    };
    match kind {
        Some(ClassKind::DeathKnight) => vars.set_int(DEATH_POINT_COUNT, p.death),
        Some(ClassKind::Vanguard) => vars.set_int(BEAST_POINT_COUNT, p.beast),
        Some(ClassKind::Assassin) => vars.set_int(ASSASSINATION_POINT_COUNT, p.assassination),
        Some(ClassKind::Warg) => vars.set_int(WOLF_POINT_COUNT, p.wolf),
        _ => {}
    }
    if templar {
        vars.set_int(LIGHT_POINT_COUNT, p.light);
    }
}

/// The end of `Creature.onHitTarget` for a player attacker, after the damage
/// landed on a target that is not HP-blocked: two death points, five beast
/// points or two wolf points (not while transformed) per hit on a monster or
/// a playable, and for a third-transfer Assassin, assassination points on a
/// killing blow, 1000 for a playable and 5 for a monster.
pub(crate) fn on_hit_target(world: &mut World, attacker: i32, target: i32) {
    let Some(transformed) = world
        .objects
        .get_component::<Player>(&attacker)
        .map(|p| p.transform_id != 0)
    else {
        return;
    };
    if crate::game_loop::abnormal::is_hp_blocked(world, target) {
        return;
    }
    let playable = helpers::is_playable(world, target);
    let attackable =
        crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_attackable_class());
    let p = points(world, attacker);
    let struck = attackable || playable;
    match class_kind(world, attacker) {
        Some(ClassKind::DeathKnight) if struck => {
            set_death_points(world, attacker, p.death + 2);
        }
        Some(ClassKind::Vanguard) if struck => {
            set_beast_points(world, attacker, p.beast + 5);
        }
        Some(ClassKind::Assassin) => {
            let class_level = world
                .objects
                .get_component::<Player>(&attacker)
                .map_or(0, |pl| helpers::class_level(world, pl.class_id));
            if class_level > 2 && helpers::is_dead(world, target) {
                let gain = if playable {
                    1000
                } else if attackable {
                    5
                } else {
                    return;
                };
                set_assassination_points(world, attacker, p.assassination + gain);
                crate::game_loop::character::player_info::send_user_info(world, attacker);
            }
        }
        Some(ClassKind::Warg) if !transformed && struck => {
            set_wolf_points(world, attacker, p.wolf + 2);
        }
        _ => {}
    }
}

/// `Creature.doDie`'s killer half: an Assassin killing under Brutality
/// (87366) gains 10 000 assassination points.
pub(crate) fn on_kill(world: &mut World, killer: i32) {
    if class_kind(world, killer) == Some(ClassKind::Assassin)
        && crate::game_loop::abnormal::has_buff(world, killer, BRUTALITY)
    {
        let ap = points(world, killer).assassination;
        set_assassination_points(world, killer, ap + 10_000);
    }
}

/// `PlayerStatus.reduceHp`'s Blazing Beast check, for a player whose beast
/// points are at 0: `stopEffects(BLAZING_BEAST)` and
/// `stopEffects(PAAGRIO_GRACE)`, every buff of either type.
pub(crate) fn stop_blazing_beast(world: &mut World, oid: i32) {
    use crate::game_loop::skills::effects::{buffs_snapshot, handle_buff_expire};

    let has_blazing = buffs_snapshot(world, oid, |b| {
        world
            .data
            .skill_data
            .get(b.skill_id, b.skill_level)
            .filter(|s| s.abnormal_type == "BLAZING_BEAST")
            .map(|_| ())
    });
    if has_blazing.is_empty() {
        return;
    }
    let doomed = buffs_snapshot(world, oid, |b| {
        world
            .data
            .skill_data
            .get(b.skill_id, b.skill_level)
            .filter(|s| matches!(s.abnormal_type.as_str(), "BLAZING_BEAST" | "PAAGRIO_GRACE"))
            .map(|_| b.skill_id)
    });
    for skill_id in doomed {
        handle_buff_expire(world, oid, skill_id);
    }
}
