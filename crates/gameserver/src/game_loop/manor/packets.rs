use super::persist::save_after_action;
use super::reference_price;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::helpers::send_sm_to_client;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::npc::npc_template;
use crate::game_loop::world::World;
use commons::network::{PacketReader, ReadField};
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::clan::CS_MANOR_ADMIN;
use data::model::components::player::LastFolkNpc;
use data::model::manor::CropProcure;
use data::model::manor::SeedProduction;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

fn manor_setup_gate(world: &mut World, client_id: u32, manor_id: i32) -> Option<i32> {
    let player_oid = match world.clients.get(&client_id) {
        Some(crate::game_loop::session::ClientSession::InGame(s)) => s.player_object_id(),
        _ => return None,
    };
    let ok = world.manor.is_modifiable_period() && {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return fail(world, client_id);
        };
        let owns = p.clan_id != 0
            && world.clans.get(&p.clan_id).is_some_and(|c| {
                c.castle_id == manor_id && c.has_privilege(player_oid, p.clan_privs, CS_MANOR_ADMIN)
            });
        let in_range =
            crate::game_loop::combat::target::attackable::near_last_folk(world, player_oid);
        owns && in_range
    };
    if ok {
        Some(player_oid)
    } else {
        fail(world, client_id)
    }
}

fn fail(world: &World, client_id: u32) -> Option<i32> {
    send_action_failed(world, client_id);
    None
}

/// A count that does not match the bytes on the wire is a forged packet:
/// reading it would truncate the batch or allocate up to 2^31 empty lines.
fn read_batch<T: ReadField>(world: &World, body: &[u8], batch: usize) -> Option<(i32, Vec<T>)> {
    let mut r = PacketReader::new(body);
    let manor_id = r.read_i32()?;
    let count = read_batch_count(world, &mut r, batch)?;
    let lines = (0..count)
        .map(|_| r.read::<T>())
        .collect::<Option<Vec<T>>>()?;
    Some((manor_id, lines))
}

fn read_batch_count(world: &World, r: &mut PacketReader, batch: usize) -> Option<i32> {
    let max_lines = world.cfg.character.max_item_in_packet();
    let count = r.read_i32()?;
    (count > 0 && count <= max_lines && r.remaining() == count.to_usize() * batch).then_some(count)
}

pub(crate) fn handle_request_set_seed(world: &mut World, client_id: u32, body: &[u8]) {
    const BATCH: usize = 4 + 8 + 8;
    let Some((manor_id, lines)) = read_batch::<(i32, i64, i64)>(world, body, BATCH) else {
        return;
    };
    let mut items = Vec::with_capacity(lines.len());
    for (item_id, sales, price) in lines {
        if item_id < 1 || sales < 0 || price < 0 {
            return;
        }
        if sales > 0 {
            items.push((item_id, sales, price));
        }
    }
    if items.is_empty() {
        return;
    }
    let Some(_player) = manor_setup_gate(world, client_id, manor_id) else {
        return;
    };
    let rate = world.cfg.rates.rate_drop_manor;
    let list: Vec<SeedProduction> = items
        .into_iter()
        .filter_map(|(seed_id, sales, price)| {
            let seed = world.data.manor.seed_by_id(seed_id)?;
            let ref_price = reference_price(world, seed_id);
            let min = (f64::from(ref_price) * 0.6).to_i64();
            let max = i64::from(ref_price) * 10;
            (sales <= i64::from(seed.limit_seeds) * i64::from(rate) && price >= min && price <= max)
                .then_some(SeedProduction {
                    seed_id,
                    amount: sales,
                    price,
                    start_amount: sales,
                })
        })
        .collect();
    world.manor.set_next_seed_production(manor_id, list);
    save_after_action(world, manor_id);
}

pub(crate) fn handle_request_set_crop(world: &mut World, client_id: u32, body: &[u8]) {
    const BATCH: usize = 4 + 8 + 8 + 1;
    let Some((manor_id, lines)) = read_batch::<(i32, i64, i64, u8)>(world, body, BATCH) else {
        return;
    };
    let mut items = Vec::with_capacity(lines.len());
    for (item_id, sales, price, reward_type) in lines {
        if item_id < 1 || sales < 0 || price < 0 {
            return;
        }
        if sales > 0 {
            items.push((item_id, sales, price, i32::from(reward_type)));
        }
    }
    if items.is_empty() {
        return;
    }
    let Some(_player) = manor_setup_gate(world, client_id, manor_id) else {
        return;
    };
    let rate = world.cfg.rates.rate_drop_manor;
    let list: Vec<CropProcure> = items
        .into_iter()
        .filter_map(|(crop_id, sales, price, reward_type)| {
            let seed = world
                .data
                .manor
                .seeds_for_castle(manor_id)
                .iter()
                .find(|s| s.crop_id == crop_id)?;
            let ref_price = reference_price(world, crop_id);
            let min = (f64::from(ref_price) * 0.6).to_i64();
            let max = i64::from(ref_price) * 10;
            (sales <= i64::from(seed.limit_crops) * i64::from(rate) && price >= min && price <= max)
                .then_some(CropProcure {
                    crop_id,
                    amount: sales,
                    price,
                    start_amount: sales,
                    reward_type,
                })
        })
        .collect();
    world.manor.set_next_crop_procure(manor_id, list);
    save_after_action(world, manor_id);
}

fn manor_manager_castle(world: &World, player_oid: i32) -> Option<i32> {
    let &LastFolkNpc(npc) = world.objects.get_component::<LastFolkNpc>(&player_oid)?;
    if !crate::game_loop::commerce::shop::is_merchant(world, npc)
        || !crate::game_loop::combat::target::attackable::can_interact(world, player_oid, npc)
    {
        return None;
    }
    let castle = npc_template(world, npc).map(|t| t.ai_param_i32("manor_id", -1))?;
    (castle >= 0).then_some(castle)
}

fn weight_and_slots(world: &World, player_oid: i32, item_id: i32, count: i64) -> (i64, i64) {
    let weight = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| i64::from(t.weight));
    let slots = crate::game_loop::stats::weight::slots_needed(world, player_oid, item_id, count);
    (count.saturating_mul(weight), slots)
}

fn read_buy_seed(world: &World, body: &[u8]) -> Option<(i32, Vec<(i32, i64)>)> {
    const BATCH: usize = 4 + 8;
    let (manor_id, items) = read_batch::<(i32, i64)>(world, body, BATCH)?;
    if items.iter().any(|&(item_id, cnt)| cnt < 1 || item_id < 1) {
        return None;
    }
    Some((manor_id, items))
}

pub(crate) fn handle_request_buy_seed(world: &mut World, client_id: u32, body: &[u8]) {
    let parsed = read_buy_seed(world, body);
    let player_oid = match world.clients.get(&client_id) {
        Some(crate::game_loop::session::ClientSession::InGame(s)) => s.player_object_id(),
        _ => return,
    };
    if !crate::game_loop::client::flood::allows_transaction(
        world,
        client_id,
        "You are buying seeds too fast!",
    ) {
        return;
    }
    let Some((manor_id, items)) = parsed else {
        send_action_failed(world, client_id);
        return;
    };
    if world.manor.is_under_maintenance()
        || !world.data.manor.manor_castle_ids().contains(&manor_id)
        || manor_manager_castle(world, player_oid) != Some(manor_id)
    {
        send_action_failed(world, client_id);
        return;
    }

    let mut total_price = 0i64;
    let mut total_weight = 0i64;
    let mut slots = 0i64;
    for &(item_id, cnt) in &items {
        let ok = world
            .manor
            .seed_product(manor_id, item_id, false)
            .is_some_and(|sp| {
                sp.price > 0 && sp.amount >= cnt && world.cfg.character.max_adena / cnt >= sp.price
            });
        if !ok {
            send_action_failed(world, client_id);
            return;
        }
        let price = world
            .manor
            .seed_product(manor_id, item_id, false)
            .map_or(0, |sp| sp.price);
        total_price = total_price.saturating_add(price.saturating_mul(cnt));
        if total_price > world.cfg.character.max_adena {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                player_oid,
                &format!(
                    "Player {player_oid} tried to purchase over {max_adena} adena worth of goods.",
                    max_adena = world.cfg.character.max_adena
                ),
            );
            send_action_failed(world, client_id);
            return;
        }
        let (line_weight, line_slots) = weight_and_slots(world, player_oid, item_id, cnt);
        total_weight = total_weight.saturating_add(line_weight);
        slots = slots.saturating_add(line_slots);
    }

    // Checked in the order weight, slots, adena: an overloaded player with no
    // money is told about the weight.
    if !crate::game_loop::stats::weight::validate_weight(world, player_oid, total_weight) {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT, &[]),
        );
        return;
    }
    if !crate::game_loop::stats::weight::validate_capacity(world, player_oid, slots) {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm_ids::YOUR_INVENTORY_IS_FULL, &[]),
        );
        return;
    }

    let adena = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player_oid)
        .map_or(0, data::model::inventory::Inventory::adena);
    if adena < total_price {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]),
        );
        return;
    }
    if total_price > 0
        && !inventory::take_items(world, client_id, player_oid, ADENA_ID, total_price)
    {
        return;
    }

    for &(item_id, cnt) in &items {
        if world.manor.decrease_seed_amount(manor_id, item_id, cnt) {
            give_with_obtained_message(world, client_id, player_oid, item_id, cnt);
        }
    }
    // An unowned castle takes nothing: the adena just leaves the economy.
    if total_price > 0 {
        crate::game_loop::siege::treasury::add_from_player(
            world,
            player_oid,
            manor_id,
            total_price,
        );
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_ADENA_DISAPPEARED,
            &[SmParam::Long(total_price)],
        );
        save_after_action(world, manor_id);
    }
}

fn give_with_obtained_message(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_id: i32,
    count: i64,
) {
    send_to_client(
        world,
        client_id,
        server_packets::obtained_item_sm(item_id, count),
    );
    if let Some(changes) = inventory::add_inventory_item_changes(world, player_oid, item_id, count)
    {
        inventory::send_inventory_update(world, player_oid, &changes);
    }
}

pub(crate) fn handle_request_procure_crop_list(world: &mut World, client_id: u32, body: &[u8]) {
    use data::model::inventory::Inventory;
    const BATCH: usize = 4 + 4 + 4 + 8;
    let mut r = PacketReader::new(body);
    let Some(count) = read_batch_count(world, &mut r, BATCH) else {
        return;
    };
    let mut items = Vec::with_capacity(count.to_usize());
    for _ in 0..count {
        let (Some(obj_id), Some(crop_id), Some(item_manor), Some(cnt)) =
            (r.read_i32(), r.read_i32(), r.read_i32(), r.read_i64())
        else {
            return;
        };
        if obj_id < 1 || crop_id < 1 || item_manor < 0 || cnt < 0 {
            return;
        }
        items.push((obj_id, crop_id, item_manor, cnt));
    }

    let player_oid = match world.clients.get(&client_id) {
        Some(crate::game_loop::session::ClientSession::InGame(s)) => s.player_object_id(),
        _ => return,
    };
    let Some(castle_id) = (if world.manor.is_under_maintenance() {
        None
    } else {
        manor_manager_castle(world, player_oid).filter(|&manor_id| {
            world
                .objects
                .get_component::<LastFolkNpc>(&player_oid)
                .and_then(|&LastFolkNpc(npc)| {
                    world
                        .objects
                        .get_component::<data::model::components::space::Position>(&npc)
                })
                .and_then(|pos| world.data.zone_data.nearest_castle_at(pos.x, pos.y, pos.z))
                == Some(manor_id)
        })
    }) else {
        send_action_failed(world, client_id);
        return;
    };

    // A crop stack named twice would pass the per-line check on both lines and
    // be paid twice: refuse the whole request.
    if crate::game_loop::items::item_lock::names_an_item_twice(items.iter().map(|l| l.0)) {
        send_action_failed(world, client_id);
        return;
    }

    // The crop count stands in for the reward count in weight and slots, as the
    // reward count is not known yet.
    let mut weight = 0i64;
    let mut slots = 0i64;
    for &(obj_id, crop_id, item_manor, cnt) in &items {
        let item_ok = world
            .objects
            .get_component::<Inventory>(&player_oid)
            .and_then(|i| i.item_by_object_id(obj_id))
            .is_some_and(|(id, held)| id == crop_id && held >= cnt);
        let Some(reward_type) = world
            .manor
            .crop_procure_for(item_manor, crop_id, false)
            .filter(|cp| cp.amount >= cnt)
            .map(|cp| cp.reward_type)
        else {
            send_action_failed(world, client_id);
            return;
        };
        if !item_ok {
            send_action_failed(world, client_id);
            return;
        }
        if let Some(reward_id) = reward_id_of(world, crop_id, reward_type) {
            let (line_weight, line_slots) = weight_and_slots(world, player_oid, reward_id, cnt);
            weight = weight.saturating_add(line_weight);
            slots = slots.saturating_add(line_slots);
        }
    }
    if !crate::game_loop::stats::weight::validate_weight(world, player_oid, weight) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT);
        return;
    }
    if !crate::game_loop::stats::weight::validate_capacity(world, player_oid, slots) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOUR_INVENTORY_IS_FULL);
        return;
    }

    let mut sold_at: Vec<i32> = Vec::new();
    for &(obj_id, crop_id, item_manor, cnt) in &items {
        let (price, reward_type) = world
            .manor
            .crop_procure_for(item_manor, crop_id, false)
            .map(|cp| (cnt.saturating_mul(cp.price), cp.reward_type))
            .expect("validated in loop 1");
        let Some(reward_id) = reward_id_of(world, crop_id, reward_type) else {
            continue;
        };
        let reward_price = i64::from(reference_price(world, reward_id));
        if reward_price == 0 {
            continue;
        }
        let failed_line = server_packets::system_message_with(
            sm_ids::FAILED_IN_TRADING_S2_OF_S1_CROPS,
            &[SmParam::ItemName(crop_id), SmParam::Long(cnt)],
        );
        let reward_count = price / reward_price;
        if reward_count < 1 {
            send_to_client(world, client_id, failed_line);
            continue;
        }
        let fee = if castle_id == item_manor {
            0
        } else {
            (price.to_f64() * 0.05).to_i64()
        };
        if fee > 0 && inventory::adena(world, player_oid) < fee {
            send_to_client(world, client_id, failed_line);
            send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
            continue;
        }

        if !world.manor.decrease_crop_amount(item_manor, crop_id, cnt)
            || (fee > 0 && !inventory::reduce_adena(world, client_id, player_oid, fee))
        {
            continue;
        }
        let Some(change) = inventory::remove_inventory_item_change(world, player_oid, obj_id, cnt)
        else {
            continue;
        };
        inventory::send_inventory_update(world, player_oid, &[change]);
        inventory::send_disappeared(world, client_id, crop_id, cnt);
        give_with_obtained_message(world, client_id, player_oid, reward_id, reward_count);
        if !sold_at.contains(&item_manor) {
            sold_at.push(item_manor);
        }
    }
    for manor_id in sold_at {
        save_after_action(world, manor_id);
    }
}

fn reward_id_of(world: &World, crop_id: i32, reward_type: i32) -> Option<i32> {
    world.data.manor.seed_by_crop(crop_id).map(|s| {
        if reward_type == 1 {
            s.reward1
        } else {
            s.reward2
        }
    })
}
