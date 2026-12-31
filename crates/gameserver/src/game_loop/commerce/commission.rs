//! The auction house (R9): Java's `ItemCommissionManager`, the commission
//! manager NPC's `show_commission`, and the `RequestCommission*` packets
//! (ex 0x98–0xA0). The listings are world state in
//! [`data::model::commission::Commission`].
//!
//! Departures from Java, each on the plan's F-list:
//! - a registration spends every voucher it used, where Java's single
//!   `switch` spent only one of an extension and a discount used together;
//! - an item is not refused while the player casts a skill that does not
//!   consume it (`Item.isAvailable`'s inverted casting test).

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::items::item_lock;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::item_data::template::ItemTemplate;
use data::model::commission::{self as model, CommissionItem};
use data::model::components::commerce::LastCommissionInfos;
use data::model::components::player::LastFolkNpc;
use data::model::inventory::{Inventory, ItemChange, ItemInstance};
use data::model::mail::{MailType, Message};
use network::server_packets::{self as sp, CommissionLine, sm_ids};

fn send(world: &World, client_id: u32, packet: Vec<u8>) {
    helpers::send_to_client(world, client_id, packet);
}

fn send_sm(world: &World, client_id: u32, id: i16) {
    helpers::send_sm_bare_to_client(world, client_id, id);
}

/// `ItemCommissionManager.isPlayerAllowedToInteract`: the last folk NPC the
/// player spoke to is a commission manager within 250.
fn allowed_to_interact(world: &World, player: i32) -> bool {
    let Some(&LastFolkNpc(npc)) = world.objects.get_component::<LastFolkNpc>(&player) else {
        return false;
    };
    crate::game_loop::npc::npc_template(world, npc)
        .is_some_and(|t| t.type_name == "CommissionManager")
        && crate::game_loop::space::distance::distance_3d(world, player, npc)
            .is_some_and(|d| d <= model::INTERACTION_DISTANCE)
}

/// The gate every commission packet opens with: a player out of reach of a
/// commission manager gets the window closed.
fn interacting_player(world: &World, client_id: u32) -> Option<i32> {
    let player = world.player_oid(client_id)?;
    if !allowed_to_interact(world, player) {
        send(world, client_id, sp::ex_close_commission());
        return None;
    }
    Some(player)
}

/// [`interacting_player`] and the listing their packet names. A packet too short
/// to name one is dropped before the gate.
fn chosen_listing(world: &World, client_id: u32, body: &[u8]) -> Option<(i32, i64)> {
    let commission_id = commons::network::PacketReader::new(body).read_i64()?;
    Some((interacting_player(world, client_id)?, commission_id))
}

/// `!player.isInventoryUnder80(false) || player.getWeightPenalty() >= 3`.
fn too_burdened(world: &World, player: i32) -> bool {
    !crate::game_loop::stats::weight::is_inventory_under_80(world, player)
        || crate::game_loop::stats::weight::current_penalty(world, player) >= 3
}

fn line<'a>(world: &'a World, c: &'a CommissionItem) -> Option<CommissionLine<'a>> {
    Some(CommissionLine {
        commission_id: c.commission_id,
        price_per_unit: c.price_per_unit,
        duration_days: c.duration_days,
        end_seconds: (c.end_millis() / 1000).to_i32(),
        // `new ItemInfo(item)` at listing: the visual id the seller answers.
        item: crate::game_loop::items::conditions::with_owner_visual(world, c.owner_id, c.item),
        template: world.data.item_data.get(c.item.item_id)?,
    })
}

// ---------------------------------------------------------------------------
// Boot and expiry.
// ---------------------------------------------------------------------------

/// `ItemCommissionManager`'s constructor: every listing back, the ones whose
/// time ran out while the server was down expired at once.
pub(crate) fn on_loaded(world: &mut World, rows: Vec<db::CommissionItemRow>) {
    let now = commons::util::now_millis();
    for row in rows {
        let item = ItemInstance::from_row(&row.item);
        let listing = CommissionItem {
            commission_id: row.commission_id,
            owner_id: row.owner_id,
            item,
            price_per_unit: row.price_per_unit,
            start_millis: row.start_millis,
            duration_days: row.duration_days,
            discount_percent: row.discount_percent,
        };
        let (id, end) = (listing.commission_id, listing.end_millis());
        world.commission.insert(listing);
        if end < now {
            expire_sale(world, id);
        } else {
            schedule_expiry(world, id, end - now);
        }
    }
}

fn schedule_expiry(world: &mut World, commission_id: i64, delay_ms: i64) {
    let fire_at = world.tick + data::model::ticks::ms_to_ticks(delay_ms);
    world.scheduler.schedule(
        fire_at,
        crate::game_loop::scheduler::ScheduledTask::CommissionExpire { commission_id },
    );
}

/// `ScheduledTask::CommissionExpire`. A listing bought or cancelled first is
/// gone, which is what Java's cancelled sale-end task amounts to.
pub(crate) fn handle_expiry(world: &mut World, commission_id: i64) {
    expire_sale(world, commission_id);
}

/// `expireSale`: the listing comes down and its item goes back to the seller
/// in a `COMMISSION_ITEM_RETURNED` letter.
fn expire_sale(world: &mut World, commission_id: i64) {
    let Some(listing) = world.commission.remove(commission_id) else {
        return;
    };
    delete_from_db(world, &listing);
    let Some(message_id) = new_letter(world, &listing, MailType::CommissionItemReturned) else {
        return;
    };
    let catalog = &world.data.item_data;
    world
        .mail
        .attachments
        .entry(message_id)
        .or_default()
        .insert_moved(
            catalog,
            listing.item.object_id,
            &listing.item,
            listing.item.count,
        );
    crate::game_loop::mail::deliver(world, message_id);
}

fn delete_from_db(world: &World, listing: &CommissionItem) {
    let _ = world.db.send(db::DbCommand::DeleteCommissionItem {
        commission_id: listing.commission_id,
        object_id: listing.item.object_id,
    });
}

/// Java `new MailMessage(ownerId, item, mailType)` with its attachments
/// created: a system letter to the seller named after the item, the sold
/// item's preview on a sale letter. Returns its message id.
fn new_letter(world: &mut World, listing: &CommissionItem, mail_type: MailType) -> Option<i32> {
    let message_id = world.alloc_object_id()?;
    let template = world.data.item_data.get(listing.item.item_id);
    let name = template.map_or_default(|t| t.name.clone());
    let mut message = Message::new_system_mail(
        message_id,
        listing.owner_id,
        String::new(),
        name,
        mail_type,
        commons::util::now_millis(),
    );
    message.has_attachments = true;
    if mail_type == MailType::CommissionItemSold {
        message.item_id = listing.item.item_id;
        message.enchant_lvl = listing.item.enchant_level;
        if let Some(t) = template {
            message.elementals = sale_elementals(&listing.item, t);
        }
    }
    world.mail.insert(message);
    Some(message_id)
}

/// The six attribute values a sale letter shows, by client id: an armor's
/// defences, or a weapon's attack attribute.
fn sale_elementals(item: &ItemInstance, template: &ItemTemplate) -> [i32; 6] {
    use data::item_data::kinds::ItemKind;
    use data::model::stats::Element;
    let mut out = [0; 6];
    match template.kind {
        ItemKind::Armor => {
            for el in Element::ALL {
                out[el.index()] = data::model::attributes::defence_attribute(item, template, el);
            }
        }
        ItemKind::Weapon => {
            if let Some((el, power)) = data::model::attributes::attack_attribute(item, template) {
                out[el.index()] = power;
            }
        }
        ItemKind::Etc => {}
    }
    out
}

// ---------------------------------------------------------------------------
// The window.
// ---------------------------------------------------------------------------

/// `CommissionManager.onBypassFeedback("show_commission")`.
pub(crate) fn show_commission(world: &World, client_id: u32) {
    send(world, client_id, sp::ex_show_commission());
}

/// `RequestCommissionRegistrableItemList`: the items the player could list.
pub(crate) fn handle_registrable_item_list(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(player) = interacting_player(world, client_id) else {
        return;
    };
    let items: Vec<(&ItemInstance, &ItemTemplate)> = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or_default(|inv| {
            inv.unequipped_with_templates(&world.data.item_data)
                .filter(|(it, t)| item_lock::in_available_items(world, player, it, t, false, false))
                .collect()
        });
    let rows = crate::game_loop::items::conditions::owner_rows(
        world,
        player,
        items.iter().map(|(it, _)| *it),
    );
    send(
        world,
        client_id,
        sp::ex_response_commission_item_list(1, &items, &rows),
    );
    send(
        world,
        client_id,
        sp::ex_response_commission_item_list(2, &items, &rows),
    );
}

/// `RequestCommissionInfo`: the form's preset for an item, from the player's
/// last registration of that item id.
pub(crate) fn handle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(object_id) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = interacting_player(world, client_id) else {
        return;
    };
    let preset = inventory::item_id_of(world, player, object_id).and_then(|item_id| {
        world
            .objects
            .get_component::<LastCommissionInfos>(&player)
            .and_then(|infos| infos.0.get(&item_id))
            .map(|&(price, count, duration)| (item_id, price, count, duration))
    });
    send(world, client_id, sp::ex_response_commission_info(preset));
}

/// `RequestCommissionCancel`: Java reads nothing and does nothing.
pub(crate) fn handle_cancel(_world: &mut World, _client_id: u32, _body: &[u8]) {}

/// `RequestCommissionList`: the listings matching a category, grade and name.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(depth), Some(item_type), Some(_kind), Some(grade), Some(query)) = (
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_string(),
    ) else {
        return;
    };
    if interacting_player(world, client_id).is_none() {
        return;
    }
    // `_type` 0 (general) and 1 (rare) filter nothing in Java.
    let tree = (depth == 1).then(|| model::tree_type(item_type)).flatten();
    let leaf = (depth == 2 && model::is_item_type(item_type)).then_some(item_type);
    let grade = grade_filter(grade);
    let query = query.to_lowercase();
    let mut lines = Vec::new();
    for c in world.commission.items.values() {
        let Some(t) = world.data.item_data.get(c.item.item_id) else {
            continue;
        };
        if tree.is_some_and(|types| !types.contains(&t.commission_item_type))
            || leaf.is_some_and(|ty| t.commission_item_type != ty)
            || grade.is_some_and(|g| t.crystal_type != g)
            || !(query.is_empty() || t.name.to_lowercase().contains(&query))
        {
            continue;
        }
        if let Some(l) = line(world, c) {
            lines.push(l);
        }
        if lines.len() >= model::ITEMS_LIMIT_PER_REQUEST {
            break;
        }
    }
    if lines.is_empty() {
        send(
            world,
            client_id,
            sp::ex_response_commission_list(sp::COMMISSION_LIST_ITEM_DOES_NOT_EXIST, 0, 0, &[], 0),
        );
        return;
    }
    let now = (commons::util::now_millis() / 1000).to_i32();
    let chunks = lines.len().div_ceil(model::MAX_CHUNK_SIZE);
    // Java sends the chunks last first.
    for i in (0..chunks).rev() {
        let pkt = sp::ex_response_commission_list(
            sp::COMMISSION_LIST_AUCTIONS,
            now,
            i.to_i32(),
            &lines,
            i * model::MAX_CHUNK_SIZE,
        );
        send(world, client_id, pkt);
    }
}

/// `RequestCommissionList`'s `_grade`: 0–9 pick a crystal type, anything else
/// filters nothing.
fn grade_filter(grade: i32) -> Option<data::item_data::kinds::CrystalType> {
    use data::item_data::kinds::CrystalType;
    Some(match grade {
        0 => CrystalType::None,
        1 => CrystalType::D,
        2 => CrystalType::C,
        3 => CrystalType::B,
        4 => CrystalType::A,
        5 => CrystalType::S,
        6 => CrystalType::S80,
        7 => CrystalType::R,
        8 => CrystalType::R95,
        9 => CrystalType::R99,
        _ => return None,
    })
}

/// `RequestCommissionRegisteredItem` → `showPlayerAuctions`: the player's own
/// listings, at most ten.
pub(crate) fn handle_registered_item(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(player) = interacting_player(world, client_id) else {
        return;
    };
    let lines: Vec<CommissionLine<'_>> = world
        .commission
        .owned_by(player)
        .take(model::MAX_ITEMS_REGISTERED_PER_PLAYER)
        .filter_map(|c| line(world, c))
        .collect();
    let pkt = if lines.is_empty() {
        sp::ex_response_commission_list(sp::COMMISSION_LIST_PLAYER_AUCTIONS_EMPTY, 0, 0, &[], 0)
    } else {
        let now = (commons::util::now_millis() / 1000).to_i32();
        sp::ex_response_commission_list(sp::COMMISSION_LIST_PLAYER_AUCTIONS, now, 0, &lines, 0)
    };
    send(world, client_id, pkt);
}

/// `RequestCommissionBuyInfo`: the listing about to be bought.
pub(crate) fn handle_buy_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, commission_id)) = chosen_listing(world, client_id, body) else {
        return;
    };
    if too_burdened(world, player) {
        send_sm(
            world,
            client_id,
            sm_ids::IF_THE_WEIGHT_IS_80_OR_MORE_AND_THE_INVENTORY_NUMBER_IS_90_OR_MORE_PURCHASE_CANCELLATION_IS_NOT_POSSIBLE,
        );
        send(world, client_id, sp::ex_response_commission_buy_info(None));
        return;
    }
    let pkt = world
        .commission
        .get(commission_id)
        .and_then(|c| line(world, c))
        .map(|l| sp::ex_response_commission_buy_info(Some(&l)));
    if let Some(pkt) = pkt {
        send(world, client_id, pkt);
    } else {
        send_sm(
            world,
            client_id,
            sm_ids::ITEM_PURCHASE_IS_NOT_AVAILABLE_BECAUSE_THE_CORRESPONDING_ITEM_DOES_NOT_EXIST,
        );
        send(world, client_id, sp::ex_response_commission_buy_info(None));
    }
}

// ---------------------------------------------------------------------------
// Register.
// ---------------------------------------------------------------------------

/// `RequestCommissionRegister`. A malformed discount or duration, or a voucher
/// the player does not hold, is dropped without an answer, as Java logs and
/// returns.
pub(crate) fn handle_register(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (
        Some(object_id),
        Some(_name),
        Some(price_per_unit),
        Some(count),
        Some(duration_type),
        Some(fee_discount_type),
    ) = (
        r.read_i32(),
        r.read_string(),
        r.read_i64(),
        r.read_i64(),
        r.read_i32(),
        r.read_i16(),
    )
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let holds = |item_id: i32| inventory::count_of(world, player, item_id) > 0;
    if !(0..=2).contains(&fee_discount_type)
        || (fee_discount_type == 1 && !holds(model::DISCOUNT_30))
        || (fee_discount_type == 2 && !holds(model::DISCOUNT_100))
        || !(0..=5).contains(&duration_type)
        || (duration_type == 4 && !holds(model::EXTENSION_15_DAYS))
        || (duration_type == 5 && !holds(model::EXTENSION_30_DAYS))
    {
        return;
    }
    if interacting_player(world, client_id).is_none() {
        return;
    }
    let discount = (i32::from(fee_discount_type) * 30 * i32::from(fee_discount_type)).min(100);
    register_item(
        world,
        client_id,
        player,
        object_id,
        count,
        price_per_unit,
        duration_type.to_usize(),
        discount,
    );
}

fn register_failed(world: &World, client_id: u32, message: i16) {
    send_sm(world, client_id, message);
    send(world, client_id, sp::ex_response_commission_register(0));
}

/// `ItemCommissionManager.registerItem`.
#[allow(clippy::too_many_arguments)]
fn register_item(
    world: &mut World,
    client_id: u32,
    player: i32,
    object_id: i32,
    count: i64,
    price_per_unit: i64,
    duration_type: usize,
    discount: i32,
) {
    if count < 1 {
        register_failed(
            world,
            client_id,
            sm_ids::THE_ITEM_HAS_FAILED_TO_BE_REGISTERED,
        );
        return;
    }
    // Fixed: Java's product wraps, so a huge or negative unit price could pass
    // as a small total.
    let Some(total_price) = count
        .checked_mul(price_per_unit)
        .filter(|&total| total > model::MIN_REGISTRATION_AND_SALE_FEE)
    else {
        register_failed(
            world,
            client_id,
            sm_ids::THE_ITEM_CANNOT_BE_REGISTERED_BECAUSE_REQUIREMENTS_ARE_NOT_MET,
        );
        return;
    };
    let held = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| {
            let item = inv.by_object_id(object_id)?;
            let equipped = inv.paperdoll_slot_of(object_id).is_some();
            Some((*item, equipped))
        });
    let available = held.is_some_and(|(item, equipped)| {
        !equipped
            && item.count >= count
            && world
                .data
                .item_data
                .get(item.item_id)
                .is_some_and(|t| item_lock::is_available(world, player, &item, t, false, false))
    });
    let Some((item, _)) = held.filter(|_| available) else {
        register_failed(
            world,
            client_id,
            sm_ids::THE_ITEM_HAS_FAILED_TO_BE_REGISTERED,
        );
        return;
    };
    let duration_days = model::DURATION[duration_type];
    if world.commission.owned_by(player).count() >= model::MAX_ITEMS_REGISTERED_PER_PLAYER {
        register_failed(
            world,
            client_id,
            sm_ids::THE_MAXIMUM_NUMBER_OF_AUCTION_HOUSE_ITEMS_FOR_REGISTRATION_IS_10,
        );
        return;
    }
    let registration_fee = model::MIN_REGISTRATION_AND_SALE_FEE
        .to_f64()
        .max(
            (total_price.to_f64() * model::REGISTRATION_FEE_PER_DAY)
                * f64::from(duration_days.min(7)),
        )
        .to_i64();
    // `getInventory().reduceAdena`: no packet of its own; the item list the
    // detach sends shows it.
    if registration_fee <= 0 || inventory::adena(world, player) < registration_fee {
        register_failed(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA_TO_REGISTER_THE_ITEM,
        );
        return;
    }
    // `detachItem(…, COMMISSION, …)`: a part of a stack leaves under a new
    // object id, a whole one under its own.
    let listed_oid = if count < item.count {
        if let Some(id) = world.alloc_object_id() {
            id
        } else {
            register_failed(
                world,
                client_id,
                sm_ids::THE_ITEM_HAS_FAILED_TO_BE_REGISTERED,
            );
            return;
        }
    } else {
        object_id
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_item(ADENA_ID, registration_fee);
        inv.remove_by_object_id(object_id, count);
    }
    let mut listed = item;
    listed.object_id = listed_oid;
    listed.count = count;
    inventory::send_inventory_item_list(world, player);

    // The vouchers: Java's one `switch (max(durationType, discount))` spends a
    // single voucher when an extension and a discount are used together; each
    // is spent here (F113).
    match duration_type {
        4 => {
            inventory::destroy_item_by_item_id(world, player, model::EXTENSION_15_DAYS, 1);
        }
        5 => {
            inventory::destroy_item_by_item_id(world, player, model::EXTENSION_30_DAYS, 1);
        }
        _ => {}
    }
    match discount {
        30 => {
            inventory::destroy_item_by_item_id(world, player, model::DISCOUNT_30, 1);
        }
        100 => {
            inventory::destroy_item_by_item_id(world, player, model::DISCOUNT_100, 1);
        }
        _ => {}
    }

    let listing = CommissionItem {
        commission_id: world.commission.alloc_id(),
        owner_id: player,
        item: listed,
        price_per_unit,
        start_millis: commons::util::now_millis(),
        duration_days,
        discount_percent: discount,
    };
    // The listing is stored at once, so the seller is first: item, fee and
    // vouchers have left them.
    crate::game_loop::net::store_player_now(world, player);
    let _ = world.db.send(db::DbCommand::InsertCommissionItem {
        row: db::CommissionItemRow {
            commission_id: listing.commission_id,
            owner_id: player,
            item: listed.to_row("COMMISSION".to_string(), 0),
            price_per_unit,
            start_millis: listing.start_millis,
            duration_days,
            discount_percent: discount,
        },
    });
    let (id, delay) = (
        listing.commission_id,
        listing.end_millis() - listing.start_millis,
    );
    world.commission.insert(listing);
    schedule_expiry(world, id, delay);
    if !world.objects.has_component::<LastCommissionInfos>(&player) {
        world
            .objects
            .add_components(&player, LastCommissionInfos::default());
    }
    if let Some(infos) = world
        .objects
        .get_component_mut::<LastCommissionInfos>(&player)
    {
        infos.0.insert(
            item.item_id,
            (price_per_unit, count, (duration_days - 1) / 2),
        );
    }
    send_sm(
        world,
        client_id,
        sm_ids::THE_ITEM_HAS_BEEN_SUCCESSFULLY_REGISTERED,
    );
    send(world, client_id, sp::ex_response_commission_register(1));
}

/// `getInventory().addItem(process, item, player, null)` for an instance coming
/// back whole: merged into a held stack or put back under its own object id,
/// then the one-line `InventoryUpdate`.
fn take_back(world: &mut World, player: i32, item: ItemInstance) {
    let catalog = &world.data.item_data;
    let merged = catalog.get(item.item_id).is_some_and(|t| t.is_stackable)
        && world
            .objects
            .get_component::<Inventory>(&player)
            .is_some_and(|inv| inv.first_of_item(item.item_id).is_some());
    let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) else {
        return;
    };
    let after = inv.restore_instance(catalog, item);
    let change = if merged {
        ItemChange::Modified(after)
    } else {
        ItemChange::Added(after)
    };
    inventory::send_inventory_update(world, player, &[change]);
}

// ---------------------------------------------------------------------------
// Delete and buy.
// ---------------------------------------------------------------------------

/// `RequestCommissionDelete` → `deleteItem`: the seller takes a listing down.
pub(crate) fn handle_delete(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, commission_id)) = chosen_listing(world, client_id, body) else {
        return;
    };
    let failed = |world: &World| {
        send(world, client_id, sp::ex_response_commission_delete(0));
    };
    let Some(owner) = world.commission.get(commission_id).map(|c| c.owner_id) else {
        send_sm(
            world,
            client_id,
            sm_ids::CANCELLATION_OF_SALE_HAS_FAILED_BECAUSE_REQUIREMENTS_ARE_NOT_MET,
        );
        failed(world);
        return;
    };
    if owner != player {
        failed(world);
        return;
    }
    if too_burdened(world, player) {
        send_sm(
            world,
            client_id,
            sm_ids::IF_THE_WEIGHT_IS_80_OR_MORE_AND_THE_INVENTORY_NUMBER_IS_90_OR_MORE_PURCHASE_CANCELLATION_IS_NOT_POSSIBLE,
        );
        send_sm(
            world,
            client_id,
            sm_ids::CANCELLATION_OF_SALE_HAS_FAILED_BECAUSE_REQUIREMENTS_ARE_NOT_MET,
        );
        failed(world);
        return;
    }
    let Some(listing) = world.commission.remove(commission_id) else {
        return;
    };
    delete_from_db(world, &listing);
    take_back(world, player, listing.item);
    crate::game_loop::net::store_player_now(world, player);
    send_sm(
        world,
        client_id,
        sm_ids::CANCELLATION_OF_SALE_FOR_THE_ITEM_IS_SUCCESSFUL,
    );
    send(world, client_id, sp::ex_response_commission_delete(1));
}

/// `RequestCommissionBuyItem` → `buyItem`: the buyer pays, the seller gets the
/// price less the sale fee by mail.
pub(crate) fn handle_buy_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, commission_id)) = chosen_listing(world, client_id, body) else {
        return;
    };
    let failed = |world: &World| {
        send(world, client_id, sp::ex_response_commission_buy_item(None));
    };
    let Some(listing) = world.commission.get(commission_id).cloned() else {
        send_sm(world, client_id, sm_ids::ITEM_PURCHASE_HAS_FAILED);
        failed(world);
        return;
    };
    if listing.owner_id == player {
        send_sm(world, client_id, sm_ids::ITEM_PURCHASE_HAS_FAILED);
        failed(world);
        return;
    }
    if too_burdened(world, player) {
        send_sm(
            world,
            client_id,
            sm_ids::IF_THE_WEIGHT_IS_80_OR_MORE_AND_THE_INVENTORY_NUMBER_IS_90_OR_MORE_PURCHASE_CANCELLATION_IS_NOT_POSSIBLE,
        );
        failed(world);
        return;
    }
    // A total past `i64` is more than anyone has (0 is refused below).
    let total_price = listing
        .item
        .count
        .checked_mul(listing.price_per_unit)
        .unwrap_or(0);
    // `getInventory().reduceAdena`: silent, as in Java; the update the
    // bought item sends carries the adena count.
    if total_price <= 0 || inventory::adena(world, player) < total_price {
        send_sm(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        failed(world);
        return;
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_item(ADENA_ID, total_price);
    }
    world.commission.remove(commission_id);
    delete_from_db(world, &listing);

    let bought = (
        listing.item.enchant_level,
        listing.item.item_id,
        listing.item.count,
    );
    send(
        world,
        client_id,
        sp::ex_response_commission_buy_item(Some(bought)),
    );
    // The listing is gone, then the buyer has paid and holds the item, then the
    // seller gets the money (Java mails the seller first): a crash in between
    // leaves neither the item nor the adena in two places.
    take_back(world, player, listing.item);
    crate::game_loop::net::store_player_now(world, player);

    // The fees, in Java's own float arithmetic.
    let discount_fee = listing.discount_percent.to_f32() / 100.0;
    let sale_fee = model::MIN_REGISTRATION_AND_SALE_FEE
        .to_f64()
        .max(
            (total_price.to_f64() * model::SALE_FEE_PER_DAY)
                * f64::from(listing.duration_days.min(7)),
        )
        .to_i64();
    let add_discount = (sale_fee.to_f32() * discount_fee).to_i64();
    if let Some(message_id) = new_letter(world, &listing, MailType::CommissionItemSold) {
        let payout = (total_price - sale_fee) + add_discount;
        if let Some(object_id) = world.alloc_object_id() {
            let catalog = &world.data.item_data;
            world
                .mail
                .attachments
                .entry(message_id)
                .or_default()
                .insert_instance(catalog, object_id, ADENA_ID, payout, 0, -1);
        }
        crate::game_loop::mail::deliver(world, message_id);
    }
}

/// Java `ItemCommissionManager.hasCommissionItems` as `markToDeleteChar`
/// means it: whether the character has anything listed (F115).
pub(crate) fn has_listings(world: &World, char_id: i32) -> bool {
    world.commission.owned_by(char_id).next().is_some()
}
