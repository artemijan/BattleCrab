//! The `ex_show`_* packet entry builders for seeds and crops.

use crate::game_loop::world::World;
use data::manor_data::Seed;
use network::server_packets::{self, CropSetting, ManorSettingEntry, SeedSetting};

/// A side of the manor its owner sets up: which item and daily limit of a seed
/// it deals in, and what the owner set for that item.
pub(super) trait Setup: Sized {
    fn item(seed: &Seed) -> (i32, i32);
    fn set_by_owner(world: &World, castle_id: i32, id: i32, next: bool) -> Option<Self>;
}

/// `ExShowSeedSetting` — every seed the castle can farm.
impl Setup for SeedSetting {
    fn item(seed: &Seed) -> (i32, i32) {
        (seed.seed_id, seed.limit_seeds)
    }

    fn set_by_owner(world: &World, castle_id: i32, id: i32, next: bool) -> Option<Self> {
        let set = world.manor.seed_product(castle_id, id, next)?;
        Some((set.start_amount, set.price))
    }
}

/// `ExShowCropSetting` — every crop the castle can buy.
impl Setup for CropSetting {
    fn item(seed: &Seed) -> (i32, i32) {
        (seed.crop_id, seed.limit_crops)
    }

    fn set_by_owner(world: &World, castle_id: i32, id: i32, next: bool) -> Option<Self> {
        let set = world.manor.crop_procure_for(castle_id, id, next)?;
        Some((
            set.start_amount,
            set.price,
            set.reward_type.cast_unsigned() as u8,
        ))
    }
}

/// A line for each of the castle's seeds: the item, its limit, catalogue
/// values and prices, and what the owner set for the current and the next
/// period.
pub(super) fn setting_entries<T: Setup>(
    world: &World,
    castle_id: i32,
) -> Vec<ManorSettingEntry<T>> {
    let rate = world.cfg.rates.rate_drop_manor;
    world
        .data
        .manor
        .seeds_for_castle(castle_id)
        .iter()
        .map(|seed| {
            let (item_id, limit) = T::item(seed);
            let price = reference_price(world, item_id);
            ManorSettingEntry {
                item_id,
                level: seed.level,
                reward1_item_id: seed.reward1,
                reward2_item_id: seed.reward2,
                limit: limit * rate,
                reference_price: price,
                min_price: (f64::from(price) * 0.6) as i32,
                max_price: price * 10,
                current: T::set_by_owner(world, castle_id, item_id, false),
                next: T::set_by_owner(world, castle_id, item_id, true),
            }
        })
        .collect()
}

/// `ExShowSeedInfo`'s list — the castle's live [`SeedProduction`] for the
/// period, each line's level/rewards resolved from the seed catalogue (Java's
/// `getSeed(seedId)`; unknown ⇒ level 0, rewards 0).
///
/// [`SeedProduction`]: SeedProduction
pub(super) fn seed_info_entries(
    world: &World,
    castle_id: i32,
    next_period: bool,
) -> Vec<server_packets::SeedInfoEntry> {
    world
        .manor
        .seed_production(castle_id, next_period)
        .iter()
        .map(|sp| {
            let seed = world.data.manor.seed_by_id(sp.seed_id);
            server_packets::SeedInfoEntry {
                seed_id: sp.seed_id,
                amount: sp.amount,
                start_amount: sp.start_amount,
                price: sp.price,
                seed_level: seed.map_or(0, |s| s.level),
                reward1_item_id: seed.map_or(0, |s| s.reward1),
                reward2_item_id: seed.map_or(0, |s| s.reward2),
            }
        })
        .collect()
}

/// `ExShowCropInfo`'s list — the castle's live [`CropProcure`] for the period,
/// each line's level/rewards resolved via the crop's seed (Java's
/// `getSeedByCrop(cropId)`; unknown ⇒ level 0, rewards 0).
///
/// [`CropProcure`]: CropProcure
pub(super) fn crop_info_entries(
    world: &World,
    castle_id: i32,
    next_period: bool,
) -> Vec<server_packets::CropInfoEntry> {
    world
        .manor
        .crop_procure(castle_id, next_period)
        .iter()
        .map(|cp| {
            let seed = world.data.manor.seed_by_crop(cp.crop_id);
            server_packets::CropInfoEntry {
                crop_id: cp.crop_id,
                amount: cp.amount,
                start_amount: cp.start_amount,
                price: cp.price,
                reward: cp.reward_type.cast_unsigned() as u8,
                seed_level: seed.map_or(0, |s| s.level),
                reward1_item_id: seed.map_or(0, |s| s.reward1),
                reward2_item_id: seed.map_or(0, |s| s.reward2),
            }
        })
        .collect()
}

/// `ExShowManorDefaultInfo`'s crop list — one line per distinct crop
/// ([`ManorData::all_crops`]) with the seed/crop reference prices resolved from
/// item data (Java `Seed` resolves these from `ItemData` at load; missing item
/// ⇒ price 1, matching Java's `(item != null) ? … : 1`).
pub(super) fn default_entries(world: &World) -> Vec<server_packets::ManorDefaultEntry> {
    world
        .data
        .manor
        .all_crops()
        .into_iter()
        .map(|seed| server_packets::ManorDefaultEntry {
            crop_id: seed.crop_id,
            level: seed.level,
            seed_reference_price: reference_price(world, seed.seed_id),
            crop_reference_price: reference_price(world, seed.crop_id),
            reward1_item_id: seed.reward1,
            reward2_item_id: seed.reward2,
        })
        .collect()
}

pub(super) fn reference_price(world: &World, item_id: i32) -> i32 {
    world
        .data
        .item_data
        .get(item_id)
        .map_or(1, |t| t.price as i32)
}
