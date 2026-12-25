//! Java's transaction-request state (`Player._activeRequester` and
//! `_requestExpireTime`): the trade, friend, duel, command-channel, party-room
//! and war-surrender requests. A request lives 15 seconds on the requester's
//! side and is never timed out by a task; every reader checks the clock.
//!
//! Clan and alliance invites (Java `RequestPartner`) and party invites (Java
//! `PartyRequest`) keep their own state in `PendingPartnerRequest` and
//! `PendingRequest`.

use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::commerce::Trade;

/// Java `Player.REQUEST_TIMEOUT`, in seconds.
const REQUEST_TIMEOUT_SECONDS: u64 = 15;

fn player(world: &World, oid: i32) -> Option<&Player> {
    world.objects.get_component::<Player>(&oid)
}

/// Java `Player.isRequestExpired()`.
pub(crate) fn is_request_expired(world: &World, oid: i32) -> bool {
    player(world, oid).is_none_or(|p| p.request_expire_tick <= world.tick)
}

/// Java `Player.getActiveRequester()`: the requester, dropped on read once
/// their request has expired, unless a trade window is open.
pub(crate) fn active_requester(world: &mut World, oid: i32) -> Option<i32> {
    let requester = player(world, oid)?.active_requester?;
    if is_request_expired(world, requester) && !world.objects.has_component::<Trade>(&oid) {
        set_active_requester(world, oid, None);
        return None;
    }
    Some(requester)
}

/// Java `Player.setActiveRequester(requester)`.
pub(crate) fn set_active_requester(world: &mut World, oid: i32, requester: Option<i32>) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.active_requester = requester;
    }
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
pub(crate) fn on_transaction_request(world: &mut World, requester: i32, partner: i32) {
    start_request_clock(world, requester);
    set_active_requester(world, partner, Some(requester));
}

/// Java `Player.onTransactionResponse()`.
pub(crate) fn on_transaction_response(world: &mut World, oid: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.request_expire_tick = 0;
    }
}
