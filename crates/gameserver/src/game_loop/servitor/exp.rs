use super::PetInfoKind;
use super::is_uncontrollable;
use super::notify_owner;
use super::npc_template_id;
use super::pet_of;
use super::recalculate_pet_stats;
use super::send_pet_info;
use crate::game_loop::helpers::{is_dead, restore_hp_mp};
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::summons::PetOf;
use network::server_packets;
use tracing::warn;
/// Returns (`owner_ratio`, `pet_exp`, `pet_sp`). The pet's share is taken out of the
/// owner's award; `owner_ratio` is 1.0 with no eligible pet.
pub(crate) fn split_exp_with_pet(
    world: &World,
    owner_oid: i32,
    exp: f64,
    sp: f64,
) -> (f64, f64, f64) {
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return (1.0, 0.0, 0.0);
    };
    let range = f64::from(world.cfg.character.alt_party_range);
    if !crate::game_loop::space::distance::distance_3d(world, owner_oid, pet_oid)
        .is_some_and(|d| d < range)
    {
        return (1.0, 0.0, 0.0);
    }
    let level = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&pet_oid)
        .map_or(1, |p| p.level);
    let owner_taken = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .and_then(|t| t.levels.get(&level))
        .map_or(100, |l| l.owner_exp_taken);
    let ratio = (f64::from(owner_taken) / 100.0).min(1.0);
    // A dead pet earns nothing, but the owner's award is still reduced.
    if is_dead(world, pet_oid) {
        return (ratio, 0.0, 0.0);
    }
    (ratio, exp * (1.0 - ratio), sp * (1.0 - ratio))
}

/// A starving pet earns nothing, and a pet never gains SP.
pub(crate) fn add_pet_exp(world: &mut World, owner_oid: i32, exp: f64, _sp: f64) {
    use network::server_packets::{SmParam, sm_ids};
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    if is_uncontrollable(world, pet_oid) {
        return;
    }
    let rate = if (world.script_hooks.is_sin_eater)(world, pet_oid) {
        world.cfg.rates.sin_eater_xp_rate
    } else {
        world.cfg.rates.pet_xp_rate
    };
    let gained = (exp * rate).round().to_i64();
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

/// The level follows the exp up or down. `false`, adding nothing, when the
/// species has no row for `MAX_PET_LEVEL`.
pub(super) fn add_exp(world: &mut World, owner_oid: i32, pet_oid: i32, amount: i64) -> bool {
    let Some(pet) = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return false;
    };
    // The exp stops one short of the species' row for `MAX_PET_LEVEL`, so the
    // level stops one below it.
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
    let exp = pet.exp.saturating_add(amount);
    if exp < 0 || (amount > 0 && pet.exp == exp_cap - 1) {
        return true;
    }
    let exp = exp.min(exp_cap - 1);
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::components::summons::PetOf>(&pet_oid)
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

fn refill_if_alive(world: &mut World, summon_oid: i32) {
    if !is_dead(world, summon_oid) {
        restore_hp_mp(world, summon_oid);
    }
}

fn add_level(world: &mut World, owner_oid: i32, pet_oid: i32, value: i32, max_level: i32) {
    let Some(pet) = world.comp_opt::<PetOf>(pet_oid).copied() else {
        return;
    };
    if pet.level + value > max_level - 1 {
        return;
    }
    let increased = value > 0;
    let level = pet.level + value;
    let Some(t) = npc_template_id(world, pet_oid).and_then(|id| world.data.pet_data.get(id)) else {
        return;
    };
    let max_fed = t.max_meal(level);
    let floor = t.exp_for_level(level);
    let past_next = t.levels.get(&(level + 1)).is_some_and(|l| pet.exp >= l.exp);
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::components::summons::PetOf>(&pet_oid)
    {
        p.level = level;
        p.max_fed = max_fed;
        p.fed = p.fed.min(max_fed);
        if past_next || floor > p.exp {
            p.exp = floor;
        }
    }
    recalculate_pet_stats(world, pet_oid);
    if increased {
        refill_if_alive(world, pet_oid);
        let pkt = server_packets::social_action(pet_oid, SOCIAL_LEVEL_UP);
        broadcast::broadcast_including_self(world, owner_oid, &pkt);
    }
    sync_collar_enchant(world, owner_oid, pet_oid);
}

pub(crate) fn admin_add_pet_level(world: &mut World, owner_oid: i32, pet_oid: i32, value: i32) {
    let Some(level) = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.level.saturating_add(value))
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

pub(crate) fn servitor_exp(world: &World, servitor_oid: i32, template_level: i32) -> i64 {
    if let Some(s) = world
        .objects
        .get_component::<data::model::components::summons::ServitorStat>(&servitor_oid)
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

/// Moves only the stat's own level (1 after summoning) and exp; the level shown
/// stays the template's.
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
        .get_component::<data::model::components::summons::ServitorStat>(&servitor_oid)
        .map_or_else(
            || (1, servitor_exp(world, servitor_oid, template_level)),
            |s| (s.level, s.exp),
        );
    let max_level = i32::from(world.data.experience.max_level);
    let mut value = amount;
    if level.saturating_add(value) > max_level - 1 {
        if level < max_level - 1 {
            value = max_level - 1 - level;
        } else {
            return;
        }
    }
    let Ok(new_level) = i8::try_from(level.saturating_add(value)).map(i32::from) else {
        return;
    };
    let increased = value > 0;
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
        data::model::components::summons::ServitorStat {
            level: new_level,
            exp,
        },
    );
    if !increased {
        return;
    }
    refill_if_alive(world, servitor_oid);
    send_pet_info(world, owner_oid, servitor_oid, PetInfoKind::Default);
    super::broadcast_summon_info(world, servitor_oid, false);
}

pub(crate) fn sync_pet_level_with_owner(world: &mut World, owner_oid: i32) {
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    let Some(owner_level) = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| p.level)
    else {
        return;
    };
    let Some(pet_level) = world.comp_opt::<PetOf>(pet_oid).map(|p| p.level) else {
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
    set_pet_level(world, pet_oid, level, exp, max_fed);
    refill_if_alive(world, pet_oid);
    let pkt = server_packets::social_action(pet_oid, SOCIAL_LEVEL_UP);
    broadcast::broadcast_including_self(world, owner_oid, &pkt);
    sync_collar_enchant(world, owner_oid, pet_oid);
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
}

/// The collar's enchant level is the pet's level, which is how the client shows
/// it.
pub(crate) fn sync_collar_enchant(world: &mut World, owner_oid: i32, pet_oid: i32) {
    let Some(pet) = world.comp_opt::<PetOf>(pet_oid).copied() else {
        return;
    };
    if let Some(inv) = world
        .objects
        .get_component_mut::<data::model::inventory::Inventory>(&owner_oid)
    {
        inv.set_item_enchant(pet.collar_object_id, pet.level);
    }
}

const SOCIAL_LEVEL_UP: i32 = 15;

pub(crate) fn set_pet_level(world: &mut World, pet_oid: i32, level: i32, exp: i64, max_fed: i32) {
    world.comp_edit::<PetOf>(pet_oid, |p| {
        p.level = level;
        p.exp = exp;
        p.max_fed = max_fed;
        p.fed = p.fed.min(max_fed);
    });
    recalculate_pet_stats(world, pet_oid);
}
