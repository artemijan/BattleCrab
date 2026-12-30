//! Player-to-player trade: Java `TradeRequest` → `AnswerTradeRequest` → each
//! side `AddTradeItem`s and presses OK (`TradeDone`) → `TradeList.confirm`
//! swaps the items once both have. The request itself rides Java's
//! transaction-request state (`character::requests`); items stay in the
//! owner's inventory until the swap.

use crate::game_loop::character::inventory;
use crate::game_loop::character::requests;
use crate::game_loop::helpers::{self, player_name_or_empty, player_of, send_to_player as send};
use crate::game_loop::world::World;
use commons::network::PacketReader;
use data::model::components::commerce::{StoreItem, Trade};
use data::model::components::social::TransactionKind;
use data::model::inventory::{Inventory, ItemInstance};
use network::client_packets as cp;
use network::server_packets::{self as sp, SmParam, sm_ids};

/// The reach `TradeRequest` and `TradeDone` allow between the two players.
const TRADE_RANGE: f64 = 150.0;

fn player(world: &World, oid: i32) -> Option<&data::model::Player> {
    world.objects.get_component::<data::model::Player>(&oid)
}

fn send_sm(world: &World, oid: i32, id: i16, params: &[SmParam]) {
    send(world, oid, sp::system_message_with(id, params));
}

/// The partner of `oid`'s open trade.
fn trade_partner(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Trade>(&oid)
        .map(|t| t.partner)
}

/// Whether `partner`'s open trade is the one with `me`.
fn trades_with(world: &World, partner: i32, me: i32) -> bool {
    trade_partner(world, partner) == Some(me)
}

fn within_trade_range(world: &World, a: i32, b: i32) -> bool {
    crate::game_loop::space::distance::within_3d(world, a, b, TRADE_RANGE)
}

/// `TradeRequest` (0x1A): ask the targeted player to trade.
pub(crate) fn handle_request(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    let Some(target) = PacketReader::new(body).read_i32() else {
        return;
    };
    if !helpers::allows_transaction(world, me) {
        helpers::send_message(
            world,
            client_id,
            "Transactions are disabled for your current Access Level.",
        );
        helpers::send_to_client(world, client_id, sp::action_failed());
        return;
    }
    use crate::game_loop::moderation::bot_report::{TRADE_ACTION_BLOCK_ID, is_action_blocked};
    if is_action_blocked(world, me, TRADE_ACTION_BLOCK_ID) {
        send_sm(
            world,
            me,
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            &[],
        );
        helpers::send_to_client(world, client_id, sp::action_failed());
        return;
    }
    // No target, one outside the surrounding regions or in another instance:
    // ignored without a message.
    let cell = |oid| crate::game_loop::space::position::region_cell_of(world, oid);
    let surrounding = matches!((cell(me), cell(target)), (Some(a), Some(b)) if data::model::region::regions_adjacent(a, b));
    if !surrounding || helpers::instance_of(world, me) != helpers::instance_of(world, target) {
        return;
    }
    if target == me {
        send_sm(world, me, sm_ids::THAT_IS_AN_INCORRECT_TARGET, &[]);
        return;
    }
    // `FakePlayerData.isTalkable(target.getName())`: a talkable fake player
    // within 150 is asked, and refuses ten seconds later.
    if let Some(name) = crate::game_loop::npc::fake_player::object_name(world, target)
        .and_then(|n| crate::game_loop::npc::fake_player::talkable_name(world, &n))
    {
        use crate::game_loop::npc::fake_player;
        if !fake_player::npc_named_in_range(world, me, &name, TRADE_RANGE) {
            send_sm(world, me, sm_ids::YOUR_TARGET_IS_OUT_OF_RANGE, &[]);
            return;
        }
        if requests::is_processing_request(world, me) {
            send_sm(world, me, sm_ids::YOU_ARE_ALREADY_TRADING_WITH_SOMEONE, &[]);
        } else {
            send_sm(
                world,
                me,
                sm_ids::YOU_HAVE_REQUESTED_A_TRADE_WITH_C1,
                &[SmParam::Text(name.clone())],
            );
            fake_player::schedule_deny(world, me, fake_player::DenyKind::Trade, &name);
        }
        return;
    }
    if player(world, target).is_none() {
        send_sm(world, me, sm_ids::INVALID_TARGET, &[]);
        return;
    }
    let partner = target;
    if world.olympiad.is_in_mode(partner) || world.olympiad.is_in_mode(me) {
        helpers::send_message(
            world,
            client_id,
            "A user currently participating in the Olympiad cannot accept or request a trade.",
        );
        return;
    }
    let partner_name = player_name_or_empty(world, partner);
    if is_action_blocked(world, partner, TRADE_ACTION_BLOCK_ID) {
        send_sm(
            world,
            me,
            sm_ids::C1_HAS_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_IS_CURRENTLY_BEING_INVESTIGATED,
            &[SmParam::Text(partner_name)],
        );
        helpers::send_to_client(world, client_id, sp::action_failed());
        return;
    }
    let karma_trades = world.cfg.character.alt_karma_player_can_trade;
    let reputation = |oid| player(world, oid).map_or(0, |p| p.reputation);
    if !karma_trades && reputation(me) < 0 {
        helpers::send_message(
            world,
            client_id,
            "You cannot trade while you are in a chaotic state.",
        );
        return;
    }
    if !karma_trades && reputation(partner) < 0 {
        helpers::send_message(
            world,
            client_id,
            "You cannot request a trade while your target is in a chaotic state.",
        );
        return;
    }
    let jailed = |oid| player(world, oid).is_some_and(|p| p.jailed);
    if world.cfg.general.jail_disable_transaction && (jailed(me) || jailed(partner)) {
        helpers::send_message(
            world,
            client_id,
            "You cannot trade while you are in in Jail.",
        );
        return;
    }
    let in_store = |oid| player(world, oid).is_some_and(|p| p.store_type != 0);
    if in_store(me) || in_store(partner) {
        send_sm(
            world,
            me,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
            &[],
        );
        return;
    }
    if requests::is_processing_transaction(world, me) {
        send_sm(world, me, sm_ids::YOU_ARE_ALREADY_TRADING_WITH_SOMEONE, &[]);
        return;
    }
    if requests::is_processing_request(world, partner)
        || requests::is_processing_transaction(world, partner)
    {
        send_sm(
            world,
            me,
            sm_ids::C1_IS_ALREADY_TRADING_WITH_ANOTHER_PERSON_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(partner_name)],
        );
        return;
    }
    if player(world, partner).is_some_and(|p| p.trade_refusal) {
        helpers::send_message(world, client_id, "That person is in trade refusal mode.");
        return;
    }
    if crate::game_loop::social::chat::block_list::is_blocked(world, partner, me) {
        send_sm(
            world,
            me,
            sm_ids::C1_HAS_PLACED_YOU_ON_HIS_HER_IGNORE_LIST,
            &[SmParam::Text(partner_name)],
        );
        return;
    }
    if !within_trade_range(world, me, partner) {
        send_sm(world, me, sm_ids::YOUR_TARGET_IS_OUT_OF_RANGE, &[]);
        return;
    }
    requests::on_transaction_request(world, me, partner, TransactionKind::Trade);
    send(world, partner, sp::send_trade_request(me));
    send_sm(
        world,
        me,
        sm_ids::YOU_HAVE_REQUESTED_A_TRADE_WITH_C1,
        &[SmParam::Text(partner_name)],
    );
}

/// `AnswerTradeRequest` (0x55): accept (1) or decline the pending request.
pub(crate) fn handle_answer(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    let response = PacketReader::new(body).read_i32().unwrap_or(0);
    if !helpers::allows_transaction(world, me) {
        send_sm(world, me, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT, &[]);
        helpers::send_to_client(world, client_id, sp::action_failed());
        return;
    }
    let Some(partner) = requests::requester_for(world, me, TransactionKind::Trade) else {
        // Trade partner not found, cancel trade. Java bug, fixed: a pending
        // request of another kind was answered as a trade; while one waits,
        // an open trade window stays open.
        if requests::active_requester(world, me).is_none() || trade_partner(world, me).is_none() {
            send(world, me, sp::trade_done(false));
            send_sm(world, me, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        }
        return;
    };
    if response == 1 && !requests::is_request_expired(world, partner) {
        // Java bug, fixed: Java replaces the trade either side already has,
        // and its other partner is left confirming against a different list.
        if trade_partner(world, me).is_some() {
            send_sm(world, me, sm_ids::YOU_ARE_ALREADY_TRADING_WITH_SOMEONE, &[]);
        } else if trade_partner(world, partner).is_some() {
            let partner_name = player_name_or_empty(world, partner);
            send(world, me, sp::trade_done(false));
            send_sm(
                world,
                me,
                sm_ids::C1_IS_ALREADY_TRADING_WITH_ANOTHER_PERSON_PLEASE_TRY_AGAIN_LATER,
                &[SmParam::Text(partner_name)],
            );
        } else {
            start_trade(world, me, partner);
        }
    } else {
        let my_name = player_name_or_empty(world, me);
        send_sm(
            world,
            partner,
            sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE,
            &[SmParam::Text(my_name)],
        );
    }
    requests::clear_active_request(world, me);
    requests::on_transaction_response(world, partner);
}

/// Java `Player.startTrade(partner)`.
fn start_trade(world: &mut World, me: i32, partner: i32) {
    on_trade_start(world, me, partner);
    on_trade_start(world, partner, me);
}

/// Java `Player.onTradeStart(partner)`: a fresh trade list, the message and
/// the window.
fn on_trade_start(world: &mut World, oid: i32, partner: i32) {
    world.objects.add_components(
        &oid,
        Trade {
            partner,
            ..Default::default()
        },
    );
    let partner_name = player_name_or_empty(world, partner);
    send_sm(
        world,
        oid,
        sm_ids::YOU_BEGIN_TRADING_WITH_C1,
        &[SmParam::PlayerName(partner_name)],
    );
    open_window(world, oid, partner);
}

/// The `TradeStart` relation mask (Java's constructor): 0x01 friend, 0x02 same
/// clan, 0x04 mentor or mentee of each other, 0x08 same alliance,
/// and [`sp::TRADE_MASK_GM`] for a GM partner, whose level is then hidden.
fn trade_mask(world: &World, viewer: i32, partner: i32) -> u8 {
    let player = |oid| world.objects.get_component::<data::model::Player>(&oid);
    let (Some(me), Some(them)) = (player(viewer), player(partner)) else {
        return 0;
    };
    let mut mask = 0;
    if world
        .objects
        .get_component::<data::model::components::social::Friends>(&viewer)
        .is_some_and(|f| f.0.iter().any(|f| f.char_id == partner))
    {
        mask |= 0x01;
    }
    if me.clan_id > 0 && me.clan_id == them.clan_id {
        mask |= 0x02;
    }
    if world.mentoring.is_pair(viewer, partner) || world.mentoring.is_pair(partner, viewer) {
        mask |= 0x04;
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
        .get_component::<data::model::Player>(&partner)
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
            .get_component::<data::model::Player>(&viewer)
            .is_some_and(|p| p.is_gm(&world.data));
    let items: Vec<(ItemInstance, &data::item_data::template::ItemTemplate)> = world
        .objects
        .get_component::<Inventory>(&viewer)
        .map(|inv| {
            inv.unequipped_with_templates(&world.data.item_data)
                // `Item.isAvailable(viewer, true, lists_bound_items)`: an
                // exempt viewer sees untradeables, and `addItem` still decides.
                .filter(|(it, t)| {
                    crate::game_loop::items::item_lock::in_available_items(
                        world,
                        viewer,
                        it,
                        t,
                        true,
                        lists_bound_items,
                    )
                })
                // `ItemInfo(Item)`: the look the viewer's race answers.
                .map(|(it, t)| {
                    (
                        crate::game_loop::items::conditions::with_owner_visual(world, viewer, *it),
                        t,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    // `isAvailable()` per row; the visual ids are already the viewer's.
    let owner = network::enter_world::OwnerRows {
        unavailable: crate::game_loop::items::conditions::unavailable_items(
            world,
            viewer,
            items.iter().map(|(it, _)| it),
        ),
        hidden_visuals: Vec::new(),
    };
    for send_type in [1, 2] {
        send(
            world,
            viewer,
            sp::trade_start(send_type, partner, mask, level, &items, &owner),
        );
    }
}

/// `AddTradeItem` (0x1B): offer an item into the trade.
pub(crate) fn handle_add_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::commerce::AddTradeItem::read(body) else {
        return;
    };
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    if pkt.count < 1 {
        return;
    }
    let Some((partner, confirmed)) = world
        .objects
        .get_component::<Trade>(&me)
        .map(|t| (t.partner, t.confirmed))
    else {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "trade",
            &format!(
                "Character {me} requested item {} add without active tradelist",
                pkt.object_id
            ),
        );
        return;
    };
    let partner_confirmed = world
        .objects
        .get_component::<Trade>(&partner)
        .filter(|t| t.partner == me)
        .map(|t| t.confirmed);
    let Some(partner_confirmed) = partner_confirmed.filter(|_| player(world, partner).is_some())
    else {
        send_sm(world, me, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        cancel_active_trade(world, me);
        return;
    };
    if confirmed || partner_confirmed {
        send_sm(
            world,
            me,
            sm_ids::YOU_MAY_NO_LONGER_ADJUST_ITEMS_IN_THE_TRADE_BECAUSE_THE_TRADE_HAS_BEEN_CONFIRMED,
            &[],
        );
        return;
    }
    if !helpers::allows_transaction(world, me) {
        helpers::send_message(
            world,
            client_id,
            "Transactions are disabled for your Access Level.",
        );
        cancel_active_trade(world, me);
        return;
    }
    if !crate::game_loop::items::item_lock::validate_item_manipulation(world, me, pkt.object_id) {
        send_sm(world, me, sm_ids::NOTHING_HAPPENED, &[]);
        return;
    }
    let Some((live, added)) = add_item(world, me, pkt.object_id, pkt.count) else {
        return;
    };
    let Some(t) = world.data.item_data.get(live.item_id) else {
        return;
    };
    // Java's `TradeItem(Item)`: the instance as it is, at the offered count,
    // with the visual id its owner answers copied in.
    let inst = crate::game_loop::items::conditions::with_owner_visual(
        world,
        me,
        ItemInstance {
            count: added.count,
            ..live
        },
    );
    for send_type in [1, 2] {
        send(world, me, sp::trade_add(send_type, true, &inst, t));
    }
    for send_type in [1, 2] {
        send(
            world,
            me,
            sp::trade_update(send_type, &inst, t, live.count - added.count),
        );
    }
    for send_type in [1, 2] {
        send(world, partner, sp::trade_add(send_type, false, &inst, t));
    }
}

/// Java `TradeList.addItem(objectId, count, 0)`: every refusal is silent.
/// `validateItemManipulation` has already placed the item in the owner's
/// inventory.
fn add_item(
    world: &mut World,
    me: i32,
    object_id: i32,
    count: i64,
) -> Option<(ItemInstance, StoreItem)> {
    if world.objects.get_component::<Trade>(&me)?.locked {
        return None;
    }
    let item = *world
        .objects
        .get_component::<Inventory>(&me)?
        .by_object_id(object_id)?;
    let t = world.data.item_data.get(item.item_id)?;
    // `!(item.isTradeable() || (isGM() && GM_TRADE_RESTRICTED_ITEMS)) ||
    // item.isQuestItem()` — the GM exemption does not reach quest items.
    let gm_exempt = world.cfg.general.gm_trade_restricted_items && helpers::is_gm(world, me);
    if !(crate::game_loop::items::item_lock::is_tradeable(world, &item, t) || gm_exempt)
        || t.is_quest_item
    {
        return None;
    }
    if !crate::game_loop::items::item_lock::can_manipulate(world, me, item.item_id) {
        return None;
    }
    if count <= 0 || count > item.count || (!t.is_stackable && count > 1) {
        return None;
    }
    let trade = world.objects.get_component_mut::<Trade>(&me)?;
    if trade.items.iter().any(|s| s.object_id == object_id) {
        return None;
    }
    let line = StoreItem {
        object_id,
        item_id: item.item_id,
        count,
        price: 0,
        enchant: item.enchant_level,
    };
    trade.items.push(line);
    trade.confirmed = false;
    Some((item, line))
}

/// `TradeDone` (0x1C): confirm (1) or cancel.
pub(crate) fn handle_done(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(me) = player_of(world, client_id) else {
        return;
    };
    let response = PacketReader::new(body).read_i32().unwrap_or(0);
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::Transaction,
    ) {
        helpers::send_message(world, client_id, "You are trading too fast.");
        return;
    }
    let Some((partner, locked)) = world
        .objects
        .get_component::<Trade>(&me)
        .map(|t| (t.partner, t.locked))
    else {
        return;
    };
    if locked {
        return;
    }
    if response != 1 {
        cancel_active_trade(world, me);
        return;
    }
    if player(world, partner).is_none() {
        cancel_active_trade(world, me);
        send_sm(world, me, sm_ids::THAT_PLAYER_IS_NOT_ONLINE, &[]);
        return;
    }
    if helpers::has_item_request(world, me) || helpers::has_item_request(world, partner) {
        return;
    }
    if !helpers::allows_transaction(world, me) {
        cancel_active_trade(world, me);
        send_sm(world, me, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT, &[]);
        return;
    }
    if helpers::instance_of(world, me) != helpers::instance_of(world, partner)
        || !within_trade_range(world, me, partner)
    {
        cancel_active_trade(world, me);
        return;
    }
    confirm(world, me, partner);
}

/// Java `TradeList.confirm()`.
fn confirm(world: &mut World, me: i32, partner: i32) {
    if world
        .objects
        .get_component::<Trade>(&me)
        .is_none_or(|t| t.confirmed)
    {
        return;
    }
    let Some(partner_confirmed) = world
        .objects
        .get_component::<Trade>(&partner)
        .filter(|t| t.partner == me)
        .map(|t| t.confirmed)
    else {
        // Java only warns and leaves the window open; a trade whose partner
        // is not in it can never finish, so it closes here.
        tracing::warn!("Trading partner {partner} is invalid in this trade!");
        cancel_active_trade(world, me);
        return;
    };
    if let Some(t) = world.objects.get_component_mut::<Trade>(&me) {
        t.confirmed = true;
    }
    if !partner_confirmed {
        // `_partner.onTradeConfirm(_owner)`.
        let my_name = player_name_or_empty(world, me);
        send_sm(
            world,
            partner,
            sm_ids::C1_HAS_CONFIRMED_THE_TRADE,
            &[SmParam::PlayerName(my_name)],
        );
        send(world, partner, sp::trade_other_done());
        return;
    }
    for oid in [partner, me] {
        if let Some(t) = world.objects.get_component_mut::<Trade>(&oid) {
            t.locked = true;
        }
    }
    // Java bug, fixed: Java returns here with both lists locked, and
    // `TradeDone` ignores a locked list, so neither side could confirm or
    // cancel again until a relog. A list that no longer validates cancels
    // the trade for both.
    if !validate(world, partner) || !validate(world, me) {
        cancel_active_trade(world, me);
        return;
    }
    do_exchange(world, me, partner);
}

/// Java `TradeList.validate()`: the owner is online and every line is still
/// theirs to move.
fn validate(world: &World, owner: i32) -> bool {
    if player(world, owner).is_none() {
        tracing::warn!("Invalid owner of TradeList");
        return false;
    }
    world
        .objects
        .get_component::<Trade>(&owner)
        .is_some_and(|t| {
            t.items.iter().all(|line| {
                crate::game_loop::items::item_lock::check_item_manipulation(
                    world,
                    owner,
                    line.object_id,
                    line.count,
                )
                .is_some_and(|it| it.count >= 1)
            })
        })
}

fn offered(world: &World, owner: i32) -> Vec<StoreItem> {
    world
        .objects
        .get_component::<Trade>(&owner)
        .map(|t| t.items.clone())
        .unwrap_or_default()
}

/// Java `TradeList.calcItemsWeight()`, capped at `i32::MAX`.
fn items_weight(world: &World, lines: &[StoreItem]) -> i64 {
    let weight: i64 = lines
        .iter()
        .filter_map(|l| {
            world
                .data
                .item_data
                .get(l.item_id)
                .map(|t| l.count.saturating_mul(i64::from(t.weight)))
        })
        .fold(0, i64::saturating_add);
    weight.min(i64::from(i32::MAX))
}

/// Java `TradeList.countItemsSlots(receiver)`.
fn items_slots(world: &World, lines: &[StoreItem], receiver: i32) -> i64 {
    lines
        .iter()
        .filter_map(|l| world.data.item_data.get(l.item_id).map(|t| (l, t)))
        .map(|(l, t)| {
            if !t.is_stackable {
                l.count
            } else if world
                .objects
                .get_component::<Inventory>(&receiver)
                .is_none_or(|inv| inv.count_of(l.item_id) == 0)
            {
                1
            } else {
                0
            }
        })
        .sum()
}

/// Java `TradeList.doExchange(partnerList)`, run by `owner`'s confirm.
fn do_exchange(world: &mut World, owner: i32, partner: i32) {
    use crate::game_loop::stats::weight::{validate_capacity, validate_weight};
    // Each list must have been offered to the other side.
    if !trades_with(world, partner, owner) || !trades_with(world, owner, partner) {
        cancel_active_trade(world, owner);
        return;
    }
    let mine = offered(world, owner);
    let theirs = offered(world, partner);
    let success = if !validate_weight(world, owner, items_weight(world, &theirs))
        || !validate_weight(world, partner, items_weight(world, &mine))
    {
        send_sm(
            world,
            partner,
            sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
            &[],
        );
        send_sm(
            world,
            owner,
            sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
            &[],
        );
        false
    } else if !validate_capacity(world, owner, items_slots(world, &theirs, owner))
        || !validate_capacity(world, partner, items_slots(world, &mine, partner))
    {
        send_sm(world, partner, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
        send_sm(world, owner, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
        false
    } else {
        world.unsaved_moves.link(owner, partner);
        transfer_items(world, partner, owner, &theirs);
        transfer_items(world, owner, partner, &mine);
        true
    };
    inventory::send_inventory_item_list(world, owner);
    inventory::send_inventory_item_list(world, partner);
    on_trade_finish(world, partner, success);
    on_trade_finish(world, owner, success);
}

/// Java `TradeList.TransferItems(partner)`: stops at the first line that no
/// longer moves. A worn item taken whole comes off first
/// (`Inventory.removeItem`).
fn transfer_items(world: &mut World, from: i32, to: i32, lines: &[StoreItem]) {
    let mut changes = Vec::new();
    for line in lines {
        let Some(src) = world
            .objects
            .get_component::<Inventory>(&from)
            .and_then(|inv| inv.by_object_id(line.object_id).copied())
        else {
            break;
        };
        if line.count >= src.count
            && let Some(client_id) = helpers::client_for_player(world, from)
        {
            crate::game_loop::items::unequip_if_worn(world, client_id, from, line.object_id);
        }
        let Some(change) =
            inventory::remove_inventory_item_change(world, from, line.object_id, line.count)
        else {
            break;
        };
        changes.push(change);
        inventory::give_transferred_item(world, to, &src, line.count);
    }
    inventory::send_inventory_update(world, from, changes);
}

/// Java `Player.onTradeFinish(successful)`.
fn on_trade_finish(world: &mut World, oid: i32, success: bool) {
    world.objects.remove_component::<Trade>(&oid);
    send(world, oid, sp::trade_done(true));
    if success {
        send_sm(world, oid, sm_ids::YOUR_TRADE_WAS_SUCCESSFUL, &[]);
    }
}

/// Java `Player.cancelActiveTrade()`: both sides' windows close with
/// "C1 has cancelled the trade", C1 being the one who cancelled. A partner
/// who is by now in a trade with somebody else keeps that one.
pub(crate) fn cancel_active_trade(world: &mut World, oid: i32) {
    let Some(partner) = world
        .objects
        .get_component::<Trade>(&oid)
        .map(|t| t.partner)
    else {
        return;
    };
    if trades_with(world, partner, oid) {
        on_trade_cancel(world, partner, oid);
    }
    on_trade_cancel(world, oid, oid);
}

/// Java `Player.onTradeCancel(partner)`.
fn on_trade_cancel(world: &mut World, oid: i32, canceller: i32) {
    if world.objects.get_component::<Trade>(&oid).is_none() {
        return;
    }
    world.objects.remove_component::<Trade>(&oid);
    send(world, oid, sp::trade_done(false));
    let name = player_name_or_empty(world, canceller);
    send_sm(
        world,
        oid,
        sm_ids::C1_HAS_CANCELLED_THE_TRADE,
        &[SmParam::PlayerName(name)],
    );
}
