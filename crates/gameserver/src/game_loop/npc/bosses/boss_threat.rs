use crate::game_loop::helpers::hp_pair;
use crate::game_loop::world::World;
use std::cmp::Reverse;

const THREAT_JITTER: i32 = 3000;
const THREAT_FLOOR_BONUS: i32 = 1000;
const THREAT_RANGE: f64 = 9000.0;
const THREAT_DECAY_TO: i32 = 500;
const THREAT_DECAY_CHANCE: i32 = 70;

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct BossThreat {
    pub slots: [(i32, i32); 3],
}

impl BossThreat {
    fn weakest(&self) -> usize {
        (0..3).min_by_key(|&i| self.slots[i].1).unwrap_or(0)
    }

    pub(crate) fn strongest(&self) -> usize {
        (0..3)
            .min_by_key(|&i| Reverse(self.slots[i].1))
            .unwrap_or(0)
    }
}

/// Saturates instead of overflowing negative on a huge melee hit.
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

/// A listed attacker is raised only when below `aggro + 1000`, so small hits do
/// not ratchet threat; a new one replaces the weakest slot.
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

pub(crate) fn take_top_threat(world: &mut World, boss_oid: i32) -> Option<i32> {
    take_top_threat_by(world, boss_oid, BossThreat::strongest)
}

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

    // The top threat is usually knocked down after being chosen, so the boss
    // rotates between players.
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
