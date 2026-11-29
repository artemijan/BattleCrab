//! Essence Combat Power (Java `CombatPowerHolder`): what a player's equipped
//! items and `CombatPower` effects add up to, shown by `ExItemScore` and
//! read by `TriggerSkillByCombatPower`.
//!
//! Java moves its counters as each item goes on or off and as an enchant
//! changes under a worn item; the port recomputes on every stat refold and
//! moves the counters by what changed since the last one. The relic counters
//! are set whole by `relics`, the Aden Lab one by `aden_lab`.

use crate::model::components::stats::{CombatPower, CombatPowerBucket};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::model::skill::effects::SkillEffect;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// Java `MathUtil.pow` — exponentiation by squaring, kept for its rounding.
fn pow(mut base: f64, exp: i32) -> f64 {
    if exp == 0 {
        return 1.0;
    }
    if exp < 0 {
        return 1.0 / pow(base, -exp);
    }
    let mut exp = exp;
    let mut result = 1.0;
    while exp != 0 {
        if exp & 1 != 0 {
            result *= base;
        }
        base *= base;
        exp >>= 1;
    }
    result
}

/// `getGearScore() + (int) MathUtil.pow(1.2, getEnchantLevel())`.
fn item_amount(world: &World, item: &ItemInstance) -> i32 {
    let gear = world
        .data
        .item_data
        .get(item.item_id)
        .map_or(0, |t| t.gear_score);
    gear.wrapping_add(pow(1.2, item.enchant_level) as i32)
}

/// The counter an item goes into or leaves from as it stands now: `_blessCP`
/// when it is blessed, else `_ensoulCP` when it carries any soul crystal
/// option.
fn bucket(item: &ItemInstance) -> CombatPowerBucket {
    if item.blessed {
        CombatPowerBucket::Bless
    } else if item.ensoul_options.iter().any(|&o| o != 0) || item.ensoul_special_option != 0 {
        CombatPowerBucket::Ensoul
    } else {
        CombatPowerBucket::Item
    }
}

fn counter(cp: &mut CombatPower, bucket: CombatPowerBucket) -> &mut i32 {
    match bucket {
        CombatPowerBucket::Item => &mut cp.item,
        CombatPowerBucket::Ensoul => &mut cp.ensoul,
        CombatPowerBucket::Bless => &mut cp.bless,
    }
}

/// `addSkillCombatPower` over the `CombatPower` effects started on the
/// player. Only `mode="DIFF"` is built; every dist carrier uses it.
fn skill_amount(world: &World, oid: i32) -> i32 {
    crate::game_loop::skills::effects::started_skills(world, oid)
        .iter()
        .flat_map(|s| &s.effects)
        .map(|e| match e {
            SkillEffect::CombatPower { amount } => *amount,
            _ => 0,
        })
        .fold(0i32, i32::wrapping_add)
}

/// Bring a player's counters up to the items worn and effects started now,
/// and schedule `ExItemScore` when any of Java's add/remove calls would have
/// run.
pub(crate) fn refresh(world: &mut World, oid: i32) {
    if !world.objects.has_component::<crate::model::Player>(&oid) {
        return;
    }
    // (object id, counter now, amount now) of every worn item.
    let worn: Vec<(i32, CombatPowerBucket, i32)> = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.equipped_items()
                .into_iter()
                .map(|i| (i.object_id, bucket(i), item_amount(world, i)))
                .collect()
        })
        .unwrap_or_default();
    // The counter an item taken off leaves from, read off the item if the
    // inventory still holds it.
    let off_buckets: Vec<(i32, Option<CombatPowerBucket>)> = {
        let held = world
            .objects
            .get_component::<CombatPower>(&oid)
            .map(|cp| cp.worn.keys().copied().collect::<Vec<_>>())
            .unwrap_or_default();
        let inv = world.objects.get_component::<Inventory>(&oid);
        held.into_iter()
            .filter(|h| !worn.iter().any(|(w, ..)| w == h))
            .map(|h| (h, inv.and_then(|i| i.by_object_id(h)).map(bucket)))
            .collect()
    };
    let skill = skill_amount(world, oid);

    if !world.objects.has_component::<CombatPower>(&oid) {
        world.objects.add_components(&oid, CombatPower::default());
    }
    let Some(cp) = world.objects.get_component_mut::<CombatPower>(&oid) else {
        return;
    };
    let mut moved = false;
    for (item_oid, now) in off_buckets {
        if let Some((added_to, amount)) = cp.worn.remove(&item_oid) {
            *counter(cp, now.unwrap_or(added_to)) -= amount;
            moved = true;
        }
    }
    for (item_oid, now, amount) in worn {
        match cp.worn.get(&item_oid).copied() {
            // Unchanged — an ensoul or a blessing since does not move it
            // (Java only re-buckets on an add or remove).
            Some((_, held)) if held == amount => continue,
            // `Item.setEnchantLevel` on a worn item: remove, then add.
            Some((_, held)) => *counter(cp, now) -= held,
            None => {}
        }
        *counter(cp, now) += amount;
        cp.worn.insert(item_oid, (now, amount));
        moved = true;
    }
    if cp.skill != skill {
        cp.skill = skill;
        moved = true;
    }
    if moved {
        send(world, oid);
    }
}

/// `Player.getCombatPower().getTotalCombatPower()`; 0 before the first
/// refresh.
pub(crate) fn total(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<CombatPower>(&oid)
        .map_or(0, CombatPower::total)
}

/// `Player.sendCombatPower` — one `ExItemScore` a second after the first
/// change; changes meanwhile ride along.
pub(crate) fn send(world: &mut World, oid: i32) {
    let Some(cp) = world.objects.get_component_mut::<CombatPower>(&oid) else {
        return;
    };
    if cp.send_pending {
        return;
    }
    cp.send_pending = true;
    world.scheduler.schedule(
        world.tick + ms_to_ticks(1000),
        ScheduledTask::SendItemScore { object_id: oid },
    );
}

/// The scheduled `ExItemScore`, built from the counters as they stand now.
pub(crate) fn send_now(world: &mut World, oid: i32) {
    let Some(cp) = world.objects.get_component_mut::<CombatPower>(&oid) else {
        return;
    };
    cp.send_pending = false;
    let pkt = crate::network::server_packets::ex_item_score(cp);
    crate::game_loop::helpers::send_to_player(world, oid, pkt);
}
