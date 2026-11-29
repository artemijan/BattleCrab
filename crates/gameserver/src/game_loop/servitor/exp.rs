//! Pet experience: exp split with the owner, levelling, and collar enchant
//! sync.

use super::PetInfoKind;
use super::is_uncontrollable;
use super::notify_owner;
use super::npc_template_id;
use super::pet_of;
use super::recalculate_pet_stats;
use super::send_pet_info;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::net::broadcast;
use crate::network::server_packets;
use crate::world::World;
use tracing::warn;
/// Java `Config.ALT_PARTY_RANGE` — the pet only earns while it is near enough
/// to its owner to have plausibly helped.
const PET_EXP_RANGE: f64 = 1500.0;

/// The owner's share of a kill's exp/sp, and the pet's cut, as Java's
/// `PlayerStat.addExpAndSp` computes it.
///
/// `get_exp_type` is the **owner's** percentage (73 on most species), so the
/// pet takes the remainder. The owner's own award is then multiplied by that
/// same ratio — the pet's exp is taken *from* the owner, not minted on top, so
/// hunting with a pet genuinely costs the player exp.
///
/// Returns `(owner_ratio, pet_exp, pet_sp)`. `owner_ratio` is 1.0 with no
/// eligible pet, which leaves the owner's award untouched.
pub(crate) fn split_exp_with_pet(
    world: &World,
    owner_oid: i32,
    exp: f64,
    sp: f64,
) -> (f64, f64, f64) {
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return (1.0, 0.0, 0.0);
    };
    // A dead pet earns nothing (Java `if (!pet.isDead())`), but note the
    // owner's ratio is still reduced — Java adjusts it outside that guard, so
    // the exp is lost rather than returned to the player. Faithful.
    if is_dead(world, pet_oid) {
        return (1.0, 0.0, 0.0);
    }
    if !crate::geo::distance::within_3d(world, owner_oid, pet_oid, PET_EXP_RANGE) {
        return (1.0, 0.0, 0.0);
    }
    let level = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.level)
        .unwrap_or(1);
    let owner_taken = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .and_then(|t| t.levels.get(&level))
        .map(|l| l.owner_exp_taken)
        .unwrap_or(100);
    // "allow possible customizations that would have the pet earning more
    // than 100% of the owner's exp/sp" — but never a negative owner award.
    let ratio = (owner_taken as f64 / 100.0).min(1.0);
    (ratio, exp * (1.0 - ratio), sp * (1.0 - ratio))
}

/// Java `PetStat.addExpAndSp` — award the pet its cut and level it up.
///
/// **A starving pet earns nothing** (`isUncontrollable()` guards `addExp`),
/// which is a real link between the feeding loop and progression rather than
/// an incidental check.
pub(crate) fn add_pet_exp(world: &mut World, owner_oid: i32, exp: f64, sp: f64) {
    use crate::network::server_packets::{SmParam, sm_ids};
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    if is_uncontrollable(world, pet_oid) {
        return;
    }
    // `PetXpRate` / `SinEaterXpRate` — Java picks the Sin Eater's own rate for
    // that pet and the general one for every other.
    let rate = if crate::scripts::sin_eater::is_sin_eater(world, pet_oid) {
        world.cfg.rates.sin_eater_xp_rate
    } else {
        world.cfg.rates.pet_xp_rate
    };
    // Essence `PetStat.addExpAndSp`: `BONUS_EXP_PET`, read off the pet, scales
    // the exp before it is rounded. The owner-side carriers (Guardian Ring,
    // the pendants) pump the owner, so they never reach it.
    let pet_bonus = 1.0
        + crate::game_loop::helpers::stat_value(
            world,
            pet_oid,
            crate::model::stats::Stat::BonusExpPet,
            0.0,
        ) / 100.0;
    let exp = exp * rate * pet_bonus;
    let sp = sp * rate;
    let gained = exp.round() as i64;
    if gained <= 0 && sp.round() as i64 <= 0 {
        return;
    }
    // `PetStat.getMaxLevel()`: the pet's exp stops one short of the species'
    // row for `MAX_PET_LEVEL`, so its level stops one below it.
    let max_level = i32::from(world.data.experience.max_pet_level);
    let npc_id = npc_template_id(world, pet_oid);
    let Some(exp_cap) = npc_id
        .and_then(|id| world.data.pet_data.get(id))
        .and_then(|t| t.levels.get(&max_level))
        .map(|l| l.exp)
    else {
        // Java's `getPetLevelData(...).getPetMaxExp()` throws here, so the
        // exp is never added.
        warn!(
            "Pet objectId:{pet_oid}, NpcId:{}, level:{max_level} is missing data from pets_stats table!",
            npc_id.unwrap_or(0)
        );
        return;
    };
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.exp = (p.exp + gained.max(0)).min(exp_cap - 1);
        p.sp += (sp.round() as i64).max(0);
    }
    notify_owner(
        world,
        owner_oid,
        sm_ids::YOUR_PET_GAINED_S1_XP,
        &[SmParam::Int(gained as i32)],
    );
    level_up_pet(world, owner_oid, pet_oid, max_level);
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
}

/// Advance the pet through every level its new exp total has earned.
fn level_up_pet(world: &mut World, owner_oid: i32, pet_oid: i32, max_level: i32) {
    let Some(npc_id) = npc_template_id(world, pet_oid) else {
        return;
    };
    let mut levelled = false;
    loop {
        let Some(pet) = world
            .objects
            .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
            .copied()
        else {
            return;
        };
        // `PetStat.addLevel` refuses past `getMaxLevel() - 1`.
        if pet.level >= max_level - 1 {
            break;
        }
        let next = pet.level + 1;
        let needed = world
            .data
            .pet_data
            .get(npc_id)
            .map(|t| t.exp_for_level(next))
            .unwrap_or(i64::MAX);
        if needed <= 0 || pet.exp < needed {
            break;
        }
        // The food bar's capacity is per level, so it moves with the level.
        let new_max_fed = world
            .data
            .pet_data
            .get(npc_id)
            .map(|t| t.max_meal(next))
            .unwrap_or(pet.max_fed);
        if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
        {
            p.level = next;
            p.max_fed = new_max_fed;
            p.fed = p.fed.min(new_max_fed);
        }
        levelled = true;
    }
    if levelled {
        // The new level's stat row is what makes levelling mean anything.
        recalculate_pet_stats(world, pet_oid);
    }
    if levelled {
        // Java sends no system message for a pet level — just the animation.
        let pkt = server_packets::social_action(pet_oid, SOCIAL_LEVEL_UP);
        broadcast::broadcast_including_self(world, owner_oid, &pkt);
        sync_collar_enchant(world, owner_oid, pet_oid);
    }
}

/// `getControlItem().setEnchantLevel(getLevel())` — the collar's enchant level
/// *is* the pet's level, which is how the client shows "Wolf Collar +12" and
/// how a traded pet advertises what it is without being summoned.
pub(crate) fn sync_collar_enchant(world: &mut World, owner_oid: i32, pet_oid: i32) {
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    if let Some(inv) = world
        .objects
        .get_component_mut::<crate::model::inventory::Inventory>(&owner_oid)
    {
        inv.set_item_enchant(pet.collar_object_id, pet.level);
    }
}

/// `SocialAction.LEVEL_UP`.
const SOCIAL_LEVEL_UP: i32 = 15;

/// `PetStat.addLevel(value)` through `PlayableStat.addLevel`, for
/// `//add_level`: refused past `MAX_PET_LEVEL - 1`. `setLevel` takes the
/// level's food bar and moves the collar's enchant (with the owner's item
/// list); the exp is put back inside the level's row; a level gained fills
/// HP and MP and plays the animation. A level the species has no data for
/// stops it, as Java's `IllegalArgumentException` does. The level is floored
/// at 1, where Java would go to zero or less.
pub(crate) fn add_pet_level(world: &mut World, owner_oid: i32, pet_oid: i32, value: i32) {
    let max_level = i32::from(world.data.experience.max_pet_level);
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    if pet.level + value > max_level - 1 {
        return;
    }
    let new_level = (pet.level + value).max(1);
    let Some(npc_id) = npc_template_id(world, pet_oid) else {
        return;
    };
    let Some(t) = world.data.pet_data.get(npc_id) else {
        return;
    };
    if !t.levels.contains_key(&new_level) {
        warn!("No pet data for npc: {npc_id} level: {new_level}");
        return;
    }
    let (floor, ceiling, max_fed) = (
        t.exp_for_level(new_level),
        t.levels.get(&(new_level + 1)).map_or(i64::MAX, |l| l.exp),
        t.max_meal(new_level),
    );
    let increased = new_level > pet.level;
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.level = new_level;
        p.max_fed = max_fed;
        p.fed = p.fed.min(max_fed);
        if p.exp >= ceiling || floor > p.exp {
            p.exp = floor;
        }
    }
    recalculate_pet_stats(world, pet_oid);
    sync_collar_enchant(world, owner_oid, pet_oid);
    crate::game_loop::character::inventory::send_inventory_item_list(world, owner_oid);
    if increased {
        if let Some(v) = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&pet_oid)
        {
            v.cur_hp = f64::from(v.max_hp);
            v.cur_mp = f64::from(v.max_mp);
        }
        let pkt = server_packets::social_action(pet_oid, SOCIAL_LEVEL_UP);
        broadcast::broadcast_including_self(world, owner_oid, &pkt);
    }
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
}

/// `PlayableStat`'s level scan, shared by `addExp` and `removeExp`: the first
/// level from the species' floor whose exp the pet has not reached, less one.
/// Kept from Java: a pet past every row ends on the floor level, not the top.
/// `None` is a missing row, where Java's `getExpForLevel` throws.
fn pet_level_for_exp(
    t: &crate::data::pet_data::PetTemplate,
    exp: i64,
    max_level: i32,
) -> Option<i32> {
    let min = t.min_level();
    let mut level = min;
    for tmp in min..=max_level {
        if exp >= t.levels.get(&tmp)?.exp {
            continue;
        }
        level = tmp - 1;
        break;
    }
    Some(level)
}

/// The pet's species row, its exp and level, and the max pet level.
fn pet_stat(
    world: &World,
    pet_oid: i32,
) -> Option<(crate::model::components::summons::PetOf, i32, i32)> {
    let pet = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()?;
    let npc_id = npc_template_id(world, pet_oid)?;
    Some((pet, npc_id, i32::from(world.data.experience.max_pet_level)))
}

/// Set the pet's exp, then move its level to what the exp is worth.
fn settle_pet_exp(
    world: &mut World,
    owner_oid: i32,
    pet_oid: i32,
    npc_id: i32,
    exp: i64,
    max_level: i32,
) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.exp = exp;
    }
    let Some(t) = world.data.pet_data.get(npc_id) else {
        return;
    };
    let min = t.min_level();
    let Some(level) = pet_level_for_exp(t, exp, max_level) else {
        return;
    };
    let current = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map_or(level, |p| p.level);
    if level != current && level >= min {
        add_pet_level(world, owner_oid, pet_oid, level - current);
    }
}

/// `PlayableStat.addExp(long)` on a pet, the overload `//summon_setlvl` calls:
/// no rate, no `BONUS_EXP_PET`, no starving check and no "acquired" line —
/// those belong to `PetStat.addExp(int)` and `addExpAndSp`. The exp stops one
/// short of the top level's row.
pub(crate) fn add_pet_exp_raw(world: &mut World, owner_oid: i32, pet_oid: i32, amount: i64) {
    let Some((pet, npc_id, max_level)) = pet_stat(world, pet_oid) else {
        return;
    };
    let Some(cap) = world
        .data
        .pet_data
        .get(npc_id)
        .and_then(|t| t.levels.get(&max_level))
        .map(|l| l.exp)
    else {
        return;
    };
    if pet.exp + amount < 0 || (amount > 0 && pet.exp == cap - 1) {
        return;
    }
    let value = if pet.exp + amount >= cap {
        cap - 1 - pet.exp
    } else {
        amount
    };
    settle_pet_exp(
        world,
        owner_oid,
        pet_oid,
        npc_id,
        pet.exp + value,
        max_level,
    );
}

/// `PlayableStat.removeExp` on a pet: without `Delevel` (or at
/// `DelevelMinimum` and below) the exp stops at the current level's floor,
/// and it never goes under 1.
pub(crate) fn remove_pet_exp(world: &mut World, owner_oid: i32, pet_oid: i32, amount: i64) {
    let Some((pet, npc_id, max_level)) = pet_stat(world, pet_oid) else {
        return;
    };
    let Some(floor) = world
        .data
        .pet_data
        .get(npc_id)
        .and_then(|t| t.levels.get(&pet.level))
        .map(|l| l.exp)
    else {
        return;
    };
    let cfg = &world.cfg.character;
    let mut value = amount;
    if pet.exp - value < floor && (!cfg.player_delevel || pet.level <= cfg.delevel_minimum) {
        value = pet.exp - floor;
    }
    if pet.exp - value < 0 {
        value = pet.exp - 1;
    }
    settle_pet_exp(
        world,
        owner_oid,
        pet_oid,
        npc_id,
        pet.exp - value,
        max_level,
    );
}
