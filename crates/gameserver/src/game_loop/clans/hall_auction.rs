//! Clan-hall auctions (Java `model/residences/ClanHallAuction` +
//! `ClanHallAuctionManager`) — the bid / outbid / cancel / finalize logic.
//!
//! **Escrow model** (from `ClanHallAuctioneer.processBidBypass`): only the
//! *current highest* bidder's adena is ever held. A new bid takes the bidder's
//! adena from the clan warehouse and **refunds the previous highest bidder**; so
//! at any moment exactly one clan's adena is escrowed per hall. Cancelling only
//! removes the map entry for a non-highest clan (it was already refunded when it
//! was outbid); a cancelling *highest* clan gets its bid back less the 10 % tax
//! and the next bid is escrowed in its place (see [`cancel_bid`] — Java refunds
//! nobody there). At finalize the highest bidder's held adena is consumed and it wins the hall.
//!
//! Reachable through the Clan Hall Auctioneer NPC (bid/cancel) and the weekly
//! [`ScheduledTask::ClanHallAuctionEnd`] close (finalize).
//!
//! **Which halls are up for auction** (Java `ClanHallAuctionManager.AUCTIONS`)
//! is the key set of `World.clan_hall_bids`: [`open_auctions`] gives every free
//! auctionable hall an entry (empty until someone bids), the weekly close
//! empties the map, and between the close (Wednesday 11:00) and the next start
//! (Wednesday 19:00) no hall has one.

use crate::data::item_data::ADENA_ID;
use crate::db::DbCommand;
use crate::game_loop::clans::clan_of_or_zero;
use crate::model::clan_hall::{ClanHallBid, ClanHallType};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Java `clan.getLevel() < 4`: only a clan of level 4+ may bid or cancel.
pub(crate) const MIN_CLAN_LEVEL: i32 = 4;
/// `Calendar.WEDNESDAY` in `siege::next_siege_millis`'s `Mon=0..Sun=6` numbering.
const AUCTION_WEEKDAY: u32 = 2;
/// Java `ClanHallAuctionManager`: the auctions end every Wednesday at 11:00...
const AUCTION_END_HOUR: u32 = 11;
/// ...and start again the same Wednesday at 19:00.
const AUCTION_START_HOUR: u32 = 19;

/// What the auctioneer decided about a bid (each is one Java refusal branch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BidOutcome {
    /// The bid was placed (and any previous highest bidder refunded).
    Accepted,
    /// The hall is unknown, or has no auction running.
    HallUnavailable,
    /// No clan, or a clan below level 4.
    ClanTooLow,
    /// The clan already owns a hall.
    AlreadyOwnsHall,
    /// The clan is bidding on a different hall.
    BiddingElsewhere,
    /// Over the 999.9-billion adena cap.
    BidTooHigh,
    /// Not above the current highest bid (or the minimum).
    BidTooLow,
    /// Not enough adena in the clan warehouse.
    NotEnoughAdena,
}

/// `ClanHallAuction.getHighestBid` — the top bid, or the hall's minimum when
/// there are none.
pub(crate) fn highest_bid(world: &World, hall_id: i32) -> i64 {
    let floor = world
        .clan_halls
        .get(&hall_id)
        .map(|h| h.min_bid)
        .unwrap_or(0);
    world
        .clan_hall_bids
        .get(&hall_id)
        .and_then(|b| b.values().map(|x| x.amount).max())
        .map(|top| top.max(floor))
        .unwrap_or(floor)
}

/// `ClanHallAuction.getHighestBidder` — the top bidding clan and its amount.
pub(crate) fn highest_bidder(world: &World, hall_id: i32) -> Option<(i32, i64)> {
    world
        .clan_hall_bids
        .get(&hall_id)?
        .iter()
        .max_by_key(|(_, b)| b.amount)
        .map(|(&clan_id, b)| (clan_id, b.amount))
}

/// `ClanHallAuctionManager.checkForClanBid` — is the clan bidding on some
/// *other* hall?
pub(crate) fn is_bidding_elsewhere(world: &World, hall_id: i32, clan_id: i32) -> bool {
    world
        .clan_hall_bids
        .iter()
        .any(|(&id, bids)| id != hall_id && bids.contains_key(&clan_id))
}

/// Whether this clan already owns any hall (Java `getClanHallByClan != null`).
fn owns_a_hall(world: &World, clan_id: i32) -> bool {
    world.clan_halls.values().any(|h| h.owner_id == clan_id)
}

/// The hall this clan is bidding on, if any (Java `getClanHallAuctionByClan`).
pub(crate) fn clan_bid_hall(world: &World, clan_id: i32) -> Option<i32> {
    world
        .clan_hall_bids
        .iter()
        .find(|(_, bids)| bids.contains_key(&clan_id))
        .map(|(&id, _)| id)
}

/// Java `ClanHallData.getClanHallByNpcId` — the hall whose `<npcs>` list
/// names this template id. Java walks a `ConcurrentHashMap<Integer, _>`, which
/// for these small ids comes out in ascending order, so of several halls
/// listing the id (the nine provisional halls all list the maid 33360) the
/// lowest id answers.
pub(crate) fn hall_by_npc_id(world: &World, npc_id: i32) -> Option<i32> {
    world
        .clan_halls
        .values()
        .filter(|h| h.npcs.contains(&npc_id))
        .map(|h| h.id)
        .min()
}

/// The Provisional Hall Manager — one template serving all nine provisional
/// halls, so `Npc.getClanHall()` finds its hall by zone.
pub(crate) const PROVISIONAL_HALL_MANAGER: i32 = 33360;

/// Java `Npc.getClanHall()`: for the Provisional Hall Manager, the hall of the
/// first `ClanHallZone` around the NPC whose hall exists; otherwise (and as
/// the manager's fallback) [`hall_by_npc_id`].
pub(crate) fn hall_of_npc(world: &World, npc: i32, npc_id: i32) -> Option<i32> {
    if npc_id == PROVISIONAL_HALL_MANAGER
        && let Some(pos) = world
            .objects
            .get_component::<crate::model::components::space::Position>(&npc)
        && let Some(hall_id) = world
            .data
            .zone_data
            .zones_at(pos.x, pos.y, pos.z)
            .filter(|zn| zn.kind == crate::data::zone_data::ZoneKind::ClanHall)
            .map(|zn| zn.clan_hall_id)
            .find(|id| world.clan_halls.contains_key(id))
    {
        return Some(hall_id);
    }
    hall_by_npc_id(world, npc_id)
}

/// `(owner clan id, hall id)` for the hall an agent NPC belongs to
/// ([`hall_of_npc`]).
///
/// `None` when the NPC is not a hall agent, which for a registered manager or
/// door manager should not happen — the scripts treat it as "refuse", not as
/// "unowned", because an unowned hall is `owner_id == 0` and that is a
/// different answer.
pub(crate) fn hall_ownership(world: &World, npc: i32, npc_id: i32) -> Option<(i32, i32)> {
    let hall_id = hall_of_npc(world, npc, npc_id)?;
    let owner_id = world.clan_halls.get(&hall_id).map(|h| h.owner_id)?;
    Some((owner_id, hall_id))
}

/// `ClanHall.banishOthers` — eject every player standing inside the hall who
/// isn't in the owning clan, to around the hall's banish point. Uses the `ClanHallZone`
/// (`clan_hall_at`) to decide who is inside.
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
            .get_component::<crate::model::components::space::Position>(&oid)
        else {
            continue;
        };
        if world.data.zone_data.clan_hall_at(pos.x, pos.y, pos.z) != Some(hall_id) {
            continue;
        }
        let clan_id = clan_of_or_zero(world, oid);
        if clan_id != owner_id {
            targets.push(oid);
        }
    }
    // `ResidenceZone.banishForeigners`: `teleToLocation(getBanishSpawnLoc(),
    // true)` — scattered by `MaxOffsetOnTeleport`, so the ejected do not all
    // land on one tile.
    for oid in targets {
        crate::game_loop::death::teleport_player_scattered(
            world, oid, banish.0, banish.1, banish.2,
        );
    }
}

/// `ClanHall.openCloseDoors` — open or close every door of a hall.
pub(crate) fn open_close_hall_doors(world: &mut World, hall_id: i32, open: bool) {
    let doors = world
        .clan_halls
        .get(&hall_id)
        .map(|h| h.doors.clone())
        .unwrap_or_default();
    for door_id in doors {
        crate::game_loop::npc::doors::set_door_by_id(world, door_id, open);
    }
}

/// Whether a hall has an auction running (Java `getClanHallAuctionById(id) !=
/// null`).
pub(crate) fn has_auction(world: &World, hall_id: i32) -> bool {
    world.clan_hall_bids.contains_key(&hall_id)
}

/// The refusals `processBidBypass` runs before it shows the bid form or reads
/// the amount, in Java's order: clan level, already owns a hall, bidding on
/// another hall. `None` when the clan may go on. (The clan-leader half of
/// Java's level test is the NPC handler's, being a per-player question.)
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

/// `processBidBypass` minus the leadership check (a per-player concern the NPC
/// handler does): validate, take the bidder's adena, refund the previous
/// highest, and record the bid.
pub(crate) fn place_bid(
    world: &mut World,
    hall_id: i32,
    clan_id: i32,
    amount: i64,
    now: i64,
) -> BidOutcome {
    // Java `getClanHallById(id) == null` -> return.
    if !world.clan_halls.contains_key(&hall_id) {
        return BidOutcome::HallUnavailable;
    }
    if let Some(refusal) = bidder_refusal(world, hall_id, clan_id) {
        return refusal;
    }
    if amount > world.cfg.character.max_adena {
        return BidOutcome::BidTooHigh;
    }
    // Java reads `getClanHallAuctionById(id)` here and throws on a hall that has
    // no auction (owned, not auctionable, or between Wednesday's close and
    // start); the bid simply does not happen.
    if !has_auction(world, hall_id) {
        return BidOutcome::HallUnavailable;
    }
    if amount < highest_bid(world, hall_id) {
        return BidOutcome::BidTooLow;
    }
    // Take the bid from the clan warehouse (Java `destroyItemByItemId`).
    if !take_clan_adena(world, clan_id, amount) {
        return BidOutcome::NotEnoughAdena;
    }
    // Refund the *previous* highest bidder, then record ours as the new highest.
    if let Some((prev_clan, prev_amount)) = highest_bidder(world, hall_id) {
        give_clan_adena(world, prev_clan, prev_amount);
        if prev_clan != clan_id {
            crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, prev_clan);
            // Java tells the outbid clan's leader, if online. It sends the bare
            // message id, leaving `$s1` unfilled; the new highest bid is what
            // the text asks for. A clan raising its own bid is not "outbid".
            let prev_leader = world.clans.get(&prev_clan).map_or(0, |c| c.leader_id);
            crate::game_loop::helpers::send_to_player(
                world,
                prev_leader,
                crate::network::server_packets::system_message_with(
                    crate::network::server_packets::sm_ids::YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA,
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
    // Persist the bidder's warehouse (adena moved) and the bid row.
    crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
    let _ = world.db.send(DbCommand::SaveClanHallBid {
        hall_id,
        clan_id,
        bid: amount,
        bid_time: now,
    });
    BidOutcome::Accepted
}

/// What a cancelled bid gives back: the bid less the 10 % "transaction tax"
/// the confirmation page warns of (`ClanHallAuctioneer-cancelBid.html`). Java
/// fills that page's `%myBidRemain%` with `getClanBid(clan) * 9` — nine times
/// the bid, where the text says "minus the transaction tax"; the tenth is
/// what is meant.
pub(crate) fn cancel_refund(bid: i64) -> i64 {
    bid * 9 / 10
}

/// `ClanHallAuction.removeBid` — cancel a clan's bid. Returns whether a bid
/// was removed.
///
/// **Not Java's refund rule** (round-2 audit, halls 3.10). Java only drops the
/// row: the cancelling clan, if it was the highest bidder, loses its whole
/// escrowed bid although the page promised it 90 % back, and the next-highest
/// clan — refunded in full when it was outbid — then wins the hall at the
/// weekly close without paying anything. The port keeps the escrow model
/// whole instead: only the highest bid is ever held, so
///
/// * a cancelling highest bidder gets [`cancel_refund`] back (a lower bidder
///   holds nothing: it was repaid in full when outbid);
/// * the new highest bid is then taken into escrow from its clan's warehouse,
///   exactly as if it had just been placed. A clan whose warehouse can no
///   longer cover its bid loses it — the bid-time `NotEnoughAdena` refusal —
///   and the next one down is tried.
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

/// Drop one clan's bid row, in memory and in the DB.
fn remove_bid(world: &mut World, hall_id: i32, clan_id: i32) -> Option<ClanHallBid> {
    let bid = world.clan_hall_bids.get_mut(&hall_id)?.remove(&clan_id)?;
    let _ = world
        .db
        .send(DbCommand::RemoveClanHallBid { hall_id, clan_id });
    Some(bid)
}

/// Re-establish the escrow after the highest bid went: take the new highest
/// bid from its clan's warehouse, dropping bids their clans can no longer pay.
fn escrow_highest_bid(world: &mut World, hall_id: i32) {
    while let Some((clan_id, amount)) = highest_bidder(world, hall_id) {
        if take_clan_adena(world, clan_id, amount) {
            crate::game_loop::commerce::warehouse::persist_clan_warehouse(world, clan_id);
            return;
        }
        remove_bid(world, hall_id, clan_id);
    }
}

/// `ClanHallAuction.finalizeAuctions` — the weekly close: the highest bidder
/// wins the hall (its held adena is consumed), and all bids are cleared.
pub(crate) fn finalize_auction(world: &mut World, hall_id: i32) {
    let Some((winner, _)) = highest_bidder(world, hall_id) else {
        return; // no bids — the hall stays free
    };
    world.clan_hall_bids.remove(&hall_id);
    let _ = world.db.send(DbCommand::ClearClanHallBids { hall_id });
    // `ClanHall.setOwner(clan)` — hand the hall over and start the lease clock.
    set_hall_owner(world, hall_id, winner);
}

// ---------------------------------------------------------------------------
// The lease / rental cycle (Java `ClanHall.setOwner` + `CheckPaymentTask`)
// ---------------------------------------------------------------------------

const DAY_MS: i64 = 86_400_000;
/// One rental period (Java `Duration.ofDays(7)`).
const LEASE_PERIOD_MS: i64 = 7 * DAY_MS;
/// Slack for a lease check that the tick clock fires a hair before its due
/// date (see `handle_lease_check`).
const STALE_CHECK_TOLERANCE_MS: i64 = 1_000;

/// A week overdue (Java `getCostFailDay() > 8`) and the hall is revoked.
const FAIL_LIMIT_DAYS: i64 = 8;

/// `ClanHall.setOwner(clan)`: give the hall to a clan and (re)start its lease
/// clock. A fresh owner's first rent is due in a week.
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
    // `clan.setHideoutId` + `broadcastToOnlineMembers(PledgeShowInfoUpdate)`.
    crate::game_loop::clans::broadcast_pledge_info(world, clan_id);
    arm_lease_check(world, hall_id);
}

/// `ClanHall.setOwner(null)`: revoke a hall — it returns to the free pool and its
/// lease clock stops. (The pending `ClanHallLeaseCheck` finds no owner and no-ops.)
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
        // `_owner.setHideoutId(0)`, the clan window, `removeFunctions()`.
        crate::game_loop::clans::broadcast_pledge_info(world, previous_owner);
        let functions: Vec<i32> = world
            .clan_hall_functions
            .get(&hall_id)
            .map(|f| f.keys().copied().collect())
            .unwrap_or_default();
        for func_id in functions {
            crate::game_loop::clans::hall_function::remove_function(world, hall_id, func_id);
        }
    }
}

/// Java `getCostFailDay` — whole days the rent is overdue (0 if not yet due).
pub(crate) fn cost_fail_days(paid_until: i64, now: i64) -> i64 {
    if now > paid_until {
        (now - paid_until) / DAY_MS
    } else {
        0
    }
}

/// The lease check `ClanHall.setOwner(clan)` arms, also on the boot load:
/// `failDays > 0 ? (failDays > 8 ? now : paidUntil + (failDays + 1) days) :
/// paidUntil`. An owner already in arrears keeps its daily rhythm across a
/// restart (the next check is the next whole day after `paidUntil`) instead of
/// being charged, and reminded, at every boot.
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

/// Queue a hall's lease check `delay_ms` from now (at once if not positive).
fn schedule_lease_check(world: &mut World, hall_id: i32, delay_ms: i64) {
    world.scheduler.schedule(
        world.tick + crate::model::ticks::ms_to_ticks(delay_ms),
        ScheduledTask::ClanHallLeaseCheck { hall_id },
    );
}

/// Java `EnterWorld`: a member logging in while the hall's rent is a day or
/// more overdue (`getCostFailDay() > 0`, hall id below 186) is told to bank the
/// lease.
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
        crate::network::server_packets::system_message_with(
            crate::network::server_packets::sm_ids::PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW,
            &[commons::system_messages::SmParam::Int(lease as i32)],
        ),
    );
}

/// `ClanHall.CheckPaymentTask`: charge the weekly rent from the owner's
/// warehouse. If it can't pay, retry tomorrow — unless the rent is more than a
/// week overdue, in which case the hall is revoked.
pub(crate) fn handle_lease_check(world: &mut World, hall_id: i32) {
    let now = world.now_millis();
    let Some((owner_id, paid_until, lease)) = world
        .clan_halls
        .get(&hall_id)
        .filter(|h| h.owner_id != 0)
        .map(|h| (h.owner_id, h.paid_until, h.lease))
    else {
        return; // no owner — nothing to charge
    };
    // Java cancels `_checkPaymentTask` when the hall changes hands and keeps
    // one task per owner; the port's queued checks cannot be withdrawn. Every
    // live check falls on or after `paidUntil` (the due date, a daily retry
    // past it, or `now` for an owner already in arrears), so one that fires
    // before it belongs to an earlier owner or an earlier arming: without
    // this a hall revoked and resold within the week, or re-armed by a GM,
    // charged its new owner early and then again on the due date.
    if now + STALE_CHECK_TOLERANCE_MS < paid_until {
        return;
    }

    let can_pay = world
        .clans
        .get(&owner_id)
        .is_some_and(|c| c.warehouse.0.count_of(ADENA_ID) >= lease);

    if !can_pay {
        if cost_fail_days(paid_until, now) > FAIL_LIMIT_DAYS {
            // A week overdue → ownership revoked, and Java tells the clan
            // before taking the hall (`broadcastToOnlineMembers` then
            // `setOwner(null)`), so the members learn why the hall vanished.
            crate::game_loop::clans::broadcast_to_clan(
                world,
                owner_id,
                &crate::network::server_packets::system_message_with(
                    crate::network::server_packets::sm_ids::THE_CLAN_HALL_FEE_IS_ONE_WEEK_OVERDUE_THEREFORE_THE_CLAN_HALL_OWNERSHIP_HAS_BEEN_REVOKED,
                    &[],
                ),
            );
            revoke_hall(world, hall_id);
        } else {
            // Java's daily reminder, carrying the outstanding lease so the
            // clan knows how much to bank.
            crate::game_loop::clans::broadcast_to_clan(
                world,
                owner_id,
                &crate::network::server_packets::system_message_with(
                    crate::network::server_packets::sm_ids::PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW,
                    &[commons::system_messages::SmParam::Int(lease as i32)],
                ),
            );
            schedule_lease_check(world, hall_id, DAY_MS);
        }
        return;
    }

    // Pay the rent and advance the clock a week.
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
    // Java: `schedule(new CheckPaymentTask(), _paidUntil - now)` — the plain
    // due date, not `setOwner`'s arrears formula.
    schedule_lease_check(world, hall_id, new_paid_until - now);
}

/// The weekly close (`ClanHallAuctionManager.onEnd`, Wednesday 11:00): finalize
/// every auction, leave no auction standing until the evening start, and arm
/// next week's close.
pub(crate) fn handle_auction_end(world: &mut World) {
    let mut halls: Vec<i32> = world.clan_hall_bids.keys().copied().collect();
    halls.sort_unstable();
    for hall_id in halls {
        finalize_auction(world, hall_id);
    }
    world.clan_hall_bids.clear();
    arm_auction_end(world);
}

/// The weekly start (`ClanHallAuctionManager.onStart`, Wednesday 19:00): open
/// the auctions over the halls that are free now, and arm next week's start.
pub(crate) fn handle_auction_start(world: &mut World) {
    open_auctions(world);
    arm_auction_start(world);
}

/// `ClanHallAuctionManager.onStart`: `AUCTIONS.clear()`, then one auction per
/// `getFreeAuctionableHall()`. Java's `ClanHallAuction` constructor reloads
/// that hall's bidders from the table; here the loaded bids of a hall that is
/// still on offer simply stay.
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

/// The boot half of the `ClanHallAuctionManager` constructor, run once the
/// bidders are loaded: `onStart()` at once (Java does so whenever the next
/// start is not this very instant), then both weekly timers.
pub(crate) fn schedule_weekly_close(world: &mut World) {
    open_auctions(world);
    arm_auction_start(world);
    arm_auction_end(world);
}

/// Arm the next Wednesday 11:00 close; `auction_end_tick` is what Java's
/// `getRemainingTime` reads.
fn arm_auction_end(world: &mut World) {
    let now = world.now_millis();
    let end = crate::game_loop::siege::next_siege_millis(now, AUCTION_WEEKDAY, AUCTION_END_HOUR);
    world.auction_end_tick = world.tick + crate::model::ticks::ms_to_ticks(end - now);
    world
        .scheduler
        .schedule(world.auction_end_tick, ScheduledTask::ClanHallAuctionEnd);
}

/// Arm the next Wednesday 19:00 start.
fn arm_auction_start(world: &mut World) {
    let now = world.now_millis();
    let start =
        crate::game_loop::siege::next_siege_millis(now, AUCTION_WEEKDAY, AUCTION_START_HOUR);
    world.scheduler.schedule(
        world.tick + crate::model::ticks::ms_to_ticks(start - now),
        ScheduledTask::ClanHallAuctionStart,
    );
}

/// Milliseconds until the auctions close (Java `getRemainingTime`).
pub(crate) fn auction_remaining_millis(world: &World) -> i64 {
    (world.auction_end_tick.saturating_sub(world.tick) * 100) as i64
}

/// How many clans have a standing bid on a hall (Java `getBidCount`).
pub(crate) fn bid_count(world: &World, hall_id: i32) -> usize {
    world
        .clan_hall_bids
        .get(&hall_id)
        .map(|b| b.len())
        .unwrap_or(0)
}

/// Take `amount` adena from a clan's warehouse; `false` if it hasn't enough.
fn take_clan_adena(world: &mut World, clan_id: i32, amount: i64) -> bool {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return false;
    };
    if clan.warehouse.0.count_of(ADENA_ID) < amount {
        return false;
    }
    clan.warehouse.0.remove_item(ADENA_ID, amount);
    true
}

/// Return `amount` adena to a clan's warehouse (an outbid refund).
fn give_clan_adena(world: &mut World, clan_id: i32, amount: i64) {
    let Some(oid) = world.alloc_object_id() else {
        return;
    };
    let catalog = &world.data.item_data;
    if let Some(clan) = world.clans.get_mut(&clan_id) {
        clan.warehouse.0.add_item(catalog, oid, ADENA_ID, amount);
    }
}

/// `RequestAllAgitInfo`: `ExShowAgitInfo`, every clan hall with its owner.
/// F126: Java's packet is a `STATIC_PACKET` built on first use, so the owners
/// it lists never change until a restart; this builds it on every request.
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
                crate::model::clan_hall::ClanHallType::Auctionable => 0,
                crate::model::clan_hall::ClanHallType::Siegeable => 1,
                crate::model::clan_hall::ClanHallType::Other => 2,
            };
            (h.id, clan, leader, kind)
        })
        .collect();
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        crate::network::server_packets::ex_show_agit_info(&halls),
    );
}
