//! Only the current highest bid is held in escrow. The halls up for auction are
//! the keys of `World.clan_hall_bids`, which is empty between the Wednesday
//! close and the evening start.

use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::clan_hall::{ClanHallBid, ClanHallType};
use data::zone_data::ZoneKind;
use db::DbCommand;

pub(crate) const MIN_CLAN_LEVEL: i32 = 4;
const AUCTION_WEEKDAY: u32 = 2;
const AUCTION_END_HOUR: u32 = 11;
const AUCTION_START_HOUR: u32 = 19;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BidOutcome {
    Accepted,
    HallUnavailable,
    ClanTooLow,
    AlreadyOwnsHall,
    BiddingElsewhere,
    BidTooHigh,
    BidTooLow,
    NotEnoughAdena,
}

pub(crate) fn highest_bid(world: &World, hall_id: i32) -> i64 {
    let floor = world.clan_halls.get(&hall_id).map_or(0, |h| h.min_bid);
    world
        .clan_hall_bids
        .get(&hall_id)
        .and_then(|b| b.values().map(|x| x.amount).max())
        .map_or(floor, |top| top.max(floor))
}

pub(crate) fn highest_bidder(world: &World, hall_id: i32) -> Option<(i32, i64)> {
    world
        .clan_hall_bids
        .get(&hall_id)?
        .iter()
        .max_by_key(|(_, b)| b.amount)
        .map(|(&clan_id, b)| (clan_id, b.amount))
}

pub(crate) fn is_bidding_elsewhere(world: &World, hall_id: i32, clan_id: i32) -> bool {
    world
        .clan_hall_bids
        .iter()
        .any(|(&id, bids)| id != hall_id && bids.contains_key(&clan_id))
}

fn owns_a_hall(world: &World, clan_id: i32) -> bool {
    world.clan_halls.values().any(|h| h.owner_id == clan_id)
}

pub(crate) fn clan_bid_hall(world: &World, clan_id: i32) -> Option<i32> {
    crate::game_loop::helpers::key_where(&world.clan_hall_bids, |bids| bids.contains_key(&clan_id))
}

/// Several halls can list one NPC; the lowest hall id answers.
pub(crate) fn hall_by_npc_id(world: &World, npc_id: i32) -> Option<i32> {
    world
        .clan_halls
        .values()
        .filter(|h| h.npcs.contains(&npc_id))
        .map(|h| h.id)
        .min()
}

pub(crate) const PROVISIONAL_HALL_MANAGER: i32 = 33360;

pub(crate) fn hall_of_npc(world: &World, npc: i32, npc_id: i32) -> Option<i32> {
    if npc_id == PROVISIONAL_HALL_MANAGER
        && let Some(pos) = world
            .objects
            .get_component::<data::model::components::space::Position>(&npc)
        && let Some(hall_id) = world
            .data
            .zone_data
            .zones_at(pos.x, pos.y, pos.z)
            .filter(|zn| zn.kind == ZoneKind::ClanHall)
            .map(|zn| zn.clan_hall_id)
            .find(|id| world.clan_halls.contains_key(id))
    {
        return Some(hall_id);
    }
    hall_by_npc_id(world, npc_id)
}

/// `None` when the NPC is no hall agent: callers must refuse, not treat it as
/// an unowned hall (`owner_id == 0`).
pub(crate) fn hall_ownership(world: &World, npc: i32, npc_id: i32) -> Option<(i32, i32)> {
    let hall_id = hall_of_npc(world, npc, npc_id)?;
    let owner_id = world.clan_halls.get(&hall_id).map(|h| h.owner_id)?;
    Some((owner_id, hall_id))
}

pub(crate) fn banish_others(world: &mut World, hall_id: i32) {
    let Some((owner_id, banish)) = world
        .clan_halls
        .get(&hall_id)
        .map(|h| (h.owner_id, h.banish))
    else {
        return;
    };
    let player_oids: Vec<i32> = world.in_game_player_oids().collect();
    let mut targets = Vec::new();
    for oid in player_oids {
        let Some(pos) = world
            .objects
            .get_component::<data::model::components::space::Position>(&oid)
        else {
            continue;
        };
        let hall = world
            .data
            .zone_data
            .zone_at(ZoneKind::ClanHall, pos.x, pos.y, pos.z);
        if hall.map(|zn| zn.clan_hall_id) != Some(hall_id) {
            continue;
        }
        let clan_id = clan_of_or_zero(world, oid);
        if clan_id != owner_id {
            targets.push(oid);
        }
    }
    for oid in targets {
        crate::game_loop::death::teleport_player_scattered(
            world, oid, banish.0, banish.1, banish.2,
        );
    }
}

pub(crate) fn open_close_hall_doors(world: &mut World, hall_id: i32, open: bool) {
    let doors = world
        .clan_halls
        .get(&hall_id)
        .map_or_default(|h| h.doors.clone());
    for door_id in doors {
        crate::game_loop::npc::doors::set_door_by_id(world, door_id, open);
    }
}

pub(crate) fn has_auction(world: &World, hall_id: i32) -> bool {
    world.clan_hall_bids.contains_key(&hall_id)
}

pub(crate) fn bidder_refusal(world: &World, hall_id: i32, clan_id: i32) -> Option<BidOutcome> {
    if world
        .clans
        .get(&clan_id)
        .is_none_or(|c| c.level < MIN_CLAN_LEVEL)
    {
        return Some(BidOutcome::ClanTooLow);
    }
    if owns_a_hall(world, clan_id) {
        return Some(BidOutcome::AlreadyOwnsHall);
    }
    if is_bidding_elsewhere(world, hall_id, clan_id) {
        return Some(BidOutcome::BiddingElsewhere);
    }
    None
}

pub(crate) fn place_bid(
    world: &mut World,
    hall_id: i32,
    clan_id: i32,
    amount: i64,
    now: i64,
) -> BidOutcome {
    if !world.clan_halls.contains_key(&hall_id) {
        return BidOutcome::HallUnavailable;
    }
    if let Some(refusal) = bidder_refusal(world, hall_id, clan_id) {
        return refusal;
    }
    if amount > world.cfg.character.max_adena {
        return BidOutcome::BidTooHigh;
    }
    if !has_auction(world, hall_id) {
        return BidOutcome::HallUnavailable;
    }
    if amount < highest_bid(world, hall_id) {
        return BidOutcome::BidTooLow;
    }
    if !take_clan_adena(world, clan_id, amount) {
        return BidOutcome::NotEnoughAdena;
    }
    if let Some((prev_clan, prev_amount)) = highest_bidder(world, hall_id) {
        give_clan_adena(world, prev_clan, prev_amount);
        if prev_clan != clan_id {
            crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, prev_clan);
            // A clan raising its own bid is not "outbid". The message's `$s1`
            // is the new highest bid.
            let prev_leader = world.clans.get(&prev_clan).map_or(0, |c| c.leader_id);
            crate::game_loop::helpers::send_to_player(
                world,
                prev_leader,
                network::server_packets::system_message_with(
                    network::server_packets::sm_ids::YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA,
                    &[commons::system_messages::SmParam::Long(amount)],
                ),
            );
        }
    }
    world.clan_hall_bids.entry(hall_id).or_default().insert(
        clan_id,
        ClanHallBid {
            amount,
            bid_time: now,
        },
    );
    crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
    let _ = world.db.send(DbCommand::SaveClanHallBid {
        hall_id,
        clan_id,
        bid: amount,
        bid_time: now,
    });
    BidOutcome::Accepted
}

pub(crate) fn cancel_refund(bid: i64) -> i64 {
    bid * 9 / 10
}

/// Only the highest bid is held: a cancelling highest bidder gets
/// [`cancel_refund`] back and the next bid is taken into escrow. A lower bidder
/// holds nothing, it was repaid when outbid.
pub(crate) fn cancel_bid(world: &mut World, hall_id: i32, clan_id: i32) -> bool {
    let was_highest = highest_bidder(world, hall_id).is_some_and(|(top, _)| top == clan_id);
    let Some(bid) = remove_bid(world, hall_id, clan_id) else {
        return false;
    };
    if was_highest {
        give_clan_adena(world, clan_id, cancel_refund(bid.amount));
        crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
        escrow_highest_bid(world, hall_id);
    }
    true
}

fn remove_bid(world: &mut World, hall_id: i32, clan_id: i32) -> Option<ClanHallBid> {
    let bid = world.clan_hall_bids.get_mut(&hall_id)?.remove(&clan_id)?;
    let _ = world
        .db
        .send(DbCommand::RemoveClanHallBid { hall_id, clan_id });
    Some(bid)
}

/// Bids their clans can no longer pay are dropped.
fn escrow_highest_bid(world: &mut World, hall_id: i32) {
    while let Some((clan_id, amount)) = highest_bidder(world, hall_id) {
        if take_clan_adena(world, clan_id, amount) {
            crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
            return;
        }
        remove_bid(world, hall_id, clan_id);
    }
}

pub(crate) fn finalize_auction(world: &mut World, hall_id: i32) {
    let Some((winner, _)) = highest_bidder(world, hall_id) else {
        return;
    };
    world.clan_hall_bids.remove(&hall_id);
    let _ = world.db.send(DbCommand::ClearClanHallBids { hall_id });
    set_hall_owner(world, hall_id, winner);
}

const DAY_MS: i64 = 86_400_000;
const LEASE_PERIOD_MS: i64 = 7 * DAY_MS;
const STALE_CHECK_TOLERANCE_MS: i64 = 1_000;

const FAIL_LIMIT_DAYS: i64 = 8;

pub(crate) fn set_hall_owner(world: &mut World, hall_id: i32, clan_id: i32) {
    let now = world.now_millis();
    let paid_until = {
        let Some(hall) = world.clan_halls.get_mut(&hall_id) else {
            return;
        };
        hall.owner_id = clan_id;
        if hall.paid_until == 0 {
            hall.paid_until = now + LEASE_PERIOD_MS;
        }
        hall.paid_until
    };
    let _ = world.db.send(DbCommand::SaveClanHall {
        id: hall_id,
        owner_id: clan_id,
        paid_until,
    });
    crate::game_loop::clans::broadcast_pledge_info(world, clan_id);
    arm_lease_check(world, hall_id);
}

pub(crate) fn revoke_hall(world: &mut World, hall_id: i32) {
    let previous_owner = world.clan_halls.get_mut(&hall_id).map_or(0, |hall| {
        let owner = hall.owner_id;
        hall.owner_id = 0;
        hall.paid_until = 0;
        owner
    });
    let _ = world.db.send(DbCommand::SaveClanHall {
        id: hall_id,
        owner_id: 0,
        paid_until: 0,
    });
    if previous_owner > 0 {
        crate::game_loop::clans::broadcast_pledge_info(world, previous_owner);
        let functions: Vec<i32> = world
            .clan_hall_functions
            .get(&hall_id)
            .map_or_default(|f| f.keys().copied().collect());
        for func_id in functions {
            crate::game_loop::clans::hall_function::remove_function(world, hall_id, func_id);
        }
    }
}

pub(crate) fn cost_fail_days(paid_until: i64, now: i64) -> i64 {
    if now > paid_until {
        (now - paid_until) / DAY_MS
    } else {
        0
    }
}

/// An owner already in arrears is next checked on the next whole day after
/// `paid_until`, not at once, so a restart does not charge or remind again.
pub(crate) fn arm_lease_check(world: &mut World, hall_id: i32) {
    let now = world.now_millis();
    let Some(paid_until) = world.clan_halls.get(&hall_id).map(|h| h.paid_until) else {
        return;
    };
    let fail_days = cost_fail_days(paid_until, now);
    let at = if fail_days > FAIL_LIMIT_DAYS {
        now
    } else if fail_days > 0 {
        paid_until + (fail_days + 1) * DAY_MS
    } else {
        paid_until
    };
    schedule_lease_check(world, hall_id, at - now);
}

fn schedule_lease_check(world: &mut World, hall_id: i32, delay_ms: i64) {
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(delay_ms),
        ScheduledTask::ClanHallLeaseCheck { hall_id },
    );
}

pub(crate) fn send_overdue_reminder(world: &World, clan_id: i32, player_oid: i32) {
    let now = world.now_millis();
    let Some(lease) = world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .filter(|h| cost_fail_days(h.paid_until, now) > 0 && h.id < 186)
        .map(|h| h.lease)
    else {
        return;
    };
    crate::game_loop::helpers::send_to_player(
        world,
        player_oid,
        network::server_packets::system_message_with(
            network::server_packets::sm_ids::PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW,
            &[commons::system_messages::SmParam::Int(lease.to_i32())],
        ),
    );
}

pub(crate) fn handle_lease_check(world: &mut World, hall_id: i32) {
    let now = world.now_millis();
    let Some((owner_id, paid_until, lease)) = world
        .clan_halls
        .get(&hall_id)
        .filter(|h| h.owner_id != 0)
        .map(|h| (h.owner_id, h.paid_until, h.lease))
    else {
        return;
    };
    // Queued checks cannot be withdrawn: one firing before `paid_until` belongs
    // to an earlier owner or arming, and would charge twice.
    if now + STALE_CHECK_TOLERANCE_MS < paid_until {
        return;
    }

    let can_pay = world
        .clans
        .get(&owner_id)
        .is_some_and(|c| c.warehouse.0.count_of(ADENA_ID) >= lease);

    if !can_pay {
        if cost_fail_days(paid_until, now) > FAIL_LIMIT_DAYS {
            crate::game_loop::clans::broadcast_to_clan(
                world,
                owner_id,
                &network::server_packets::system_message_with(
                    network::server_packets::sm_ids::THE_CLAN_HALL_FEE_IS_ONE_WEEK_OVERDUE_THEREFORE_THE_CLAN_HALL_OWNERSHIP_HAS_BEEN_REVOKED,
                    &[],
                ),
            );
            revoke_hall(world, hall_id);
        } else {
            crate::game_loop::clans::broadcast_to_clan(
                world,
                owner_id,
                &network::server_packets::system_message_with(
                    network::server_packets::sm_ids::PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW,
                    &[commons::system_messages::SmParam::Int(lease.to_i32())],
                ),
            );
            schedule_lease_check(world, hall_id, DAY_MS);
        }
        return;
    }

    if let Some(clan) = world.clans.get_mut(&owner_id) {
        clan.warehouse.0.remove_item(ADENA_ID, lease);
    }
    crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, owner_id);
    let new_paid_until = if let Some(hall) = world.clan_halls.get_mut(&hall_id) {
        hall.paid_until += LEASE_PERIOD_MS;
        hall.paid_until
    } else {
        return;
    };
    let _ = world.db.send(DbCommand::SaveClanHall {
        id: hall_id,
        owner_id,
        paid_until: new_paid_until,
    });
    schedule_lease_check(world, hall_id, new_paid_until - now);
}

pub(crate) fn handle_auction_end(world: &mut World) {
    let mut halls: Vec<i32> = world.clan_hall_bids.keys().copied().collect();
    halls.sort_unstable();
    for hall_id in halls {
        finalize_auction(world, hall_id);
    }
    world.clan_hall_bids.clear();
    arm_auction_end(world);
}

pub(crate) fn handle_auction_start(world: &mut World) {
    open_auctions(world);
    arm_auction_start(world);
}

pub(crate) fn open_auctions(world: &mut World) {
    let free: Vec<i32> = world
        .clan_halls
        .values()
        .filter(|h| h.owner_id == 0 && h.hall_type == ClanHallType::Auctionable)
        .map(|h| h.id)
        .collect();
    world.clan_hall_bids.retain(|id, _| free.contains(id));
    for hall_id in free {
        world.clan_hall_bids.entry(hall_id).or_default();
    }
}

pub(crate) fn schedule_weekly_close(world: &mut World) {
    open_auctions(world);
    arm_auction_start(world);
    arm_auction_end(world);
}

fn arm_auction_end(world: &mut World) {
    let now = world.now_millis();
    let end = crate::game_loop::siege::next_siege_millis(now, AUCTION_WEEKDAY, AUCTION_END_HOUR);
    world.auction_end_tick = world.tick + data::model::ticks::ms_to_ticks(end - now);
    world
        .scheduler
        .schedule(world.auction_end_tick, ScheduledTask::ClanHallAuctionEnd);
}

fn arm_auction_start(world: &mut World) {
    let now = world.now_millis();
    let start =
        crate::game_loop::siege::next_siege_millis(now, AUCTION_WEEKDAY, AUCTION_START_HOUR);
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(start - now),
        ScheduledTask::ClanHallAuctionStart,
    );
}

pub(crate) fn auction_remaining_millis(world: &World) -> i64 {
    (world.auction_end_tick.saturating_sub(world.tick) * 100).to_i64()
}

pub(crate) fn bid_count(world: &World, hall_id: i32) -> usize {
    world
        .clan_hall_bids
        .get(&hall_id)
        .map_or(0, std::collections::HashMap::len)
}

pub(crate) fn take_clan_adena(world: &mut World, clan_id: i32, amount: i64) -> bool {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return false;
    };
    if clan.warehouse.0.count_of(ADENA_ID) < amount {
        return false;
    }
    clan.warehouse.0.remove_item(ADENA_ID, amount);
    true
}

fn give_clan_adena(world: &mut World, clan_id: i32, amount: i64) {
    let Some(oid) = world.alloc_object_id() else {
        return;
    };
    let catalog = &world.data.item_data;
    if let Some(clan) = world.clans.get_mut(&clan_id) {
        clan.warehouse.0.add_item(catalog, oid, ADENA_ID, amount);
    }
}

pub(crate) fn handle_request_all_agit_info(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut ids: Vec<i32> = world.clan_halls.keys().copied().collect();
    ids.sort_unstable();
    let halls: Vec<(i32, String, String, i32)> = ids
        .into_iter()
        .filter_map(|id| world.clan_halls.get(&id))
        .map(|h| {
            let (clan, leader) = match world.clans.get(&h.owner_id).filter(|_| h.owner_id > 0) {
                Some(c) => (c.name.clone(), c.leader_name().to_string()),
                None => (String::new(), String::new()),
            };
            let kind = match h.hall_type {
                data::model::clan_hall::ClanHallType::Auctionable => 0,
                data::model::clan_hall::ClanHallType::Siegeable => 1,
                data::model::clan_hall::ClanHallType::Other => 2,
            };
            (h.id, clan, leader, kind)
        })
        .collect();
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        network::server_packets::ex_show_agit_info(&halls),
    );
}
