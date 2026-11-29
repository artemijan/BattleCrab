//! Purge (subjugation): the points a purge zone's monsters give toward its
//! keys, and the key gacha. The nine `ai/others/Subjugation/*Purge` scripts,
//! identical but for their category, and `clientpackets/subjugation`.
//!
//! The scripts register their monsters from `SubjugationData` at load; the
//! port's script registry is built before the data, so [`on_kill`] is called
//! beside the quest kill notification instead.
//!
//! Java quirks kept, through [`PurgeHolder`]'s getters:
//! - A character's first kill in a category is lost: its holder has no keys
//!   and none remaining, so its points read 0 until the next kill (or a
//!   store) turns the remaining keys into 40.
//! - The points are capped at a full bar before it turns into a key, so what
//!   the last kill gave past it is lost.
//! - The gacha's holder keeps no remaining keys, so the points read 0, and
//!   stop growing, until the keys are spent.
//!
//! The hot time hour is UTC here.

use std::collections::BTreeMap;

use commons::network::PacketReader;

use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::{inventory, vitality};
use crate::game_loop::helpers;
use crate::model::components::player::{PURGE_LAST_CATEGORY, PurgeHolder, PurgePoints};
use crate::network::server_packets as sp;
use crate::world::World;

const MAX_KEYS: i32 = 40;
const PURGE_MAX_POINT: i32 = 1_000_000;
/// The adena one gacha key costs besides itself.
const GACHA_FEE: i64 = 20_000;

/// The holders as `storeSubjugation` writes them.
pub(crate) fn rows_of(purge: &PurgePoints) -> Vec<crate::db::PurgeRow> {
    purge
        .0
        .iter()
        .map(|(&category, holder)| {
            let mut holder = *holder;
            crate::db::PurgeRow {
                category,
                points: holder.points(),
                keys: holder.keys,
                remaining_keys: holder.remaining_keys(),
            }
        })
        .collect()
}

/// `storeSubjugation`'s getter side effect on the live holders, once the rows
/// are read (the points first, so a row can carry 0 points where its live
/// holder keeps them): the remaining keys of one with no keys and none
/// remaining become 40.
pub(crate) fn after_store(world: &mut World, player_oid: i32) {
    if let Some(purge) = world.objects.get_component_mut::<PurgePoints>(&player_oid) {
        for holder in purge.0.values_mut() {
            holder.remaining_keys();
        }
    }
}

/// Whether `hour` (0–23) falls in one of the purge's hot times.
fn is_hot_time(hottimes: &[(i32, i32)], hour: i32) -> bool {
    hottimes.iter().any(|&(min, max)| hour >= min && max > hour)
}

/// The `*Purge` scripts' `onKill`.
pub(crate) fn on_kill(world: &mut World, killer: i32, npc_id: i32) {
    let Some(purge) = world.data.subjugation.by_npc(npc_id) else {
        return;
    };
    if vitality::vitality_points(world, killer) <= 0 {
        return;
    }
    let category = purge.category;
    let hour = ((commons::util::now_millis() / 3_600_000) % 24) as i32;
    let base = purge.npcs.get(&npc_id).copied().unwrap_or(0);
    let points_for_mob = if is_hot_time(&purge.hottimes, hour) {
        base * 2
    } else {
        base
    };
    let Some(held) = world.objects.get_component_mut::<PurgePoints>(&killer) else {
        return;
    };
    let (current_points, current_keys, remaining_keys) = match held.0.get_mut(&category) {
        Some(holder) => (holder.points(), holder.keys, holder.remaining_keys()),
        None => (0, 0, 0),
    };
    let mut holder = PurgeHolder {
        points: PURGE_MAX_POINT.min(current_points + points_for_mob),
        keys: current_keys,
        remaining_keys,
    };
    // `checkPurgeComplete`.
    let points = holder.points();
    if points >= PURGE_MAX_POINT && holder.keys < MAX_KEYS {
        holder = PurgeHolder {
            points: points - PURGE_MAX_POINT,
            keys: holder.keys + 1,
            remaining_keys: holder.remaining_keys() - 1,
        };
    }
    held.0.insert(category, holder);
    // `lastCategory`.
    if helpers::player_var_int(world, killer, PURGE_LAST_CATEGORY, 1) != category {
        helpers::set_player_var_int(world, killer, PURGE_LAST_CATEGORY, category);
    }
    helpers::send_to_player(
        world,
        killer,
        sp::ex_subjugation_sidebar(category, holder.points(), holder.keys),
    );
}

/// `ExSubjugationSidebar` for the last category hunted in, as `EnterWorld`
/// sends it.
pub(crate) fn sidebar_packet(purge: &PurgePoints, last_category: i32) -> Vec<u8> {
    let (points, keys) = purge
        .0
        .get(&last_category)
        .map_or((0, 0), |h| (h.points(), h.keys));
    sp::ex_subjugation_sidebar(last_category, points, keys)
}

/// `RequestSubjugationList`.
pub(crate) fn handle_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(held) = world.objects.get_component_mut::<PurgePoints>(&oid) else {
        return;
    };
    let rows: Vec<(i32, i32, i32, i32)> = held
        .0
        .iter_mut()
        .map(|(&category, holder)| {
            (
                category,
                holder.points(),
                holder.keys,
                holder.remaining_keys(),
            )
        })
        .collect();
    helpers::send_to_client(world, client_id, sp::ex_subjugation_list(&rows));
}

fn keys_of(world: &World, oid: i32, category: i32) -> Option<PurgeHolder> {
    world
        .objects
        .get_component::<PurgePoints>(&oid)
        .and_then(|p| p.0.get(&category).copied())
}

/// `RequestSubjugationGachaUI`.
pub(crate) fn handle_gacha_ui(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(category) = PacketReader::new(body).read_u8() else {
        return;
    };
    let category = i32::from(category);
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let keys = keys_of(world, oid, category).map_or(0, |h| h.keys);
    let packet =
        sp::ex_subjugation_gacha_ui(category, keys, world.data.subjugation.gacha(category));
    helpers::send_to_client(world, client_id, packet);
}

/// `RequestSubjugationGacha`: spend keys, and 20000 adena each, on the
/// category's gacha.
pub(crate) fn handle_gacha(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(category), Some(amount)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    if amount < 1 {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(held) = keys_of(world, oid, category) else {
        return;
    };
    let fee = GACHA_FEE * i64::from(amount);
    if held.keys < amount || inventory::adena(world, oid) <= fee {
        return;
    }
    // Java reads the gacha after the gates and would fail on a category with
    // none; nothing is taken here.
    let Some(items) = world.data.subjugation.gacha(category).map(<[_]>::to_vec) else {
        return;
    };
    inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, fee, false);
    let cur_keys = held.keys - amount;
    if let Some(purge) = world.objects.get_component_mut::<PurgePoints>(&oid) {
        purge.0.insert(
            category,
            PurgeHolder {
                points: held.points(),
                keys: cur_keys,
                remaining_keys: 0,
            },
        );
    }
    let max_bound: f64 = items.iter().map(|&(_, rate)| rate).sum();
    let mut rewards: BTreeMap<i32, i32> = BTreeMap::new();
    for _ in 0..amount {
        let mut rate = 0.0;
        for &(item_id, chance) in &items {
            if world.roll_f64() * (max_bound - rate) < chance {
                *rewards.entry(item_id).or_default() += 1;
                inventory::give_item_with_earned_message(world, client_id, oid, item_id, 1);
                crate::game_loop::character::daily_missions::on_purge_reward(world, oid);
                break;
            }
            rate += chance;
        }
    }
    let ui = sp::ex_subjugation_gacha_ui(category, cur_keys, Some(&items));
    helpers::send_to_client(world, client_id, ui);
    let rewards: Vec<(i32, i32)> = rewards.into_iter().collect();
    helpers::send_to_client(world, client_id, sp::ex_subjugation_gacha(&rewards));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hot_time_includes_its_start_and_not_its_end() {
        let hottimes = [(12, 14), (19, 23)];
        assert!(!is_hot_time(&hottimes, 11));
        assert!(is_hot_time(&hottimes, 12));
        assert!(is_hot_time(&hottimes, 13));
        assert!(!is_hot_time(&hottimes, 14));
        assert!(is_hot_time(&hottimes, 22));
        assert!(!is_hot_time(&hottimes, 23));
    }
}
