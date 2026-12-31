//! Item-auction house (G30.5) — port of Java `ItemAuctionManager` +
//! `ItemAuctionInstance` + `ItemAuctionLink`. Boot load (slice 1), the auction
//! lifecycle + scheduling (slice 2), and bidding — adena escrow, outbid, the
//! ending-extend state machine, and cancel/refund — plus the auctioneer NPC
//! dialog + the client packets (slice 3). Winner→warehouse delivery is slice 4.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::player_and_fields;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::items::delivery::{self, Container};
use crate::game_loop::time::MILLIS_PER_MINUTE;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::npc::Npc;
use tracing::{error, info};

use crate::game_loop::helpers::send_sm_bare_to_client as send_sm;
use crate::game_loop::npc;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::commerce::ItemAuctionPolledAt;
use data::model::inventory::Inventory;
use data::model::item_auction::{AuctionState, ExtendState, ItemAuction};
use db::DbCommand;
use network::server_packets::{self as sp, SmParam, sm_ids};

/// Java `START_TIME_SPACE` (1 min) / `FINISH_TIME_SPACE` (10 min).
const START_TIME_SPACE: i64 = MILLIS_PER_MINUTE;
const FINISH_TIME_SPACE: i64 = 10 * MILLIS_PER_MINUTE;
/// Java's hard cap on a bid (999.9 bn).
const MAX_BID: i64 = 100_000_000_000;
/// The last-10-minutes window in which a bid extends the auction.
const EXTEND_WINDOW_MILLIS: i64 = 10 * MILLIS_PER_MINUTE;
const EXTEND_5_MILLIS: i64 = 5 * MILLIS_PER_MINUTE;
const EXTEND_3_MILLIS: i64 = 3 * MILLIS_PER_MINUTE;
/// Java `isItemAuctionPolling`'s window.
const POLLING_MILLIS: u64 = 2_000;

/// Boot restore (Java `ItemAuctionManager` constructor), driven by
/// `DbEvent::ItemAuctionsLoaded`: gate on `AltItemAuctionEnabled`, seed the
/// auction-id allocator, load the persisted in-flight auctions, then pick the
/// current/next auction for each configured instance and arm its state task.
pub(crate) fn on_loaded(world: &mut World, next_auction_id: i32, auctions: Vec<ItemAuction>) {
    if !world.cfg.general.alt_item_auction_enabled {
        return;
    }
    world.item_auctions.enabled = true;
    world.item_auctions.next_auction_id = next_auction_id.max(1);
    world.item_auctions.auctions = auctions.into_iter().map(|a| (a.auction_id, a)).collect();

    // Java `loadAuction` returns null, and the row goes, for a configured
    // instance's auction that starts no earlier than it ends, whose catalogue
    // item is gone, or that finished past the expiry window.
    let now = commons::util::now_millis();
    let expiry = i64::from(world.cfg.general.alt_item_auction_expired_after_days) * 86_400_000;
    let w: &World = world;
    let expired: Vec<i32> = w
        .item_auctions
        .auctions
        .values()
        .filter(|a| {
            w.data.item_auctions.get(a.instance_id).is_some()
                && (a.starting_time >= a.ending_time
                    || catalogue_item(w, a.instance_id, a.auction_item_id).is_none()
                    || (a.state == AuctionState::Finished && a.starting_time < now - expiry))
        })
        .map(|a| a.auction_id)
        .collect();
    for id in expired {
        drop_auction(world, id);
    }

    // Each auctioneer instance (Java `ItemAuctionInstance`'s constructor tail).
    let instance_ids: Vec<i32> = world
        .data
        .item_auctions
        .iter()
        .map(|c| c.instance_id)
        .collect();
    for instance_id in instance_ids {
        check_and_set_current_and_next(world, instance_id);
    }
}

/// Drop an auction with its rows, and pay the bids nobody claimed back.
///
/// Java bug, fixed: Java deletes the bids along with the auction, so the adena
/// of a bidder who lost and did not log in to cancel in time was gone. The
/// winner of a finished auction has had the item for theirs; an auction that
/// never finished owes everyone.
fn drop_auction(world: &mut World, auction_id: i32) {
    let Some(a) = world.item_auctions.auctions.remove(&auction_id) else {
        return;
    };
    let winner = a
        .highest_bid()
        .filter(|_| a.state == AuctionState::Finished)
        .map(|b| b.player_obj_id);
    let owed = a
        .bids
        .iter()
        .filter(|b| !b.is_canceled() && Some(b.player_obj_id) != winner);
    let mut refunds = Vec::new();
    for bid in owed {
        let Some(object_id) = world.alloc_object_id() else {
            // The rows stay, and the next start tries again.
            error!("ItemAuction: no object ids to refund the bids of auction {auction_id}.");
            return;
        };
        let mut adena = Inventory::default();
        adena.insert_instance(
            &world.data.item_data,
            object_id,
            ADENA_ID,
            bid.last_bid,
            0,
            -1,
        );
        refunds.push((bid.player_obj_id, adena));
    }
    // The bids first: a crash in between must not leave one beside its refund.
    let _ = world.db.send(DbCommand::DeleteItemAuction { auction_id });
    for (bidder, adena) in refunds {
        delivery::hand_over(world, bidder, Container::Bag, &adena);
    }
}

/// Java `ItemAuctionInstance.checkAndSetCurrentAndNextAuction`: from this
/// instance's live auctions, pick the current (running/finished) and next
/// (created) auction — creating a fresh one when needed — and arm the state
/// task for whichever transitions first.
pub(crate) fn check_and_set_current_and_next(world: &mut World, instance_id: i32) {
    let now = commons::util::now_millis();

    // The instance's live auctions, newest start first (Java sorts reversed).
    let mut ids: Vec<i32> = world
        .item_auctions
        .auctions_for(instance_id)
        .map(|a| a.auction_id)
        .collect();
    ids.sort_by_key(|&id| std::cmp::Reverse(start_of(world, id)));

    let mut current: Option<i32> = None;
    let mut next: Option<i32> = None;

    match ids.len() {
        0 => {
            next = Some(create_auction(world, instance_id, now + START_TIME_SPACE));
        }
        1 => {
            let id = ids[0];
            match state_of(world, id) {
                AuctionState::Created => {
                    if start_of(world, id) < now + START_TIME_SPACE {
                        current = Some(id);
                        next = Some(create_auction(world, instance_id, now + START_TIME_SPACE));
                    } else {
                        next = Some(id);
                    }
                }
                AuctionState::Started => {
                    current = Some(id);
                    let after = (end_of(world, id) + FINISH_TIME_SPACE).max(now + START_TIME_SPACE);
                    next = Some(create_auction(world, instance_id, after));
                }
                AuctionState::Finished => {
                    current = Some(id);
                    next = Some(create_auction(world, instance_id, now + START_TIME_SPACE));
                }
            }
        }
        _ => {
            // Highest-priority current: a STARTED one, else the first already
            // started-by-time (ids are newest-start-first).
            for &id in &ids {
                if state_of(world, id) == AuctionState::Started {
                    current = Some(id);
                    break;
                }
                if start_of(world, id) <= now {
                    current = Some(id);
                    break;
                }
            }
            for &id in &ids {
                if start_of(world, id) > now && current != Some(id) {
                    next = Some(id);
                    break;
                }
            }
            if next.is_none() {
                next = Some(create_auction(world, instance_id, now + START_TIME_SPACE));
            }
        }
    }

    let rt = world
        .item_auctions
        .instances
        .entry(instance_id)
        .or_default();
    rt.current = current;
    rt.next = next;

    // Arm the state task (Java's tail): the current auction's end/start when it
    // is not finished, else the next auction's start.
    let (task_id, at) = match current {
        Some(id) if state_of(world, id) != AuctionState::Finished => {
            let at = if state_of(world, id) == AuctionState::Started {
                end_of(world, id)
            } else {
                start_of(world, id)
            };
            (id, at)
        }
        _ => {
            let id = next.expect("next is always set");
            (id, start_of(world, id))
        }
    };
    schedule_at(world, task_id, at);
}

/// Java `ItemAuctionInstance.ScheduleAuctionTask.runImpl`: advance one auction's
/// state. CREATED→STARTED, or STARTED→FINISHED (honoring a bid-driven ending
/// extension by re-arming), then re-pick current/next.
pub(crate) fn run_state_task(world: &mut World, auction_id: i32) {
    let Some(instance_id) = world
        .item_auctions
        .auctions
        .get(&auction_id)
        .map(|a| a.instance_id)
    else {
        return;
    };
    match state_of(world, auction_id) {
        AuctionState::Created => {
            set_state(world, auction_id, AuctionState::Started);
            info!("ItemAuction: auction {auction_id} started (instance {instance_id}).");
            check_and_set_current_and_next(world, instance_id);
        }
        AuctionState::Started => {
            // A bid in the last 10 min may have extended the end time; the
            // scheduled-vs-actual extend-state gate re-arms until they agree
            // (Java's `ScheduleAuctionTask` STARTED switch). Until bidding lands
            // (slice 3) the extend state is always Initial, so this falls
            // straight through to FINISHED.
            if reschedule_for_extend(world, auction_id) {
                return;
            }
            set_state(world, auction_id, AuctionState::Finished);
            on_auction_finished(world, auction_id);
            check_and_set_current_and_next(world, instance_id);
        }
        AuctionState::Finished => {}
    }
}

/// Java's STARTED-case extend re-check: if the auction was extended past what
/// this task was scheduled for, advance the scheduled-extend state and re-arm
/// at the new end time, returning `true`. Inert until bidding (slice 3) sets a
/// non-`Initial` extend state.
fn reschedule_for_extend(world: &mut World, auction_id: i32) -> bool {
    use data::model::item_auction::ExtendState;

    let Some(a) = world.item_auctions.auctions.get_mut(&auction_id) else {
        return false;
    };
    let advance = match a.extend_state {
        ExtendState::Initial => false,
        ExtendState::ExtendBy5Min => a.scheduled_extend_state == ExtendState::Initial,
        ExtendState::ExtendBy3Min => a.scheduled_extend_state != ExtendState::ExtendBy3Min,
        ExtendState::ExtendByConfigPhaseA => {
            a.scheduled_extend_state != ExtendState::ExtendByConfigPhaseB
        }
        ExtendState::ExtendByConfigPhaseB => {
            a.scheduled_extend_state != ExtendState::ExtendByConfigPhaseA
        }
    };
    if !advance {
        return false;
    }
    // Mirror Java: the scheduled state chases the actual one, then re-arm.
    a.scheduled_extend_state = match a.extend_state {
        ExtendState::ExtendByConfigPhaseA => ExtendState::ExtendByConfigPhaseB,
        ExtendState::ExtendByConfigPhaseB => ExtendState::ExtendByConfigPhaseA,
        other => other,
    };
    let end = a.ending_time;
    schedule_at(world, auction_id, end);
    true
}

/// Java `onAuctionFinished`: tell every bidder it ended, hand the won item to
/// the highest bidder's warehouse (with a message for one in the world), then
/// clear the canceled bids. With no bids the auction simply closes.
fn on_auction_finished(world: &mut World, auction_id: i32) {
    broadcast_to_bidders(
        world,
        auction_id,
        sm_ids::S1_S_AUCTION_HAS_ENDED,
        &[SmParam::Int(auction_id)],
    );
    let Some(a) = world.item_auctions.auctions.get(&auction_id) else {
        return;
    };
    let Some(winner) = a.highest_bid().map(|b| b.player_obj_id) else {
        info!("ItemAuction: auction {auction_id} finished with no bids.");
        return;
    };
    let (instance_id, auction_item_id) = (a.instance_id, a.auction_item_id);
    let Some((item_id, count, enchant)) = catalogue_item(world, instance_id, auction_item_id)
        .map(|it| (it.item_id, it.item_count, it.enchant_level))
    else {
        return;
    };

    // Deliver to the winner's warehouse, in the world or not.
    if let Some(object_id) = world.alloc_object_id() {
        let catalog = &world.data.item_data;
        // A freshly created item: Java's `Item` constructor stamps `_mana =
        // template.getDuration()`, so a shadow prize starts with its mana (-1
        // for anything else).
        let mana = catalog.get(item_id).map_or(-1, |t| t.duration);
        let mut prize = Inventory::default();
        prize.insert_instance(catalog, object_id, item_id, count, enchant, mana);
        delivery::hand_over(world, winner, Container::Warehouse, &prize);
    } else {
        error!("ItemAuction: no object id for the prize of auction {auction_id} to {winner}.");
    }
    crate::game_loop::helpers::send_sm_bare_to_player(
        world,
        winner,
        sm_ids::YOU_HAVE_BID_THE_HIGHEST_PRICE_AND_HAVE_WON_THE_ITEM_THE_ITEM_CAN_BE_FOUND_IN_YOUR_PERSONAL_WAREHOUSE,
    );
    info!("ItemAuction: auction {auction_id} finished; won by {winner}.");

    clear_canceled_bids(world, auction_id);
}

/// Java `clearCanceledBids`: drop the canceled bid rows of a finished auction
/// (memory + DB).
fn clear_canceled_bids(world: &mut World, auction_id: i32) {
    let canceled: Vec<i32> = world
        .item_auctions
        .auctions
        .get(&auction_id)
        .map_or_default(|a| {
            a.bids
                .iter()
                .filter(|b| b.is_canceled())
                .map(|b| b.player_obj_id)
                .collect()
        });
    for player_obj_id in canceled {
        let _ = world.db.send(DbCommand::DeleteItemAuctionBid {
            auction_id,
            player_obj_id,
        });
    }
    if let Some(a) = world.item_auctions.auctions.get_mut(&auction_id) {
        a.bids.retain(|b| !b.is_canceled());
    }
}

/// Java `createAuction(after)`: a random catalogue item, the next scheduled
/// start (≥ `after`), a fresh id + row, inserted live.
fn create_auction(world: &mut World, instance_id: i32, after: i64) -> i32 {
    let Some(cfg) = world.data.item_auctions.get(instance_id) else {
        // Shouldn't happen (callers iterate configured instances), but stay safe.
        return world.item_auctions.alloc_auction_id();
    };
    let sched = cfg.schedule;
    let item = &cfg.items[world.draw(cfg.items.len().to_i32()).to_usize()];
    let (auction_item_id, length_min) = (item.auction_item_id, item.auction_length_min);

    let starting_time = data::model::item_auction::next_date(
        after,
        sched.weekday,
        sched.interval_days,
        sched.hour,
        sched.minute,
    );
    let ending_time = starting_time + i64::from(length_min) * MILLIS_PER_MINUTE;

    let auction_id = world.item_auctions.alloc_auction_id();
    let auction = ItemAuction::new(
        auction_id,
        instance_id,
        auction_item_id,
        starting_time,
        ending_time,
        AuctionState::Created,
    );
    persist(world, &auction);
    world.item_auctions.auctions.insert(auction_id, auction);
    auction_id
}

// --- helpers ---

fn state_of(world: &World, auction_id: i32) -> AuctionState {
    world
        .item_auctions
        .auctions
        .get(&auction_id)
        .map_or(AuctionState::Finished, |a| a.state)
}

fn auction(world: &World, auction_id: i32) -> Option<&ItemAuction> {
    world.item_auctions.auctions.get(&auction_id)
}

fn start_of(world: &World, auction_id: i32) -> i64 {
    auction(world, auction_id).map_or(0, |a| a.starting_time)
}

fn end_of(world: &World, auction_id: i32) -> i64 {
    auction(world, auction_id).map_or(0, |a| a.ending_time)
}

fn set_state(world: &mut World, auction_id: i32, state: AuctionState) {
    if let Some(a) = world.item_auctions.auctions.get_mut(&auction_id) {
        a.state = state;
    }
    // Java `storeMe` on every state change.
    if let Some(a) = world.item_auctions.auctions.get(&auction_id).cloned() {
        persist(world, &a);
    }
}

fn persist(world: &World, a: &ItemAuction) {
    let _ = world.db.send(DbCommand::StoreItemAuction {
        auction_id: a.auction_id,
        instance_id: a.instance_id,
        auction_item_id: a.auction_item_id,
        starting_time: a.starting_time,
        ending_time: a.ending_time,
        state_id: a.state.state_id(),
    });
}

/// Arm the auction's state task at wall-clock `at_millis` (Java `ThreadPool
/// .schedule(task, max(target - now, 0))`).
fn schedule_at(world: &mut World, auction_id: i32, at_millis: i64) {
    let now = commons::util::now_millis();
    crate::game_loop::time::schedule_in_ms(
        world,
        at_millis - now,
        ScheduledTask::ItemAuctionState { auction_id },
    );
}

// ---------------------------------------------------------------------------
// Bidding (Java `ItemAuction.registerBid` / `cancelBid`)
// ---------------------------------------------------------------------------

/// Java `ItemAuction.registerBid`: place `bid` adena on the given auctioneer's
/// current auction. Escrows the adena (full for a new bid, the delta when
/// raising your own, full again after a cancel), tracks the highest bid, and
/// extends the ending time when bid in the last 10 minutes.
pub(crate) fn register_bid(
    world: &mut World,
    instance_id: i32,
    client_id: u32,
    player: i32,
    bid: i64,
) {
    let Some(auction_id) = world
        .item_auctions
        .instances
        .get(&instance_id)
        .and_then(|rt| rt.current)
    else {
        return;
    };
    let Some(a) = world.item_auctions.auctions.get(&auction_id) else {
        return;
    };
    let init_bid = init_bid_of(world, auction_id);
    if bid < init_bid {
        send_sm(
            world,
            client_id,
            sm_ids::YOUR_BID_PRICE_MUST_BE_HIGHER_THAN_THE_MINIMUM_PRICE_CURRENTLY_BEING_BID,
        );
        return;
    }
    if bid > MAX_BID {
        send_sm(
            world,
            client_id,
            sm_ids::THE_HIGHEST_BID_IS_OVER_999_9_BILLION_THEREFORE_YOU_CANNOT_PLACE_A_BID,
        );
        return;
    }
    if a.state != AuctionState::Started {
        return;
    }
    let highest = a.highest_bid().map(|b| b.last_bid);
    if highest.is_some_and(|h| bid < h) {
        send_sm(
            world,
            client_id,
            sm_ids::YOUR_BID_MUST_BE_HIGHER_THAN_THE_CURRENT_HIGHEST_BID,
        );
        return;
    }

    // Escrow (Java `reduceItemCount`): the amount depends on the player's
    // existing bid on this auction.
    let existing = a.bid_of(player).copied();
    let charge = match existing {
        None => bid,
        Some(b) if b.is_canceled() => bid,
        Some(b) => {
            if bid < b.last_bid {
                send_sm(
                    world,
                    client_id,
                    sm_ids::YOUR_BID_MUST_BE_HIGHER_THAN_THE_CURRENT_HIGHEST_BID,
                );
                return;
            }
            bid - b.last_bid
        }
    };
    // `reduceItemCount` → `Player.reduceAdena(…, true)`: the adena update and
    // its message, or "not enough adena" and then this one. Java sends this
    // one twice (its caller repeats it); once here.
    if !inventory::reduce_adena(world, client_id, player, charge) {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA_FOR_THIS_BID,
        );
        return;
    }

    // Record the bid; it leads only if strictly above the highest one.
    let Some(a) = world.item_auctions.auctions.get_mut(&auction_id) else {
        return;
    };
    let prev_highest_player = a.highest_bid().map(|b| b.player_obj_id);
    match a.bids.iter_mut().find(|b| b.player_obj_id == player) {
        Some(b) => b.last_bid = bid,
        None => a.bids.push(data::model::item_auction::ItemAuctionBid {
            player_obj_id: player,
            last_bid: bid,
        }),
    }
    a.note_bid(player);
    let new_highest_player = a.highest_bid().map(|b| b.player_obj_id);
    // The bid is stored at once, so the bidder is first: a crash must not leave
    // a bid to reclaim beside the adena that paid for it.
    crate::game_loop::net::store_player_now(world, player);
    let _ = world.db.send(DbCommand::StoreItemAuctionBid {
        auction_id,
        player_obj_id: player,
        bid,
    });

    // Notify a displaced previous highest bidder (Java `onPlayerBid`; Java
    // leaves the `$s1` empty).
    if let Some(prev) = prev_highest_player
        && new_highest_player != Some(prev)
        && let Some(cid) = crate::game_loop::helpers::client_for_player(world, prev)
    {
        send_to_client(
            world,
            cid,
            sp::system_message_with(
                sm_ids::YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA,
                &[SmParam::Long(bid)],
            ),
        );
    }

    apply_ending_extend(world, auction_id, player);

    send_to_client(
        world,
        client_id,
        sp::system_message_with(
            sm_ids::YOU_HAVE_SUBMITTED_A_BID_FOR_THE_AUCTION_OF_S1,
            &[SmParam::Long(bid)],
        ),
    );
}

/// Java `onPlayerBid`'s tail: a bid in the last 10 minutes extends the ending
/// time through the state ladder (INITIAL → +5min → +3min → config phases),
/// each step past the first gated on a *different* player bidding.
fn apply_ending_extend(world: &mut World, auction_id: i32, player: i32) {
    let cfg_extend = world.cfg.general.alt_item_auction_time_extends_on_bid;
    let now = commons::util::now_millis();
    let Some(a) = world.item_auctions.auctions.get_mut(&auction_id) else {
        return;
    };
    if a.ending_time - now > EXTEND_WINDOW_MILLIS {
        return;
    }
    let mut extended_5 = false;
    let mut extended_3 = false;
    match a.extend_state {
        ExtendState::Initial => {
            a.extend_state = ExtendState::ExtendBy5Min;
            a.ending_time += EXTEND_5_MILLIS;
            extended_5 = true;
        }
        ExtendState::ExtendBy5Min => {
            if a.last_bid_player != player {
                a.extend_state = ExtendState::ExtendBy3Min;
                a.ending_time += EXTEND_3_MILLIS;
                extended_3 = true;
            }
        }
        ExtendState::ExtendBy3Min => {
            if cfg_extend > 0 && a.last_bid_player != player {
                a.extend_state = ExtendState::ExtendByConfigPhaseA;
                a.ending_time += cfg_extend;
            }
        }
        ExtendState::ExtendByConfigPhaseA => {
            if a.last_bid_player != player
                && a.scheduled_extend_state == ExtendState::ExtendByConfigPhaseB
            {
                a.extend_state = ExtendState::ExtendByConfigPhaseB;
                a.ending_time += cfg_extend;
            }
        }
        ExtendState::ExtendByConfigPhaseB => {
            if a.last_bid_player != player
                && a.scheduled_extend_state == ExtendState::ExtendByConfigPhaseA
            {
                a.ending_time += cfg_extend;
                a.extend_state = ExtendState::ExtendByConfigPhaseA;
            }
        }
    }
    a.last_bid_player = player;
    if extended_5 {
        broadcast_to_bidders(
            world,
            auction_id,
            sm_ids::BIDDER_EXISTS_THE_AUCTION_TIME_HAS_BEEN_EXTENDED_BY_5_MIN,
            &[],
        );
    } else if extended_3 {
        broadcast_to_bidders(
            world,
            auction_id,
            sm_ids::BIDDER_EXISTS_AUCTION_TIME_HAS_BEEN_EXTENDED_BY_3_MIN,
            &[],
        );
    }
}

/// Java `ItemAuction.cancelBid`: reclaim a losing bid's escrowed adena and mark
/// it canceled. Returns `true` when the player had a cancelable/held bid (Java's
/// return, which also covers the "you have the highest bid" reserve case).
pub(crate) fn cancel_bid(world: &mut World, auction_id: i32, client_id: u32, player: i32) -> bool {
    let Some(a) = world.item_auctions.auctions.get(&auction_id) else {
        return false;
    };
    match a.state {
        AuctionState::Created => return false,
        AuctionState::Finished => {
            let expired_after = i64::from(world.cfg.general.alt_item_auction_expired_after_days);
            let now = commons::util::now_millis();
            if a.starting_time < now - expired_after * 86_400_000 {
                return false;
            }
        }
        AuctionState::Started => {}
    }
    let Some(highest_player) = a.highest_bid().map(|b| b.player_obj_id) else {
        return false;
    };
    let bid = match a.bid_of(player) {
        Some(b) => *b,
        None => return false,
    };
    // Can't return the winning bid.
    if bid.player_obj_id == highest_player {
        if a.state == AuctionState::Finished {
            return false;
        }
        send_sm(
            world,
            client_id,
            sm_ids::YOU_CURRENTLY_HAVE_THE_HIGHEST_BID_BUT_THE_RESERVE_HAS_NOT_BEEN_MET,
        );
        return true;
    }
    if bid.is_canceled() {
        return false;
    }

    // `increaseItemCount` → `Player.addAdena(…, true)`: the adena update and
    // "You have earned s1 adena".
    if bid.last_bid > 0 {
        inventory::give_item_with_earned_message(world, client_id, player, ADENA_ID, bid.last_bid);
    }
    let finished = matches!(state_of(world, auction_id), AuctionState::Finished);
    if let Some(a) = world.item_auctions.auctions.get_mut(&auction_id)
        && let Some(b) = a.bids.iter_mut().find(|b| b.player_obj_id == player)
    {
        b.last_bid = -1; // cancelBid()
    }
    if finished {
        let _ = world.db.send(DbCommand::DeleteItemAuctionBid {
            auction_id,
            player_obj_id: player,
        });
    } else {
        let _ = world.db.send(DbCommand::StoreItemAuctionBid {
            auction_id,
            player_obj_id: player,
            bid: -1,
        });
    }
    // The bid is gone from the table; now the adena may be the player's.
    crate::game_loop::net::store_player_now(world, player);
    send_sm(world, client_id, sm_ids::YOU_HAVE_CANCELED_YOUR_BID);
    true
}

// ---------------------------------------------------------------------------
// The auctioneer NPC dialog + client packets (Java `ItemAuctionLink`,
// `RequestBidItemAuction`, `RequestInfoItemAuction`)
// ---------------------------------------------------------------------------

/// `bypass -h ItemAuction <show|cancel>` from an auctioneer NPC (the NPC id is
/// the auction instance id).
pub(crate) fn link_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) {
    // Java answers any NPC this way while the auctions are off.
    if !world.cfg.general.alt_item_auction_enabled {
        send_sm(world, client_id, sm_ids::IT_IS_NOT_AN_AUCTION_PERIOD);
        return;
    }
    // No npc there ⇒ id 0, which never matches an auction instance below.
    let instance_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
    let Some(rt) = world.item_auctions.instances.get(&instance_id).copied() else {
        return;
    };
    let cmd = command.split_whitespace().nth(1).unwrap_or("");
    if cmd.eq_ignore_ascii_case("show") {
        // `canUseItemAuction`, then `isItemAuctionPolling`: refused silently.
        if !crate::game_loop::client::flood::gate(
            world,
            client_id,
            data::config::flood_protector::FloodAction::ItemAuction,
        ) || is_polling(world, player)
        {
            return;
        }
        let Some(cur) = rt.current else {
            send_sm(world, client_id, sm_ids::IT_IS_NOT_AN_AUCTION_PERIOD);
            if let Some(next) = rt.next.and_then(|id| world.item_auctions.auctions.get(&id)) {
                // Java's `SimpleDateFormat("HH:mm:ss dd.MM.yyyy")`, in UTC.
                let (y, mo, d, h, mi, s) = commons::util::civil_from_millis(next.starting_time);
                crate::game_loop::helpers::send_message(
                    world,
                    client_id,
                    &format!(
                        "The next auction will begin on the {h:02}:{mi:02}:{s:02} {d:02}.{mo:02}.{y:04}."
                    ),
                );
            }
            return;
        };
        let pkt = build_info_packet(world, false, cur, rt.next);
        send_to_client(world, client_id, pkt);
    } else if cmd.eq_ignore_ascii_case("cancel") {
        // Cancel every held bid across this instance's auctions (Java
        // `getAuctionsByBidder`).
        let ids: Vec<i32> = world
            .item_auctions
            .auctions_for(instance_id)
            .filter(|a| a.state != AuctionState::Created && a.bid_of(player).is_some())
            .map(|a| a.auction_id)
            .collect();
        let mut returned = false;
        for id in ids {
            if cancel_bid(world, id, client_id, player) {
                returned = true;
            }
        }
        if !returned {
            send_sm(
                world,
                client_id,
                sm_ids::THERE_ARE_NO_OFFERINGS_I_OWN_OR_I_MADE_A_BID_FOR,
            );
        }
    }
}

/// Java `Player.isItemAuctionPolling`: an auction window was sent in answer
/// to `RequestInfoItemAuction` less than two seconds ago.
fn is_polling(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<ItemAuctionPolledAt>(&player)
        .is_some_and(|&ItemAuctionPolledAt(tick)| {
            world.tick < tick + data::model::ticks::ms_to_ticks(POLLING_MILLIS)
        })
}

/// `RequestBidItemAuction` (Ex 0x36): read `(instanceId, bid)` and bid on the
/// instance's current auction (Java `RequestBidItemAuction.runImpl`). The
/// packet's own cap is `Inventory.MAX_ADENA` (`MaxAdena`); a bid between that
/// and `MAX_BID` gets `register_bid`'s message.
pub(crate) fn on_request_bid(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (instance_id, bid))) =
        player_and_fields::<(i32, i64)>(world, client_id, body)
    else {
        return;
    };
    if !(0..=world.cfg.character.max_adena).contains(&bid) {
        return;
    }
    register_bid(world, instance_id, client_id, player, bid);
}

/// `RequestInfoItemAuction` (Ex 0x37): read `instanceId` and send its current
/// auction window (Java `RequestInfoItemAuction.runImpl`).
pub(crate) fn on_request_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, instance_id)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    let Some(rt) = world.item_auctions.instances.get(&instance_id).copied() else {
        return;
    };
    if let Some(cur) = rt.current {
        // `updateLastItemAuctionRequest`.
        let tick = world.tick;
        world
            .objects
            .add_components(&player, ItemAuctionPolledAt(tick));
        let pkt = build_info_packet(world, true, cur, rt.next);
        send_to_client(world, client_id, pkt);
    }
}

/// Build `ExItemAuctionInfoPacket` (Java) for the current + optional next auction.
fn build_info_packet(
    world: &World,
    refresh: bool,
    current_id: i32,
    next_id: Option<i32>,
) -> Vec<u8> {
    use commons::network::PacketWriter;
    let mut w = PacketWriter::new();
    w.write_u8(sp::opcodes::EX);
    w.write_i16(sp::opcodes::EX_ITEM_AUCTION_INFO);
    w.write_u8(u8::from(!refresh)); // Java writes `!refresh`
    let cur = &world.item_auctions.auctions[&current_id];
    w.write_i32(cur.instance_id);
    let highest = cur.highest_bid().map(|b| b.last_bid);
    w.write_i64(highest.unwrap_or_else(|| init_bid_of(world, current_id)));
    let time_remaining = if cur.state == AuctionState::Started {
        ((cur.ending_time - commons::util::now_millis()).max(0) / 1000).to_i32()
    } else {
        0
    };
    w.write_i32(time_remaining);
    write_auction_item(world, &mut w, current_id);
    if let Some(next_id) = next_id
        && let Some(next) = world.item_auctions.auctions.get(&next_id)
    {
        w.write_i64(init_bid_of(world, next_id));
        w.write_i32((next.starting_time / 1000).to_i32());
        write_auction_item(world, &mut w, next_id);
    }
    w.into_bytes()
}

/// Serialize an auction's reward as an item block (Java `writeItem(itemInfo)`),
/// via a synthetic [`Inventory`] item carrying the catalogue row's fields.
fn write_auction_item(world: &World, w: &mut commons::network::PacketWriter, auction_id: i32) {
    let a = &world.item_auctions.auctions[&auction_id];
    let (item_id, count, enchant) = catalogue_item(world, a.instance_id, a.auction_item_id)
        .map_or((0, 1, 0), |it| {
            (it.item_id, it.item_count, it.enchant_level)
        });
    let inst = data::model::inventory::ItemInstance::detached(0, item_id, count, enchant);
    if let Some(t) = world.data.item_data.get(item_id) {
        network::enter_world::write_item_entry(w, &inst, t, false);
    }
}

// --- bidding helpers ---

fn init_bid_of(world: &World, auction_id: i32) -> i64 {
    let Some(a) = world.item_auctions.auctions.get(&auction_id) else {
        return 0;
    };
    catalogue_item(world, a.instance_id, a.auction_item_id).map_or(0, |it| it.auction_init_bid)
}

fn catalogue_item(
    world: &World,
    instance_id: i32,
    auction_item_id: i32,
) -> Option<&data::item_auction_data::AuctionItem> {
    world
        .data
        .item_auctions
        .get(instance_id)?
        .items
        .iter()
        .find(|it| it.auction_item_id == auction_item_id)
}

/// Java `broadcastToAllBidders(Internal)`: every online player with a bid on
/// the auction, a canceled one included.
fn broadcast_to_bidders(world: &World, auction_id: i32, sm_id: i16, params: &[SmParam]) {
    let Some(a) = world.item_auctions.auctions.get(&auction_id) else {
        return;
    };
    for b in &a.bids {
        crate::game_loop::helpers::send_sm_to_player(world, b.player_obj_id, sm_id, params);
    }
}

/// The auction manager NPC `ExItemAuctionStatus` reports on.
const AUCTION_MANAGER: i32 = 34328;

/// `RequestItemAuctionStatus`: where the auction manager stands and whether
/// its auction is running (`SpawnTable.getAnySpawn` → the spawn point).
pub(crate) fn handle_request_item_auction_status(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let spawn = world
        .npcs_with_id(AUCTION_MANAGER)
        .first()
        .and_then(|oid| world.comp_opt::<Npc>(*oid).map(|npc| npc.spawn_loc));
    let (pos, running) = match spawn {
        Some(pos) => (
            pos,
            world.item_auctions.enabled
                && world
                    .item_auctions
                    .instances
                    .get(&AUCTION_MANAGER)
                    .is_some_and(|i| i.current.is_some()),
        ),
        None => ((0, 0, 0), false),
    };
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        network::server_packets::ex_item_auction_status(pos, running),
    );
}
