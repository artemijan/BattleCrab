use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{is_alike_dead, player_of};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::commerce::{PrivateStore, StoreItem};
use data::model::inventory::{Inventory, ItemInstance};
use network::server_packets::{self as sp};

use crate::game_loop::space::position::region_cell_of;
use data::model::components::commerce::PrivateBuyStore;

pub(crate) mod buy;
pub(crate) mod sell;

use buy::{STORE_TYPE_BUY, STORE_TYPE_BUY_MANAGE, send_manage_buy_window};
use sell::send_manage_sell_window;

const STORE_TYPE_SELL: u8 = 1;
const STORE_TYPE_SELL_MANAGE: u8 = 2;
const STORE_TYPE_PACKAGE_SELL: u8 = 8;

fn is_sell_store(store_type: u8) -> bool {
    store_type == STORE_TYPE_SELL || store_type == STORE_TYPE_PACKAGE_SELL
}

fn instance(object_id: i32, item_id: i32, count: i64, enchant: i32) -> ItemInstance {
    ItemInstance::detached(object_id, item_id, count, enchant)
}

fn offered(world: &World, owner: i32, s: &StoreItem) -> ItemInstance {
    let item = world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(s.object_id))
        .map_or_else(
            || instance(s.object_id, s.item_id, s.count, s.enchant),
            |live| ItemInstance {
                count: s.count,
                enchant_level: s.enchant,
                ..*live
            },
        );
    crate::game_loop::items::conditions::with_owner_visual(world, owner, item)
}

pub(crate) fn in_store_mode(world: &World, player: i32) -> bool {
    store_type(world, player) != 0
}

pub(crate) fn store_type(world: &World, owner: i32) -> u8 {
    world
        .objects
        .get_component::<data::model::Player>(&owner)
        .map_or(0, |p| p.store_type)
}

fn set_store_type(world: &mut World, owner: i32, store_type: u8) {
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&owner)
    {
        p.store_type = store_type;
    }
    if store_type == 0 {
        super::offline_trade::on_store_type_cleared(world, owner);
    }
}

/// A locked list refuses removal, so there only the count cut applies.
fn update_sell_items(world: &mut World, owner: i32) {
    let held: Vec<Option<i64>> = {
        let Some(store) = world.objects.get_component::<PrivateStore>(&owner) else {
            return;
        };
        let inv = world.objects.get_component::<Inventory>(&owner);
        store
            .items
            .iter()
            .map(|s| {
                inv.and_then(|inv| inv.by_object_id(s.object_id))
                    .map(|it| it.count)
            })
            .collect()
    };
    let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) else {
        return;
    };
    let locked = store.locked;
    let mut held = held.into_iter();
    store.items.retain_mut(|s| match held.next().flatten() {
        Some(count) if s.count >= 1 => {
            if count < s.count {
                s.count = count;
            }
            true
        }
        _ => locked,
    });
}

pub(crate) fn handle_store_action(world: &mut World, client_id: u32, option: i32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    if !matches!(option, 0..=5 | 8 | 9) {
        tracing::warn!("Incorrect private store type: {option}");
        return;
    }
    if !can_open_private_store(world, client_id, owner) {
        if in_no_store_zone(world, owner) {
            send_cannot_open_here(world, client_id);
        }
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    let current = store_type(world, owner);
    match option {
        1 | 2 | 8 if matches!(current, 1 | 2 | 8) => {
            set_store_type(world, owner, 0);
            if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
                store.items.clear();
                store.locked = false;
            }
        }
        3 | 4 if matches!(current, 3 | 4) => set_store_type(world, owner, 0),
        5 => {
            set_store_type(world, owner, 0);
            crate::game_loop::character::player_info::broadcast_user_info(world, owner);
        }
        _ => {}
    }
    if store_type(world, owner) != 0 {
        return;
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, owner) {
        crate::game_loop::character::sit_stand::stand_up(world, owner);
    }
    match option {
        1 | 2 | 8 => {
            set_store_type(world, owner, STORE_TYPE_SELL_MANAGE);
            send_manage_sell_window(world, client_id, owner, option == 8);
        }
        3 | 4 => {
            set_store_type(world, owner, STORE_TYPE_BUY_MANAGE);
            send_manage_buy_window(world, client_id);
        }
        5 => super::crafting::send_manage_list(world, client_id, owner, true),
        _ => {}
    }
}

pub(crate) fn sell_store_limit(world: &World, owner: i32) -> i32 {
    store_limit(world, owner, true)
}

pub(crate) fn buy_store_limit(world: &World, owner: i32) -> i32 {
    store_limit(world, owner, false)
}

fn store_limit(world: &World, owner: i32, sell: bool) -> i32 {
    let dwarf = crate::game_loop::helpers::player_race(world, owner)
        .is_some_and(|r| r == data::enums::Race::Dwarf);
    let cfg = &world.cfg.character;
    let (stat, base) = match (sell, dwarf) {
        (true, true) => (
            data::model::stats::Stat::TradeSell,
            cfg.max_pvtstore_sell_slots_dwarf,
        ),
        (true, false) => (
            data::model::stats::Stat::TradeSell,
            cfg.max_pvtstore_sell_slots_other,
        ),
        (false, true) => (
            data::model::stats::Stat::TradeBuy,
            cfg.max_pvtstore_buy_slots_dwarf,
        ),
        (false, false) => (
            data::model::stats::Stat::TradeBuy,
            cfg.max_pvtstore_buy_slots_other,
        ),
    };
    base + crate::game_loop::helpers::stat_value(world, owner, stat, 0.0).to_i32()
}

pub(crate) fn quit_store(world: &mut World, owner: i32) {
    set_store_type(world, owner, 0);
    crate::game_loop::character::sit_stand::stand_up(world, owner);
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
}

pub(crate) fn handle_quit(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    quit_store(world, owner);
}

fn store_request_opening(
    world: &mut World,
    client_id: u32,
    customer: i32,
    store_player: i32,
    lines: Option<usize>,
    flood_text: &str,
) -> bool {
    if lines.is_none_or(|n| n > world.cfg.character.max_item_in_packet().to_usize()) {
        send_to_client(world, client_id, sp::action_failed());
        return false;
    }
    if world
        .objects
        .get_component::<data::model::Player>(&customer)
        .is_some_and(data::model::Player::is_registered_on_event)
    {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You cannot open a private store while participating in an event.",
        );
        return false;
    }
    if !crate::game_loop::client::flood::allows_transaction(world, client_id, flood_text) {
        return false;
    }
    world
        .objects
        .has_component::<data::model::Player>(&store_player)
        && crate::game_loop::space::distance::within_3d(
            world,
            customer,
            store_player,
            crate::game_loop::combat::target::INTERACTION_DISTANCE,
        )
        && crate::game_loop::helpers::instance_of(world, customer)
            == crate::game_loop::helpers::instance_of(world, store_player)
}

fn refuse_without_transactions(world: &mut World, client_id: u32, customer: i32) -> bool {
    if crate::game_loop::helpers::allows_transaction(world, customer) {
        return false;
    }
    crate::game_loop::helpers::send_message(
        world,
        client_id,
        "Transactions are disabled for your Access Level.",
    );
    send_to_client(world, client_id, sp::action_failed());
    true
}

fn send_purchase_messages(
    world: &World,
    buyer_side: i32,
    seller_side: i32,
    item_id: i32,
    count: i64,
) {
    let buyer_name = crate::game_loop::helpers::player_name_or_empty(world, buyer_side);
    let seller_name = crate::game_loop::helpers::player_name_or_empty(world, seller_side);
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let (to_seller, to_buyer) = if stackable {
        (
            sp::system_message_with(
                sp::sm_ids::C1_PURCHASED_S3_S2_S,
                &[
                    sp::SmParam::Text(buyer_name),
                    sp::SmParam::ItemName(item_id),
                    sp::SmParam::Long(count),
                ],
            ),
            sp::system_message_with(
                sp::sm_ids::YOU_HAVE_PURCHASED_S3_S2_S_FROM_C1,
                &[
                    sp::SmParam::Text(seller_name),
                    sp::SmParam::ItemName(item_id),
                    sp::SmParam::Long(count),
                ],
            ),
        )
    } else {
        (
            sp::system_message_with(
                sp::sm_ids::C1_PURCHASED_S2,
                &[
                    sp::SmParam::Text(buyer_name),
                    sp::SmParam::ItemName(item_id),
                ],
            ),
            sp::system_message_with(
                sp::sm_ids::YOU_HAVE_PURCHASED_S2_FROM_C1,
                &[
                    sp::SmParam::Text(seller_name),
                    sp::SmParam::ItemName(item_id),
                ],
            ),
        )
    };
    crate::game_loop::helpers::send_to_player(world, seller_side, to_seller);
    crate::game_loop::helpers::send_to_player(world, buyer_side, to_buyer);
}

pub(crate) fn close_store(world: &mut World, owner: i32) {
    crate::game_loop::character::player_info::edit_shown(world, owner, |p| p.store_type = 0);
    super::offline_trade::on_store_type_cleared(world, owner);
}

/// `None` for a title over 29 characters, which is punished.
fn store_title(world: &mut World, owner: i32, body: &[u8], store: &str) -> Option<String> {
    let title = commons::network::PacketReader::new(body)
        .read_string()
        .unwrap_or_default();
    if title.chars().count() > 29 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!("Player {owner} tried to overflow private store {store} message"),
        );
        return None;
    }
    Some(title)
}

fn set_sell_title(world: &mut World, owner: i32, title: &str) {
    if let Some(store) = world.comp_or_insert::<PrivateStore>(owner) {
        title.clone_into(&mut store.title);
    }
}

/// Stored even before the first list, since the client sends the title first.
/// Echoed to the owner only.
pub(crate) fn handle_set_msg(world: &mut World, client_id: u32, body: &[u8], buy: bool) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let store = if buy { "buy" } else { "sell" };
    let Some(title) = store_title(world, owner, body, store) else {
        return;
    };
    if buy {
        if let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner) {
            store.title.clone_from(&title);
        } else {
            world.objects.add_components(
                &owner,
                PrivateBuyStore {
                    title: title.clone(),
                    ..Default::default()
                },
            );
        }
        send_to_client(world, client_id, sp::msg_buy(owner, &title));
    } else {
        set_sell_title(world, owner, &title);
        send_to_client(world, client_id, sp::msg_sell(owner, &title));
    }
}

pub(crate) fn store_msg_for_viewer(world: &World, owner: i32) -> Option<Vec<u8>> {
    use data::model::components::commerce::ManufactureStore;
    let store_type = world
        .objects
        .get_component::<data::model::Player>(&owner)?
        .store_type;
    let title = |store: Option<&PrivateStore>| store.map_or_default(|s| s.title.clone());
    match store_type {
        STORE_TYPE_SELL => Some(sp::msg_sell(
            owner,
            &title(world.objects.get_component::<PrivateStore>(&owner)),
        )),
        STORE_TYPE_PACKAGE_SELL => Some(sp::ex_private_store_whole_msg(
            owner,
            &title(world.objects.get_component::<PrivateStore>(&owner)),
        )),
        STORE_TYPE_BUY => Some(sp::msg_buy(
            owner,
            &world
                .objects
                .get_component::<PrivateBuyStore>(&owner)
                .map_or_default(|s| s.title.clone()),
        )),
        crate::game_loop::commerce::crafting::STORE_TYPE_MANUFACTURE => Some(sp::recipe_shop_msg(
            owner,
            &world
                .objects
                .get_component::<ManufactureStore>(&owner)
                .map_or_default(|s| s.title.clone()),
        )),
        _ => None,
    }
}

pub(crate) fn handle_set_whole_msg(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let Some(title) = store_title(world, owner, body, "whole") else {
        return;
    };
    set_sell_title(world, owner, &title);
    send_to_client(
        world,
        client_id,
        sp::ex_private_store_whole_msg(owner, &title),
    );
}

/// The spacing rule counts NPCs and seated players only, so shops keep apart
/// but passers-by do not block.
pub(crate) fn can_open_private_store(world: &World, client_id: u32, owner: i32) -> bool {
    if super::sell_buffs::is_selling(world, owner) {
        return false;
    }
    let cfg = &world.cfg.custom_misc;
    if cfg.shop_min_range_from_npc > 0 || cfg.shop_min_range_from_player > 0 {
        if maybe_position(world, owner).is_none() {
            return false;
        }
        let owner_instance = crate::game_loop::helpers::instance_of(world, owner);
        let too_close = |other: i32, min_distance: i32| {
            if min_distance <= 0 {
                return false;
            }
            crate::game_loop::helpers::instance_of(world, other) == owner_instance
                && crate::game_loop::space::distance::within_3d_collision(
                    world,
                    owner,
                    other,
                    f64::from(min_distance),
                )
        };
        let Some(region) = region_cell_of(world, owner) else {
            return false;
        };
        let nearby_npcs = world.npcs_visible_from(region);
        for npc in nearby_npcs {
            if too_close(npc, cfg.shop_min_range_from_npc) {
                send_cannot_open_here(world, client_id);
                return false;
            }
        }
        for cs in world.clients.values() {
            let crate::game_loop::session::ClientSession::InGame(s) = cs else {
                continue;
            };
            let other = s.player_object_id();
            let seated = world
                .objects
                .get_component::<data::model::Player>(&other)
                .is_some_and(|p| p.sitting);
            if other != owner && seated && too_close(other, cfg.shop_min_range_from_player) {
                send_cannot_open_here(world, client_id);
                return false;
            }
        }
    }
    !in_no_store_zone(world, owner)
        && !is_alike_dead(world, owner)
        && !world
            .objects
            .get_component::<data::model::Player>(&owner)
            .is_some_and(data::model::Player::is_mounted)
        && !world.olympiad.in_mode.contains(&owner)
        && !world
            .objects
            .has_component::<data::model::components::combat::Casting>(&owner)
}

/// Under `PeaceZoneMode = 1` a siege participant may open a shop even in a
/// peace zone with `allowStore = false`.
pub(crate) fn in_no_store_zone(world: &World, owner: i32) -> bool {
    use data::zone_data::ZoneKind;
    maybe_position(world, owner).is_some_and(|pos| {
        let zones = &world.data.zone_data;
        let peace_exempt = world.cfg.general.peace_zone_mode == 1
            && crate::game_loop::combat::pvp::has_siege_state(world, owner);
        zones.zones_at(pos.x, pos.y, pos.z).any(|zn| {
            zn.kind == ZoneKind::NoStore
                || (zn.kind == ZoneKind::Peace && zn.rules.no_store && !peace_exempt)
        }) || (world.cfg.general.jail_disable_transaction
            && zones.in_jail_zone(pos.x, pos.y, pos.z))
    })
}

fn send_cannot_open_here(world: &World, client_id: u32) {
    send_to_client(
        world,
        client_id,
        sp::system_message_with(sp::sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE, &[]),
    );
}
