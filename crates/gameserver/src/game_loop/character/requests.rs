//! A request lives 15 seconds on the requester's side; no task times it out,
//! every reader checks the clock. All kinds share one slot, so an answer must
//! read only its own kind through [`requester_for`].

use crate::game_loop::commerce::private_store::in_store_mode;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::commerce::Trade;
use data::model::components::social::{ActiveRequest, TransactionKind};

const REQUEST_TIMEOUT_SECONDS: u64 = 15;

fn player(world: &World, oid: i32) -> Option<&Player> {
    world.objects.get_component::<Player>(&oid)
}

pub(crate) fn is_request_expired(world: &World, oid: i32) -> bool {
    player(world, oid).is_none_or(|p| p.request_expire_tick <= world.tick)
}

/// An expired request is dropped when read, unless a trade window is open.
fn active_request(world: &mut World, oid: i32) -> Option<ActiveRequest> {
    let request = player(world, oid)?.active_request?;
    if is_request_expired(world, request.requester) && !world.objects.has_component::<Trade>(&oid) {
        clear_active_request(world, oid);
        return None;
    }
    Some(request)
}

/// For "is busy" checks only; an answer uses [`requester_for`].
pub(crate) fn active_requester(world: &mut World, oid: i32) -> Option<i32> {
    active_request(world, oid).map(|r| r.requester)
}

pub(crate) fn requester_for(world: &mut World, oid: i32, kind: TransactionKind) -> Option<i32> {
    active_request(world, oid)
        .filter(|r| r.kind == kind)
        .map(|r| r.requester)
}

pub(crate) fn clear_active_request(world: &mut World, oid: i32) {
    world.comp_edit(oid, |p: &mut Player| p.active_request = None);
}

fn pending_own_request(world: &World, oid: i32) -> bool {
    player(world, oid).is_some_and(|p| p.request_expire_tick > world.tick)
}

pub(crate) fn is_processing_request(world: &mut World, oid: i32) -> bool {
    active_requester(world, oid).is_some() || pending_own_request(world, oid)
}

pub(crate) fn is_processing_transaction(world: &mut World, oid: i32) -> bool {
    active_requester(world, oid).is_some()
        || world.objects.has_component::<Trade>(&oid)
        || pending_own_request(world, oid)
}

pub(crate) fn is_trading_or_in_store(world: &mut World, oid: i32) -> bool {
    is_processing_transaction(world, oid) || in_store_mode(world, oid)
}

fn start_request_clock(world: &mut World, oid: i32) {
    let until = world.tick + REQUEST_TIMEOUT_SECONDS * data::model::ticks::ms_to_ticks(1000u64);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.request_expire_tick = until;
    }
}

pub(crate) fn block_request(world: &mut World, oid: i32) {
    start_request_clock(world, oid);
}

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

pub(crate) fn on_transaction_response(world: &mut World, oid: i32) {
    world.comp_edit(oid, |p: &mut Player| p.request_expire_tick = 0);
}
