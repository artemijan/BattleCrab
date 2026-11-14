//! Player-to-player trade (Java `TradeList`): request → answer → each side adds
//! items and presses OK → when both confirm, the items swap. One active trade
//! per player; items stay in the owner's inventory until the swap.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_of, send_to_player as send};
use crate::model::components::commerce::{PendingTrade, StoreItem, Trade};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::network::client_packets as cp;
use crate::network::server_packets as sp;
use crate::world::World;
use commons::network::PacketReader;

fn busy(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Trade>(&oid)
        || world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .map(|p| p.store_type)
            .unwrap_or(0)
            != 0
}

/// `TradeRequest` (0x1A): ask the targeted player to trade.
pub(crate) fn handle_request(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(from) = player_of(world, client_id) else {
        return;
    };
    let Some(target) = PacketReader::new(body).read_i32() else {
        return;
    };
    if !crate::game_loop::helpers::allow_transaction(world, from) {
        crate::game_loop::helpers::send_message_to_player(
            world,
            from,
            "Transactions are disabled for your current Access Level.",
        );
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if target != from && trade_fake_player(world, from, target) {
        return;
    }
    if target == from
        || !world.objects.has_component::<crate::model::Player>(&target)
        || busy(world, target)
        || busy(world, from)
    {
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    if crate::game_loop::olympiad::in_match(world, target)
        || crate::game_loop::olympiad::in_match(world, from)
    {
        crate::game_loop::helpers::send_message_to_player(
            world,
            from,
            "A user currently participating in the Olympiad cannot accept or request a trade.",
        );
        return;
    }
    // Java `TradeRequest`: a `BOT_PENALTY` buff whose `BlockAction` list holds
    // `TRADE_ACTION_BLOCK_ID` refuses the trade outright — the bot-report
    // punishment at 100/125 reports.
    if crate::game_loop::moderation::bot_report::is_action_blocked(
        world,
        from,
        crate::game_loop::moderation::bot_report::TRADE_ACTION_BLOCK_ID,
    ) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            from,
            sp::sm_ids::REPORTED_SO_YOUR_ACTIONS_ARE_RESTRICTED,
            &[],
        );
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // `//tradeoff`: the partner refuses all trades (Java `getTradeRefusal`).
    if world
        .objects
        .get_component::<crate::model::Player>(&target)
        .is_some_and(|p| p.trade_refusal)
    {
        crate::game_loop::helpers::send_message_to_player(
            world,
            from,
            "That person is in trade refusal mode.",
        );
        return;
    }
    // Java `TradeRequest`: `BlockList.isBlocked(partner, player)`, right after
    // the trade-refusal check and before the 150-unit range test.
    if crate::game_loop::social::chat::block_list::is_blocked(world, target, from) {
        let partner_name = player_name_or_empty(world, target);
        send(
            world,
            from,
            sp::system_message_with(
                sp::sm_ids::C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST,
                &[sp::SmParam::Text(partner_name)],
            ),
        );
        return;
    }
    world.objects.add_components(&target, PendingTrade { from });
    let level = crate::game_loop::helpers::level_of(world, from).unwrap_or(0);
    send(world, target, sp::send_trade_request(from, level));
}

/// `TradeRequest`'s fake player branch: a talkable fake player within 150 is
/// asked, and turns it down 10 s later. `false` when `target` is no talkable
/// fake player.
fn trade_fake_player(world: &mut World, from: i32, target: i32) -> bool {
    use crate::game_loop::npc::fake_player;
    let Some(target_name) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&target)
        .and_then(|n| n.template(world))
        .map(|t| t.name.clone())
    else {
        return false;
    };
    let Some(name) = fake_player::talkable_name(world, &target_name) else {
        return false;
    };
    if !fake_player::named_npc_in_range(world, from, &name, 150) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            from,
            sp::sm_ids::YOUR_TARGET_IS_OUT_OF_RANGE,
            &[],
        );
        return true;
    }
    if fake_player::is_processing_request(world, from) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            from,
            sp::sm_ids::YOU_ARE_ALREADY_TRADING_WITH_SOMEONE,
            &[],
        );
    } else {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            from,
            sp::sm_ids::YOU_HAVE_REQUESTED_A_TRADE_WITH_C1,
            &[sp::SmParam::Text(name.clone())],
        );
        fake_player::block_request_and_deny(
            world,
            from,
            crate::model::components::social::FakePlayerRequest::Trade { name },
        );
    }
    true
}

/// `AnswerTradeRequest` (0x55): accept (1) or decline the pending request.
pub(crate) fn handle_answer(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    let response = PacketReader::new(body).read_i32().unwrap_or(0);
    if !crate::game_loop::helpers::allow_transaction(world, me) {
        crate::game_loop::helpers::send_sm_and_action_failed(
            world,
            client_id,
            sp::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    let requester = world
        .objects
        .get_component::<PendingTrade>(&me)
        .map(|p| p.from);
    world.objects.remove_component::<PendingTrade>(&me);
    let Some(requester) = requester else { return };
    if response != 1
        || busy(world, me)
        || busy(world, requester)
        || !world
            .objects
            .has_component::<crate::model::Player>(&requester)
    {
        return;
    }
    // Open the trade on both sides.
    world.objects.add_components(
        &me,
        Trade {
            partner: requester,
            items: Vec::new(),
            confirmed: false,
        },
    );
    world.objects.add_components(
        &requester,
        Trade {
            partner: me,
            items: Vec::new(),
            confirmed: false,
        },
    );
    open_window(world, me, requester);
    open_window(world, requester, me);
}

/// The `TradeStart` relation mask (Java's constructor): 0x01 friend, 0x02 same
/// clan, 0x04 mentor or mentee (never set: Essence forms no mentoring contract,
/// see `social::mentoring`), 0x08 same alliance,
/// and [`sp::TRADE_MASK_GM`] for a GM partner, whose level is then hidden.
fn trade_mask(world: &World, viewer: i32, partner: i32) -> u8 {
    let player = |oid| world.objects.get_component::<crate::model::Player>(&oid);
    let (Some(me), Some(them)) = (player(viewer), player(partner)) else {
        return 0;
    };
    let mut mask = 0;
    if world
        .objects
        .get_component::<crate::model::components::social::Friends>(&viewer)
        .is_some_and(|f| f.0.iter().any(|f| f.char_id == partner))
    {
        mask |= 0x01;
    }
    if me.clan_id > 0 && me.clan_id == them.clan_id {
        mask |= 0x02;
    }
    if me.ally_id > 0 && me.ally_id == them.ally_id {
        mask |= 0x08;
    }
    if crate::game_loop::helpers::is_gm(world, partner) {
        mask |= sp::TRADE_MASK_GM;
    }
    mask
}

/// Send a player their `TradeStart` (their own tradeable items + the partner).
fn open_window(world: &World, viewer: i32, partner: i32) {
    let level = world
        .objects
        .get_component::<crate::model::Player>(&partner)
        .map(|p| p.level as u8)
        .unwrap_or(1);
    let mask = trade_mask(world, viewer, partner);
    // `TradeStart` reads `getAvailableItems(true, isGM() &&
    // GM_TRADE_RESTRICTED_ITEMS, false)`. Named for what it decides,
    // because `handle_add_item` below has its own differently-shaped exemption
    // on the same config key and one shared name would hide that.
    let lists_bound_items = world.cfg.general.gm_trade_restricted_items
        && world
            .objects
            .get_component::<crate::model::Player>(&viewer)
            .is_some_and(|p| p.is_gm(&world.data));
    let items: Vec<(
        ItemInstance,
        &crate::data::item_data::template::ItemTemplate,
    )> = world
        .objects
        .get_component::<Inventory>(&viewer)
        .map(|inv| {
            inv.unequipped_with_templates(&world.data.item_data)
                // Java `TradeList.addItem` refuses untradable items, so the
                // window never lists them either — unless the viewer is exempt,
                // in which case Java lists them and `addItem` still decides.
                // `getAvailableItems` drops what the inventory block pins,
                // exempt viewer or not.
                .filter(|(it, t)| {
                    (lists_bound_items
                        || (!t.is_quest_item
                            && t.is_tradable()
                            && !it.transmog_locked(t, world.cfg.transmog.enabled)))
                        && inv.can_manipulate_with_item_id(it.item_id)
                })
                .map(|(it, t)| (*it, t))
                .collect()
        })
        .unwrap_or_default();
    for send_type in [1, 2] {
        send(
            world,
            viewer,
            sp::trade_start(send_type, partner, mask, level, &items),
        );
    }
}

/// `AddTradeItem` (0x1B): offer an item into the trade (resets both confirms).
pub(crate) fn handle_add_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::AddTradeItem::read(body) else {
        return;
    };
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    let Some(partner) = world.objects.get_component::<Trade>(&me).map(|t| t.partner) else {
        return;
    };
    if !crate::game_loop::helpers::allow_transaction(world, me) {
        crate::game_loop::helpers::send_message_to_player(
            world,
            me,
            "Transactions are disabled for your Access Level.",
        );
        cancel_active_trade(world, me);
        return;
    }
    // `validateItemManipulation`'s `isProcessingItem` leg.
    if crate::game_loop::helpers::is_processing_item(world, me, pkt.object_id) {
        crate::game_loop::helpers::send_sm_and_action_failed(
            world,
            client_id,
            sp::sm_ids::NOTHING_HAPPENED,
            &[],
        );
        return;
    }
    // Validate the instance: in inventory, not equipped/quest, count in range,
    // and not the full amount already offered.
    let Some((item_id, held, enchant, transmog_id, blessed)) = world
        .objects
        .get_component::<Inventory>(&me)
        .and_then(|inv| {
            (inv.paperdoll_slot_of(pkt.object_id).is_none())
                .then(|| {
                    inv.by_object_id(pkt.object_id).map(|it| {
                        (
                            it.item_id,
                            it.count,
                            it.enchant_level,
                            it.transmog_id,
                            it.blessed,
                        )
                    })
                })
                .flatten()
        })
    else {
        return;
    };
    // Java `TradeList.addItem`: `!(item.isTradeable() || (isGM() &&
    // GM_TRADE_RESTRICTED_ITEMS)) || item.isQuestItem()`.
    //
    // Two things this site does **not** share with the `TradeStart` list that
    // fills the window: it reads plain `isGM()` rather than an override, and
    // the exemption covers only the tradeable half — `isQuestItem()` sits
    // outside the parenthesis, so a quest item is refused even to an exempt
    // GM. Hence a separate name: the window may list an item this refuses.
    let may_offer_untradeable =
        world.cfg.general.gm_trade_restricted_items && crate::game_loop::helpers::is_gm(world, me);
    if world.data.item_data.get(item_id).is_some_and(|t| {
        let tradeable =
            t.is_tradable() && !(world.cfg.transmog.enabled && t.is_equipable() && transmog_id > 0);
        t.is_quest_item || (!tradeable && !may_offer_untradeable)
    }) {
        crate::game_loop::helpers::send_sm_and_action_failed(
            world,
            client_id,
            sp::sm_ids::THIS_ITEM_CANNOT_BE_TRADED_OR_SOLD,
            &[],
        );
        return;
    }
    // The rest of `TradeList.addItem`: the count must be one the bag holds, a
    // non-stackable goes in one at a time, and an item already offered cannot
    // be offered again. Each refusal is silent.
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let already_offered = world
        .objects
        .get_component::<Trade>(&me)
        .is_some_and(|t| t.items.iter().any(|s| s.object_id == pkt.object_id));
    // `canManipulateWithItemId` sits between the tradeable test and the
    // count test in Java; every refusal after the tradeable one is silent, so
    // where it lands among them changes nothing.
    if !crate::game_loop::character::inventory::can_manipulate(world, me, item_id)
        || pkt.count <= 0
        || pkt.count > held
        || (!stackable && pkt.count > 1)
        || already_offered
    {
        return;
    }
    // Adding invalidates any prior confirmation on both sides (Java).
    reset_confirms(world, me, partner);
    if let Some(t) = world.objects.get_component_mut::<Trade>(&me) {
        t.items.push(StoreItem {
            object_id: pkt.object_id,
            item_id,
            count: pkt.count,
            price: 0,
            enchant,
        });
    }
    if let Some(t) = world.data.item_data.get(item_id) {
        // `TradeItem` copies the item's blessed state into the window.
        let inst = ItemInstance {
            blessed,
            ..ItemInstance::detached(pkt.object_id, item_id, pkt.count, enchant)
        };
        for send_type in [1, 2] {
            send(world, me, sp::trade_add(send_type, true, &inst, t));
        }
        for send_type in [1, 2] {
            send(
                world,
                me,
                sp::trade_update(send_type, &inst, t, held - pkt.count),
            );
        }
        for send_type in [1, 2] {
            send(world, partner, sp::trade_add(send_type, false, &inst, t));
        }
    }
}

/// `TradeDone` (0x1C): confirm (1) or cancel (0). Both confirms → the swap.
pub(crate) fn handle_done(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    let response = PacketReader::new(body).read_i32().unwrap_or(0);
    let Some(partner) = world.objects.get_component::<Trade>(&me).map(|t| t.partner) else {
        return;
    };
    if response != 1 {
        cancel(world, me, partner);
        return;
    }
    if !crate::game_loop::helpers::allow_transaction(world, me) {
        cancel_active_trade(world, me);
        crate::game_loop::helpers::send_sm_to_player(
            world,
            me,
            sp::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    if let Some(t) = world.objects.get_component_mut::<Trade>(&me) {
        t.confirmed = true;
    }
    send(world, me, sp::trade_press_ok(true));
    send(world, partner, sp::trade_press_ok(false));
    let both = world
        .objects
        .get_component::<Trade>(&me)
        .is_some_and(|t| t.confirmed)
        && world
            .objects
            .get_component::<Trade>(&partner)
            .is_some_and(|t| t.confirmed);
    if both {
        execute(world, me, partner);
    }
}

fn reset_confirms(world: &mut World, a: i32, b: i32) {
    for oid in [a, b] {
        if let Some(t) = world.objects.get_component_mut::<Trade>(&oid) {
            t.confirmed = false;
        }
    }
}

/// `Player.cancelActiveTrade`: close the trade `me` has open, if any.
pub(crate) fn cancel_active_trade(world: &mut World, me: i32) {
    if let Some(partner) = world.objects.get_component::<Trade>(&me).map(|t| t.partner) {
        cancel(world, me, partner);
    }
}

fn cancel(world: &mut World, me: i32, partner: i32) {
    for oid in [me, partner] {
        world.objects.remove_component::<Trade>(&oid);
        send(world, oid, sp::trade_done(false));
    }
}

/// Swap both sides' offered items, then close the trade.
fn execute(world: &mut World, a: i32, b: i32) {
    transfer_side(world, a, b);
    transfer_side(world, b, a);
    for oid in [a, b] {
        world.objects.remove_component::<Trade>(&oid);
        send(world, oid, sp::trade_done(true));
        inventory::send_inventory_item_list(world, oid);
    }
}

/// Move `from`'s offered items to `to`.
fn transfer_side(world: &mut World, from: i32, to: i32) {
    let offered = world
        .objects
        .get_component::<Trade>(&from)
        .map(|t| t.items.clone())
        .unwrap_or_default();
    for line in offered {
        // Clamp to what's actually still held.
        let held = world
            .objects
            .get_component::<Inventory>(&from)
            .and_then(|inv| inv.by_object_id(line.object_id).map(|it| it.count))
            .unwrap_or(0);
        let n = line.count.min(held);
        if n <= 0 {
            continue;
        }
        let taken = world
            .objects
            .get_component_mut::<Inventory>(&from)
            .and_then(|inv| inv.remove_by_object_id(line.object_id, n));
        inventory::give_transferred_item(world, to, taken.as_ref(), line.item_id, n, line.enchant);
    }
}
