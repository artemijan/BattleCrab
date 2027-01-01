use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::manor_data::Seed;
use data::model::manor::{CropProcure, SeedProduction};
use network::server_packets::{self, CropSetting, ManorSettingEntry, SeedSetting};

/// What a castle's owner sets up for one seed or one crop.
pub(super) trait Setup {
    type Setting;
    /// The item and its limit.
    fn item(seed: &Seed) -> (i32, i32);
    fn of_castle(world: &World, castle_id: i32, id: i32, next: bool) -> Option<&Self>;
    fn setting(&self) -> Self::Setting;
}

impl Setup for SeedProduction {
    type Setting = SeedSetting;

    fn item(seed: &Seed) -> (i32, i32) {
        (seed.seed_id, seed.limit_seeds)
    }

    fn of_castle(world: &World, castle_id: i32, id: i32, next: bool) -> Option<&Self> {
        world.manor.seed_product(castle_id, id, next)
    }

    fn setting(&self) -> SeedSetting {
        (self.start_amount, self.price)
    }
}

impl Setup for CropProcure {
    type Setting = CropSetting;

    fn item(seed: &Seed) -> (i32, i32) {
        (seed.crop_id, seed.limit_crops)
    }

    fn of_castle(world: &World, castle_id: i32, id: i32, next: bool) -> Option<&Self> {
        world.manor.crop_procure_for(castle_id, id, next)
    }

    fn setting(&self) -> CropSetting {
        (self.start_amount, self.price, self.reward_type.to_u8())
    }
}

pub(super) fn setting_entries<T: Setup>(
    world: &World,
    castle_id: i32,
) -> Vec<ManorSettingEntry<T::Setting>> {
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
                limit: limit.saturating_mul(rate),
                reference_price: price,
                min_price: (f64::from(price) * 0.6).to_i32(),
                max_price: price.saturating_mul(10),
                current: T::of_castle(world, castle_id, item_id, false).map(T::setting),
                next: T::of_castle(world, castle_id, item_id, true).map(T::setting),
            }
        })
        .collect()
}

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
                reward: cp.reward_type.to_u8(),
                seed_level: seed.map_or(0, |s| s.level),
                reward1_item_id: seed.map_or(0, |s| s.reward1),
                reward2_item_id: seed.map_or(0, |s| s.reward2),
            }
        })
        .collect()
}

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
    let template = world.data.item_data.get(item_id);
    template.map_or(1, |t| t.price.to_i32())
}
