//! Java's transaction-request state (`Player._activeRequester` and
//! `_requestExpireTime`): the trade, friend, duel, command-channel, party-room
//! and war-surrender requests. A request lives 15 seconds on the requester's
//! side and is never timed out by a task; every reader checks the clock.
//!
//! Java bug, fixed: `_activeRequester` is one slot for every kind of request and
//! does not say which kind is in it, so each answer packet took whatever was
//! there: a friend invite could be answered as a trade, a duel or a command
//! channel its sender never asked for. The slot here keeps the kind
//! ([`TransactionKind`]), and an answer reads it with [`requester_for`]: a
//! request of another kind is not answered and waits for its own.
//!
//! Clan and alliance invites (Java `RequestPartner`) and party invites (Java
//! `PartyRequest`) keep their own state in `PendingPartnerRequest` and
//! `PendingRequest`.

use crate::game_loop::commerce::private_store::in_store_mode;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::commerce::Trade;
use data::model::components::social::{ActiveRequest, TransactionKind};

/// Java `Player.REQUEST_TIMEOUT`, in seconds.
const REQUEST_TIMEOUT_SECONDS: u64 = 15;

fn player(world: &World, oid: i32) -> Option<&Player> {
    world.objects.get_component::<Player>(&oid)
}

/// Java `Player.isRequestExpired()`.
pub(crate) fn is_request_expired(world: &World, oid: i32) -> bool {
    player(world, oid).is_none_or(|p| p.request_expire_tick <= world.tick)
}

/// The request waiting on `oid`, dropped on read once it has expired, unless a
/// trade window is open.
fn active_request(world: &mut World, oid: i32) -> Option<ActiveRequest> {
    let request = player(world, oid)?.active_request?;
    if is_request_expired(world, request.requester) && !world.objects.has_component::<Trade>(&oid) {
        clear_active_request(world, oid);
        return None;
    }
    Some(request)
}

/// Java `Player.getActiveRequester()`: who asked, whatever they asked. For the
/// "is on another task" checks; an answer uses [`requester_for`].
pub(crate) fn active_requester(world: &mut World, oid: i32) -> Option<i32> {
    active_request(world, oid).map(|r| r.requester)
}

/// Who waits for `oid`'s answer to a request of this `kind`. A pending request
/// of another kind stays where it is.
pub(crate) fn requester_for(world: &mut World, oid: i32, kind: TransactionKind) -> Option<i32> {
    active_request(world, oid)
        .filter(|r| r.kind == kind)
        .map(|r| r.requester)
}

/// Java `Player.setActiveRequester(null)`.
pub(crate) fn clear_active_request(world: &mut World, oid: i32) {
    world.comp_edit(oid, |p: &mut Player| p.active_request = None);
}

fn pending_own_request(world: &World, oid: i32) -> bool {
    player(world, oid).is_some_and(|p| p.request_expire_tick > world.tick)
}

/// Java `Player.isProcessingRequest()`.
pub(crate) fn is_processing_request(world: &mut World, oid: i32) -> bool {
    active_requester(world, oid).is_some() || pending_own_request(world, oid)
}

/// Java `Player.isProcessingTransaction()`: a request either way, or an open
/// trade window.
pub(crate) fn is_processing_transaction(world: &mut World, oid: i32) -> bool {
    active_requester(world, oid).is_some()
        || world.objects.has_component::<Trade>(&oid)
        || pending_own_request(world, oid)
}

/// `isProcessingTransaction() || isInStoreMode()`: a request either way, a
/// trade in progress, or a shop of the player's own.
pub(crate) fn is_trading_or_in_store(world: &mut World, oid: i32) -> bool {
    is_processing_transaction(world, oid) || in_store_mode(world, oid)
}

fn start_request_clock(world: &mut World, oid: i32) {
    let until = world.tick + REQUEST_TIMEOUT_SECONDS * data::model::ticks::ms_to_ticks(1000u64);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.request_expire_tick = until;
    }
}

/// Java `Player.blockRequest()`: the request clock alone, no partner — the
/// fake-player branches, which have none.
pub(crate) fn block_request(world: &mut World, oid: i32) {
    start_request_clock(world, oid);
}

/// Java `Player.onTransactionRequest(partner)`.
pub(crate) fn on_transaction_request(
    world: &mut World,
    requester: i32,
    partner: i32,
    kind: TransactionKind,
) {
    start_request_clock(world, requester);
    if let Some(p) = world.objects.get_component_mut::<Player>(&partner) {
        p.active_request = Some(ActiveRequest { requester, kind });
    }
}

/// Java `Player.onTransactionResponse()`.
pub(crate) fn on_transaction_response(world: &mut World, oid: i32) {
    world.comp_edit(oid, |p: &mut Player| p.request_expire_tick = 0);
}
