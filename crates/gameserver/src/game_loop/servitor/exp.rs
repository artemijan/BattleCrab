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
    // `player.calculateDistance3D(sPet) < PlayerConfig.ALT_PARTY_RANGE` — the
    // pet only takes a cut while it is near enough to have plausibly helped.
    let range = f64::from(world.cfg.character.alt_party_range);
    if !crate::game_loop::space::distance::distance_3d(world, owner_oid, pet_oid)
        .is_some_and(|d| d < range)
    {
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
    // A dead pet earns nothing (Java `if (!pet.isDead())`), but the owner's
    // award is still reduced — Java adjusts it outside that guard, so the exp
    // is lost rather than returned to the player.
    if is_dead(world, pet_oid) {
        return (ratio, 0.0, 0.0);
    }
    (ratio, exp * (1.0 - ratio), sp * (1.0 - ratio))
}

/// Java `Pet.addExpAndSp` → `PetStat.addExpAndSp(double)` — award the pet its
/// cut and level it up.
///
/// **A starving pet earns nothing** (`isUncontrollable()` guards `addExp`),
/// which is a real link between the feeding loop and progression rather than
/// an incidental check.
///
/// Java passes the exp on alone: a pet never gains SP, so `_sp` is dropped.
pub(crate) fn add_pet_exp(world: &mut World, owner_oid: i32, exp: f64, _sp: f64) {
    use crate::network::server_packets::{SmParam, sm_ids};
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    if is_uncontrollable(world, pet_oid) {
        return;
    }
    // `PetXpRate` / `SinEaterXpRate` — Java picks the Sin Eater's own rate for
    // that pet and the general one for every other.
    let rate = if (world.script_hooks.is_sin_eater)(world, pet_oid) {
        world.cfg.rates.sin_eater_xp_rate
    } else {
        world.cfg.rates.pet_xp_rate
    };
    let gained = (exp * rate).round() as i64;
    if gained <= 0 {
        return;
    }
    if !add_exp(world, owner_oid, pet_oid, gained) {
        return;
    }
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
    notify_owner(
        world,
        owner_oid,
        sm_ids::YOUR_PET_GAINED_S1_XP,
        &[SmParam::Long(gained)],
    );
}

/// Java `PlayableStat.addExp(amount)` for a pet: move the exp, capped one
/// short of the species' row for `MAX_PET_LEVEL`, then set the level the new
/// total falls in — up **or down**, never below the species' first row.
///
/// `false` when the species has no row for `MAX_PET_LEVEL`: Java's
/// `getPetLevelData(...).getPetMaxExp()` throws there, so nothing is added.
pub(super) fn add_exp(world: &mut World, owner_oid: i32, pet_oid: i32, amount: i64) -> bool {
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return false;
    };
    // `PetStat.getMaxLevel()`: the pet's exp stops one short of the species'
    // row for `MAX_PET_LEVEL`, so its level stops one below it.
    let max_level = i32::from(world.data.experience.max_pet_level);
    let npc_id = npc_template_id(world, pet_oid);
    let Some(t) = npc_id.and_then(|id| world.data.pet_data.get(id)) else {
        return false;
    };
    let Some(exp_cap) = t.levels.get(&max_level).map(|l| l.exp) else {
        warn!(
            "Pet objectId:{pet_oid}, NpcId:{}, level:{max_level} is missing data from pets_stats table!",
            npc_id.unwrap_or(0)
        );
        return false;
    };
    if pet.exp + amount < 0 || (amount > 0 && pet.exp == exp_cap - 1) {
        return true;
    }
    let exp = (pet.exp + amount).min(exp_cap - 1);
    // The level whose band holds `exp`, scanned from the species' first row.
    // A level with no row: `PetStat.getExpForLevel` logs and rethrows the
    // NPE, so Java's `addExp` dies there with the exp already set and the
    // level untouched.
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.exp = exp;
    }
    let min_level = t.min_level();
    let mut level = min_level;
    for tmp in min_level..=max_level {
        let Some(row) = t.levels.get(&tmp) else {
            warn!(
                "Pet objectId:{pet_oid}, NpcId:{}, level:{tmp} is missing data from pets_stats table!",
                npc_id.unwrap_or(0)
            );
            return true;
        };
        if exp >= row.exp {
            continue;
        }
        level = tmp - 1;
        break;
    }
    if level != pet.level && level >= min_level {
        add_level(world, owner_oid, pet_oid, level - pet.level, max_level);
    }
    true
}

/// Java `PetStat.addLevel(value)` over `PlayableStat.addLevel`: change the
/// level by `value`, and on an increase refill HP/MP and play the animation.
fn add_level(world: &mut World, owner_oid: i32, pet_oid: i32, value: i32, max_level: i32) {
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    // `PetStat.addLevel` refuses past `getMaxLevel() - 1`.
    if pet.level + value > max_level - 1 {
        return;
    }
    let increased = value > 0;
    let level = pet.level + value;
    let Some(t) = npc_template_id(world, pet_oid).and_then(|id| world.data.pet_data.get(id)) else {
        return;
    };
    // The food bar's capacity is per level, so it moves with the level.
    let max_fed = t.max_meal(level);
    // "Sync up exp with current level".
    let floor = t.exp_for_level(level);
    let past_next = t.levels.get(&(level + 1)).is_some_and(|l| pet.exp >= l.exp);
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.level = level;
        p.max_fed = max_fed;
        p.fed = p.fed.min(max_fed);
        if past_next || floor > p.exp {
            p.exp = floor;
        }
    }
    // The new level's stat row is what makes levelling mean anything.
    recalculate_pet_stats(world, pet_oid);
    if increased {
        // `setCurrentHp(getMaxHp())` / `setCurrentMp(getMaxMp())`, which do
        // nothing on a dead pet.
        if !is_dead(world, pet_oid)
            && let Some(v) = world
                .objects
                .get_component_mut::<crate::model::components::stats::Vitals>(&pet_oid)
        {
            v.cur_hp = v.max_hp as f64;
            v.cur_mp = v.max_mp as f64;
        }
        // Java sends no system message for a pet level — just the animation.
        let pkt = server_packets::social_action(pet_oid, SOCIAL_LEVEL_UP);
        broadcast::broadcast_including_self(world, owner_oid, &pkt);
    }
    sync_collar_enchant(world, owner_oid, pet_oid);
}

/// `//add_level` on a pet: Java `PetStat.addLevel(value)` from the admin
/// handler, then `updateAndBroadcastStatus(1)`. A level the species has no
/// row for makes Java's `setLevel` throw before anything lands; nothing
/// happens here either.
pub(crate) fn admin_add_pet_level(world: &mut World, owner_oid: i32, pet_oid: i32, value: i32) {
    let Some(level) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.level + value)
    else {
        return;
    };
    let has_row = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .is_some_and(|t| t.levels.contains_key(&level));
    if !has_row {
        return;
    }
    let max_level = i32::from(world.data.experience.max_pet_level);
    add_level(world, owner_oid, pet_oid, value, max_level);
    super::send_pet_info(world, owner_oid, pet_oid, super::PetInfoKind::Default);
    super::broadcast_summon_info(world, pet_oid, false);
}

/// A servitor's `getStat().getExp()`: the summon effect's
/// `setExp(getExpForLevel(level))` (`maxPetLevel - 1` for a template at or
/// past the top pet level), or what `//add_level` left.
pub(crate) fn servitor_exp(world: &World, servitor_oid: i32, template_level: i32) -> i64 {
    if let Some(s) = world
        .objects
        .get_component::<crate::model::components::summons::ServitorStat>(&servitor_oid)
    {
        return s.exp;
    }
    let max_pet_level = i32::from(world.data.experience.max_pet_level);
    let level = if template_level >= max_pet_level {
        max_pet_level - 1
    } else {
        template_level
    };
    world.data.experience.exp_for_level(level)
}

/// `//add_level` on a servitor: Java's `PlayableStat.addLevel` on its
/// `SummonStat` — the stat's own level (1 after summoning) moves, capped at
/// `ExperienceData.getMaxLevel() - 1` (refused at the cap), the exp is pulled
/// into the new level's band, and a rise refills HP and MP (whose status
/// broadcast is `updateAndBroadcastStatus(1)`). The level itself shows
/// nowhere: `Servitor.getLevel()` is the template's.
pub(crate) fn admin_add_servitor_level(
    world: &mut World,
    owner_oid: i32,
    servitor_oid: i32,
    amount: i32,
) {
    let Some(template_level) =
        crate::game_loop::npc::npc_template(world, servitor_oid).map(|t| t.level)
    else {
        return;
    };
    let (level, exp) = world
        .objects
        .get_component::<crate::model::components::summons::ServitorStat>(&servitor_oid)
        .map_or_else(
            || (1, servitor_exp(world, servitor_oid, template_level)),
            |s| (s.level, s.exp),
        );
    let max_level = i32::from(world.data.experience.max_level);
    let mut value = amount;
    if level + value > max_level - 1 {
        if level < max_level - 1 {
            value = max_level - 1 - level;
        } else {
            return;
        }
    }
    let increased = value > 0;
    // `setLevel((byte) value)`.
    let new_level = i32::from((level + value) as i8);
    let exp_table = &world.data.experience;
    let exp = if exp >= exp_table.exp_for_level(new_level + 1)
        || exp_table.exp_for_level(new_level) > exp
    {
        exp_table.exp_for_level(new_level)
    } else {
        exp
    };
    world.objects.add_components(
        &servitor_oid,
        crate::model::components::summons::ServitorStat {
            level: new_level,
            exp,
        },
    );
    if !increased {
        return;
    }
    if !is_dead(world, servitor_oid)
        && let Some(v) = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&servitor_oid)
    {
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    send_pet_info(world, owner_oid, servitor_oid, PetInfoKind::Default);
    super::broadcast_summon_info(world, servitor_oid, false);
}

/// `PlayerStat.addLevel`'s "Synchronize level with pet if possible": a
/// level-synced pet moves to its owner's new level, up or down, with full HP
/// and MP.
///
/// Java reads the level's exp and discards it, and plays the level-up
/// animation on the owner's object id; here the exp follows the level, as
/// `Pet.spawnPet` does, and the pet plays the animation.
pub(crate) fn sync_pet_level_with_owner(world: &mut World, owner_oid: i32) {
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    let Some(owner_level) = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map(|p| p.level)
    else {
        return;
    };
    let Some(pet_level) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.level)
    else {
        return;
    };
    let Some(t) = npc_template_id(world, pet_oid).and_then(|id| world.data.pet_data.get(id)) else {
        return;
    };
    if !t.sync_level || pet_level == owner_level {
        return;
    }
    let level = t.synced_level(owner_level);
    let (max_fed, exp) = (t.max_meal(level), t.exp_for_level(level));
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.level = level;
        p.exp = exp;
        p.max_fed = max_fed;
        p.fed = p.fed.min(max_fed);
    }
    recalculate_pet_stats(world, pet_oid);
    // `setCurrentHp(getMaxHp())` / `setCurrentMp(getMaxMp())`, which do
    // nothing on a dead pet.
    if !is_dead(world, pet_oid)
        && let Some(v) = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&pet_oid)
    {
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    let pkt = server_packets::social_action(pet_oid, SOCIAL_LEVEL_UP);
    broadcast::broadcast_including_self(world, owner_oid, &pkt);
    sync_collar_enchant(world, owner_oid, pet_oid);
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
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
