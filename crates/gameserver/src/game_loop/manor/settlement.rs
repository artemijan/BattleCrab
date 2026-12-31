use super::castle_owner_clan_id;
use super::persist::notify_leader;
use super::reference_price;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::manor::CropProcure;
use network::server_packets::sm_ids;
pub(super) fn owned_manor_castles(world: &World) -> Vec<i32> {
    world
        .data
        .manor
        .manor_castle_ids()
        .into_iter()
        .filter(|&id| castle_owner_clan_id(world, id).is_some())
        .collect()
}

/// Must run before the rollover: it reads the closing period's procure list.
/// Sold crops go to the owner's warehouse as mature crops at 90 % (a payout
/// that rounds to 0 becomes 1 item 90 % of the time); adena reserved for unsold
/// crops returns to the treasury.
pub(super) fn settle_closing_period(world: &mut World, castle_id: i32) {
    let Some(clan_id) = castle_owner_clan_id(world, castle_id) else {
        return;
    };
    let closing: Vec<CropProcure> = world.manor.crop_procure(castle_id, false).to_vec();
    for crop in closing {
        if crop.start_amount <= 0 {
            continue;
        }
        if crop.start_amount != crop.amount {
            let sold = crop.start_amount - crop.amount;
            let mut count = (sold.to_f64() * 0.9).to_i64();
            if count < 1 && world.roll(99) < 90 {
                count = 1;
            }
            if count > 0
                && let Some(mature_id) = world
                    .data
                    .manor
                    .seed_by_crop(crop.crop_id)
                    .map(|s| s.mature_id)
            {
                add_to_clan_warehouse(world, clan_id, mature_id, count);
            }
        }
        if crop.amount > 0 {
            crate::game_loop::siege::treasury::add_to_treasury_no_tax(
                world,
                castle_id,
                crop.amount * crop.price,
            );
        }
    }
}

/// Only wipes the next setup; nothing is charged here.
pub(super) fn gate_next_period_on_treasury(world: &mut World, castle_id: i32) {
    if crate::game_loop::siege::treasury::treasury(world, castle_id)
        < manor_cost(world, castle_id, false)
    {
        world.manor.set_seed_production(castle_id, true, Vec::new());
        world.manor.set_crop_procure(castle_id, true, Vec::new());
    }
}

pub(super) fn charge_next_period(world: &mut World, castle_id: i32) {
    let Some(clan_id) = castle_owner_clan_id(world, castle_id) else {
        return;
    };
    let slots = world
        .manor
        .crop_procure(castle_id, true)
        .iter()
        .filter(|c| c.start_amount > 0)
        .filter_map(|c| {
            world
                .data
                .manor
                .seed_by_crop(c.crop_id)
                .map(|s| s.mature_id)
        })
        .filter(|&mature_id| {
            world
                .clans
                .get(&clan_id)
                .is_none_or(|clan| clan.warehouse.0.count_of(mature_id) == 0)
        })
        .count()
        .to_i32();
    let fits = world.clans.get(&clan_id).is_some_and(|clan| {
        (clan.warehouse.size().to_i32() + slots) <= world.cfg.character.warehouse_slots_clan
    });
    let cost = manor_cost(world, castle_id, true);
    if !fits || crate::game_loop::siege::treasury::treasury(world, castle_id) < cost {
        world.manor.set_seed_production(castle_id, true, Vec::new());
        world.manor.set_crop_procure(castle_id, true, Vec::new());
        notify_leader(
            world,
            castle_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_IN_THE_CLAN_WAREHOUSE_FOR_THE_MANOR_TO_OPERATE,
        );
    } else {
        crate::game_loop::siege::treasury::add_to_treasury_no_tax(world, castle_id, -cost);
    }
}

pub(crate) fn manor_cost(world: &World, castle_id: i32, next_period: bool) -> i64 {
    let seeds: i64 = world
        .manor
        .seed_production(castle_id, next_period)
        .iter()
        .map(|sp| match world.data.manor.seed_by_id(sp.seed_id) {
            None => 1,
            Some(_) => i64::from(reference_price(world, sp.seed_id)) * sp.start_amount,
        })
        .sum();
    let crops: i64 = world
        .manor
        .crop_procure(castle_id, next_period)
        .iter()
        .map(|cp| cp.price * cp.start_amount)
        .sum();
    seeds + crops
}

fn add_to_clan_warehouse(world: &mut World, clan_id: i32, item_id: i32, count: i64) {
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let has_stack = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.warehouse.0.count_of(item_id) > 0);
    let object_id = if stackable && has_stack {
        0
    } else {
        match world.alloc_object_id() {
            Some(id) => id,
            None => return,
        }
    };
    let World { clans, data, .. } = world;
    if let Some(clan) = clans.get_mut(&clan_id) {
        clan.warehouse
            .0
            .add_item(&data.item_data, object_id, item_id, count);
    }
    crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
}
