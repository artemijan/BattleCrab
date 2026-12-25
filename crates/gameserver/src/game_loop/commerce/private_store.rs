//! Private sell and buy stores: a player opens a manage window, sets a list of
//! items+prices, and sits with a titled store; other players click the owner to
//! see the store and trade with it. Items stay in the owner's inventory until
//! sold.
//!
//! Three of Java's `PrivateStoreType`s live here — `SELL` (1), `BUY` (3) and
//! **`PACKAGE_SELL` (8)**, the `/packagesale` store whose whole list is one lot:
//! the client must buy every line at once, the window carries a "packaged" flag,
//! and its title rides `ExPrivateStoreSetWholeMsg` instead of
//! `PrivateStoreMsgSell`. Manufacture (workshop) stores belong to `crafting`.

use crate::game_loop::helpers::player_of;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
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
/// Java `PrivateStoreType.SELL_MANAGE`: the sell manage window is open.
const STORE_TYPE_SELL_MANAGE: u8 = 2;
/// Java `PrivateStoreType.PACKAGE_SELL` — the whole list sells as one lot.
const STORE_TYPE_PACKAGE_SELL: u8 = 8;

/// Either kind of sell store (the buyer-facing paths accept both, like Java's
/// `RequestPrivateStoreBuy`).
fn is_sell_store(store_type: u8) -> bool {
    store_type == STORE_TYPE_SELL || store_type == STORE_TYPE_PACKAGE_SELL
}

fn instance(object_id: i32, item_id: i32, count: i64, enchant: i32) -> ItemInstance {
    ItemInstance::detached(object_id, item_id, count, enchant)
}

/// A sell row as Java's `TradeItem(Item)` shows it: the seller's instance,
/// attributes and all, at the row's count.
/// The store line's `TradeItem`: the live item at the listed count and
/// enchant, carrying the visual id the owner answers.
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

/// Java `Player.isInStoreMode()`: a private store (sell, buy, package sell or
/// manufacture) is open.
pub(crate) fn in_store_mode(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_some_and(|p| p.store_type != 0)
}

fn store_type(world: &World, owner: i32) -> u8 {
    world
        .objects
        .get_component::<data::model::Player>(&owner)
        .map_or(0, |p| p.store_type)
}

/// Java `Player.setPrivateStoreType`: clearing it also ends an unattended
/// shop under `OfflineDisconnectFinished`.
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

fn is_alike_dead(world: &World, owner: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&owner)
        .is_none_or(|v| v.dead)
}

/// Java `TradeList.updateItems()` on the sell list: a line whose item left the
/// owner's inventory (or whose count fell under 1) is dropped, and a line
/// counting more than the item now holds is cut down to it. `removeItem`
/// refuses on a locked list, so there only the cut applies.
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

/// The `PrivateStore` user action (`PrivateStoreType.findById(optionId)`):
/// a store of the same kind closes (a sell list is cleared), the owner
/// stands, and the matching manage window opens.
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

/// `Player.getPrivateSellStoreLimit()`: `MaxPvtStoreSellSlots*` plus the
/// `TRADE_SELL` stat (Expand Trade).
pub(crate) fn sell_store_limit(world: &World, owner: i32) -> i32 {
    store_limit(world, owner, true)
}

/// `Player.getPrivateBuyStoreLimit()`: `MaxPvtStoreBuySlots*` plus the
/// `TRADE_BUY` stat.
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
    let bonus = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&owner)
        .map_or(0, |m| {
            data::model::stat_finalize::finalize(m, stat, 0.0) as i32
        });
    base + bonus
}

/// Java's store close (`RequestPrivateStoreQuitSell` / `QuitBuy`, a hit
/// taken in store mode): no store type, stand up, `broadcastUserInfo`. The
/// lists stay, as Java's `TradeList`s do.
pub(crate) fn quit_store(world: &mut World, owner: i32) {
    set_store_type(world, owner, 0);
    crate::game_loop::character::sit_stand::stand_up(world, owner);
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
}

/// `RequestPrivateStoreQuitSell` (0x96).
pub(crate) fn handle_quit(world: &mut World, client_id: u32) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    quit_store(world, owner);
}

/// The opening `RequestPrivateStoreBuy` and `RequestPrivateStoreSell` share:
/// the malformed list, the event registration, the flood message, then the
/// store owner in `INTERACTION_DISTANCE` and the same instance. `None` means
/// refused.
fn store_request_opening(
    world: &mut World,
    client_id: u32,
    customer: i32,
    store_player: i32,
    lines: Option<usize>,
    flood_text: &str,
) -> bool {
    if lines.is_none_or(|n| n > world.cfg.character.max_item_in_packet().max(0) as usize) {
        send_to_client(world, client_id, sp::action_failed());
        return false;
    }
    if world
        .objects
        .get_component::<data::model::Player>(&customer)
        .is_some_and(|p| p.is_registered_on_event())
    {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You cannot open a private store while participating in an event.",
        );
        return false;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::Transaction,
    ) {
        crate::game_loop::helpers::send_message(world, client_id, flood_text);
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

/// The access-level refusal both store requests end their checks with.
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

/// The store-purchase messages (`TradeList.privateStoreBuy` /
/// `privateStoreSell`): "C1 purchased" to `seller_side`, "You have purchased
/// from C1" to `buyer_side`, with the count for a stackable item.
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

/// What both store requests do once a store's list is empty: Java
/// `setPrivateStoreType(NONE)` (which also ends an unattended shop under
/// `OfflineDisconnectFinished`) and `broadcastUserInfo`.
fn store_sold_out(world: &mut World, owner: i32) {
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&owner)
    {
        p.store_type = 0;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    super::offline_trade::on_store_type_cleared(world, owner);
}

// --- helpers ---

/// `SetPrivateStoreMsgBuy` (0x9D) / `SetPrivateStoreMsgSell` (0x97): name the
/// store. Java's `TradeList.setTitle` always stores — the client sends the
/// title before the first list of a session — and `PrivateStoreMsgSell`/`Buy`
/// is echoed to the owner only (bystanders get it when the store opens).
pub(crate) fn handle_set_msg(world: &mut World, client_id: u32, body: &[u8], buy: bool) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let title = commons::network::PacketReader::new(body)
        .read_string()
        .unwrap_or_default();
    // Java `MAX_MSG_LENGTH = 29` — an over-long title punishes.
    if title.chars().count() > 29 {
        let store = if buy { "buy" } else { "sell" };
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!("Player {owner} tried to overflow private store {store} message"),
        );
        return;
    }
    if buy {
        if let Some(store) = world.objects.get_component_mut::<PrivateBuyStore>(&owner) {
            store.title = title.clone();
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
        if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
            store.title = title.clone();
        } else {
            world.objects.add_components(
                &owner,
                PrivateStore {
                    title: title.clone(),
                    ..Default::default()
                },
            );
        }
        send_to_client(world, client_id, sp::msg_sell(owner, &title));
    }
}

/// `Player.sendInfo`'s store half: the title of `owner`'s open store, as the
/// packet a player who has just come into view gets after its `CharInfo`
/// (`PrivateStoreMsgSell`, `ExPrivateStoreSetWholeMsg`, `PrivateStoreMsgBuy`
/// or `RecipeShopMsg` by store type). `None` without an open store.
pub(crate) fn store_msg_for_viewer(world: &World, owner: i32) -> Option<Vec<u8>> {
    use data::model::components::commerce::ManufactureStore;
    let store_type = world
        .objects
        .get_component::<data::model::Player>(&owner)?
        .store_type;
    let title = |store: Option<&PrivateStore>| store.map(|s| s.title.clone()).unwrap_or_default();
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
                .map(|s| s.title.clone())
                .unwrap_or_default(),
        )),
        crate::game_loop::commerce::crafting::STORE_TYPE_MANUFACTURE => Some(sp::recipe_shop_msg(
            owner,
            &world
                .objects
                .get_component::<ManufactureStore>(&owner)
                .map(|s| s.title.clone())
                .unwrap_or_default(),
        )),
        _ => None,
    }
}

/// `SetPrivateStoreWholeMsg` (ex 0x47): the **package** store's title. Java
/// stores it on the sell list and echoes `ExPrivateStoreSetWholeMsg` to the
/// owner only (the broadcast to bystanders happens when the store opens).
pub(crate) fn handle_set_whole_msg(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner) = player_of(world, client_id) else {
        return;
    };
    let title = commons::network::PacketReader::new(body)
        .read_string()
        .unwrap_or_default();
    // Java's `MAX_MSG_LENGTH` overflow check punishes.
    if title.chars().count() > 29 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!("Player {owner} tried to overflow private store whole message"),
        );
        return;
    }
    if let Some(store) = world.objects.get_component_mut::<PrivateStore>(&owner) {
        store.title = title.clone();
    } else {
        world.objects.add_components(
            &owner,
            PrivateStore {
                title: title.clone(),
                ..Default::default()
            },
        );
    }
    send_to_client(
        world,
        client_id,
        sp::ex_private_store_whole_msg(owner, &title),
    );
}

/// `Player.getPrivateBuyStoreLimit()` — 5 lines for a Dwarf, 4 for everyone
/// else on this dist.
/// Java `Player.canOpenPrivateStore` — the shared gate on every
/// `tryOpenPrivateXStore`. Its first half is the `Custom/PrivateStoreRange.ini`
/// spacing rule: nothing within 1000 units may have a **minimum shop distance**
/// that the owner is standing inside. Java gets that number from
/// `getMinShopDistance()`, which is `ShopMinRangeFromNpc` for any NPC and
/// `ShopMinRangeFromPlayer` for a player **only while seated** — i.e. one who
/// already has a store up — so the rule spaces shops apart rather than blocking
/// on any passer-by.
///
/// The second half is the state check, `isInsideZone(NO_STORE)` included: 18
/// zones on this dist forbid a shop outright. The callers answer that leg
/// with its own message before the `ActionFailed`.
pub(crate) fn can_open_private_store(world: &World, client_id: u32, owner: i32) -> bool {
    // Java `!_isSellingBuffs` — a buff shop and an ordinary store are mutually
    // exclusive, and both ride the same `PACKAGE_SELL` store type.
    if super::sell_buffs::is_selling(world, owner) {
        return false;
    }
    let cfg = &world.cfg.custom_misc;
    if cfg.shop_min_range_from_npc > 0 || cfg.shop_min_range_from_player > 0 {
        if maybe_position(world, owner).is_none() {
            return false;
        }
        // `LocationUtil.checkIfInRange(minShopDistance, this, creature,
        // true)`: the same instance, and the 3D distance within the range
        // widened by both collision radii.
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
        // Java sweeps `getVisibleObjectsInRange(this, Creature.class, 1000)`;
        // the port's equivalent neighbourhood is the 3×3×3 region block, the same
        // sweep the NPC AI uses for its own range queries.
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
            // `Player.getMinShopDistance()` is non-zero only while seated.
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
    // `isInsideZone(ZoneId.NO_STORE)`: the callers send its message.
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

/// Java `isInsideZone(ZoneId.NO_STORE)` for a player, by position — a
/// `JailZone` hands it out too while `JailDisableTransaction` is on. A
/// `PeaceZone` with `allowStore = false` (the six Seven Signs peace zones)
/// gives it in `onEnter`, which under `PeaceZoneMode = 1` returns first for
/// a siege participant: they may open a shop there.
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
