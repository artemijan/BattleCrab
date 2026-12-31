//! The grand bosses' top-3 threat table (`refreshAiParams` / `manageSkills`).
//!
//! Baium and Antharas do **not** use the ordinary aggro list. Each keeps three
//! slots of `(attacker, threat)` on NPC variables (`c_quest0..2` /
//! `i_quest0..2`), fed by a damage weighting that shifts as the boss is worn
//! down:
//!
//! | condition | weight |
//! |---|---|
//! | melee (`skill == null`) | `damage × 1000` |
//! | below 25% HP | `(damage / 3) × 100` |
//! | below 50% HP | `damage × 20` |
//! | below 75% HP | `damage × 10` |
//! | otherwise | `(damage / 3) × 20` |
//!
//! Melee threat is worth **fifty times** a caster's at full health, and the
//! caster weighting swings by a factor of ten across the bands — a caster who
//! is safe early becomes worth noticing as the boss weakens. That asymmetry is
//! the fight, which is why the table is ported rather than approximated onto
//! the aggro list.
//!
//! **The two scripts' tables are identical, line for line** — same weights,
//! same jitter, same 9000-unit prune, same 70% decay. They were ported
//! separately (Baium first) and the duplicate only became visible when
//! Antharas's turn came, so the machinery lives here and each boss keeps just
//! its own skill ladder.

use crate::game_loop::helpers::hp_pair;
use crate::game_loop::world::World;
use std::cmp::Reverse;

/// `getRandom(3000)` — the jitter added to every stored threat value.
const THREAT_JITTER: i32 = 3000;
/// The `aggro + 1000` floor an existing entry must fall below to be raised.
const THREAT_FLOOR_BONUS: i32 = 1000;
/// `calculateDistance3D(attacker) > 9000` — beyond this a threat is cleared.
const THREAT_RANGE: f64 = 9000.0;
/// After acting on the top threat, Java knocks it down to this 70% of the time.
const THREAT_DECAY_TO: i32 = 500;
const THREAT_DECAY_CHANCE: i32 = 70;

/// A boss's top-3 threat table.
///
/// Three slots, and a newcomer displaces the **weakest** — so a fourth
/// attacker only registers by out-threatening someone already on it.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct BossThreat {
    /// `(attacker object id, threat value)`; `0` means an empty slot.
    pub slots: [(i32, i32); 3],
}

impl BossThreat {
    /// The slot holding the least threat the first on a tie
    /// — Java's `getIndexOfMinValue`.
    fn weakest(&self) -> usize {
        (0..3).min_by_key(|&i| self.slots[i].1).unwrap_or(0)
    }

    /// The slot holding the most threat, the first on a tie — Java's
    /// `getIndexOfMaxValue` (Baium's pick).
    pub(crate) fn strongest(&self) -> usize {
        (0..3)
            .min_by_key(|&i| Reverse(self.slots[i].1))
            .unwrap_or(0)
    }
}

/// The shared `onAttack` weighting ladder. `is_melee` is Java's `skill == null`.
/// Java's `int` product turns negative from 2,147,484 melee damage, which put
/// the hardest hitter last; here it stops at the top.
pub(crate) fn weighted_damage(
    world: &World,
    boss_oid: i32,
    damage: i32,
    is_melee: bool,
) -> Option<i32> {
    let (cur, max) = hp_pair(world, boss_oid)?;
    Some(if is_melee {
        damage.saturating_mul(1000)
    } else if cur < max * 0.25 {
        (damage / 3).saturating_mul(100)
    } else if cur < max * 0.5 {
        damage.saturating_mul(20)
    } else if cur < max * 0.75 {
        damage.saturating_mul(10)
    } else {
        (damage / 3).saturating_mul(20)
    })
}

/// `refreshAiParams` — record an attacker's threat.
///
/// Two behaviours that are easy to flatten into "set the value":
///
/// - An attacker **already on the table** is only raised when its stored value
///   is below `aggro + 1000`, and is then set to `damage + rnd(3000)` — so
///   repeated small hits do not ratchet a threat upward indefinitely.
/// - An attacker **not** on the table replaces the **weakest** entry outright,
///   value and identity together.
pub(crate) fn refresh_threat(
    world: &mut World,
    boss_oid: i32,
    attacker_oid: i32,
    damage: i32,
    aggro: i32,
) {
    let new_val = damage.saturating_add(world.roll(THREAT_JITTER));
    let floor = aggro.saturating_add(THREAT_FLOOR_BONUS);

    if world
        .objects
        .get_component::<BossThreat>(&boss_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&boss_oid, BossThreat::default());
    }
    let Some(t) = world.objects.get_component_mut::<BossThreat>(&boss_oid) else {
        return;
    };

    for slot in &mut t.slots {
        if slot.0 == attacker_oid {
            if slot.1 < floor {
                slot.1 = new_val;
            }
            return;
        }
    }
    let idx = t.weakest();
    t.slots[idx] = (attacker_oid, new_val);
}

/// Apply the weighting and record it — the whole `onAttack` threat half.
pub(crate) fn on_boss_damage(
    world: &mut World,
    boss_oid: i32,
    attacker_oid: i32,
    damage: i32,
    is_melee: bool,
) {
    let Some(weighted) = weighted_damage(world, boss_oid, damage, is_melee) else {
        return;
    };
    refresh_threat(world, boss_oid, attacker_oid, weighted, weighted);
}

/// Prune the table, then take the top threat — the opening of `manageSkills`.
///
/// Returns the chosen attacker, or `None` when there is nobody to act on.
pub(crate) fn take_top_threat(world: &mut World, boss_oid: i32) -> Option<i32> {
    take_top_threat_by(world, boss_oid, BossThreat::strongest)
}

/// [`take_top_threat`] with the boss's own way of reading the top slot off the
/// table: Baium takes the first maximum, Antharas breaks ties his own way.
pub(crate) fn take_top_threat_by(
    world: &mut World,
    boss_oid: i32,
    pick: fn(&BossThreat) -> usize,
) -> Option<i32> {
    prune_threat(world, boss_oid);

    let (target, value) = {
        let t = world.objects.get_component::<BossThreat>(&boss_oid)?;
        t.slots[pick(t)]
    };
    if value <= 0 || target == 0 {
        return None;
    }

    // **The rotation.** 70% of the time the top threat is knocked down to 500
    // *after* being chosen, so the boss does not lock onto one player for the
    // whole fight — the next-highest gets a turn. Without it he would tunnel
    // the single biggest damage dealer indefinitely.
    if world.roll(100) < THREAT_DECAY_CHANCE
        && let Some(t) = world.objects.get_component_mut::<BossThreat>(&boss_oid)
    {
        for slot in &mut t.slots {
            if slot.0 == target {
                slot.1 = THREAT_DECAY_TO;
            }
        }
    }
    Some(target)
}

/// Antharas's per-minute `CHECK_ATTACK` decay: every slot holding more than 10
/// loses `getRandom(10)`, primary first.
pub(crate) fn decay_threat(world: &mut World, boss_oid: i32) {
    for i in 0..3 {
        let holds = world
            .objects
            .get_component::<BossThreat>(&boss_oid)
            .is_some_and(|t| t.slots[i].1 > 10);
        if !holds {
            continue;
        }
        let loss = world.roll(10);
        if let Some(t) = world.objects.get_component_mut::<BossThreat>(&boss_oid) {
            t.slots[i].1 -= loss;
        }
    }
}

/// Clear the entry for any attacker that has died or run beyond 9000 units —
/// so a fled or dead player stops holding a slot the living could use.
fn prune_threat(world: &mut World, boss_oid: i32) {
    let Some(t) = world
        .objects
        .get_component::<BossThreat>(&boss_oid)
        .copied()
    else {
        return;
    };
    let mut cleared = [false; 3];
    for (i, (oid, _)) in t.slots.iter().enumerate() {
        if *oid == 0 {
            continue;
        }
        let dead = world
            .objects
            .get_component::<data::model::components::stats::Vitals>(oid)
            .is_none_or(|v| v.dead);
        let far =
            !crate::game_loop::space::distance::within_3d(world, boss_oid, *oid, THREAT_RANGE);
        cleared[i] = dead || far;
    }
    if let Some(t) = world.objects.get_component_mut::<BossThreat>(&boss_oid) {
        for (i, c) in cleared.iter().enumerate() {
            if *c {
                t.slots[i].1 = 0;
            }
        }
    }
}

/// Fire the chosen skill. `on_self` is Java's `castOnTarget == false`, which
/// casts with the **boss itself** as the target — the `AoE` skills are centred on
/// him, not on the player who drew them.
pub(crate) fn cast_boss_skill(
    world: &mut World,
    boss_oid: i32,
    target_oid: i32,
    skill_id: i32,
    on_self: bool,
) -> bool {
    let target = if on_self { boss_oid } else { target_oid };
    crate::game_loop::npc::cast::cast_skill(world, boss_oid, target, skill_id, 1)
}
