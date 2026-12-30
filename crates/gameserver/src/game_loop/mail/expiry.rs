//! Expiry: the 15-day timers and the return of unclaimed attachments to
//! the sender's warehouse.

use super::delete_message;
use crate::game_loop::helpers::send_sm_to_player as send_sm;
use crate::game_loop::items::delivery::{self, Container};
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;
use network::server_packets::sm_ids;
// ---------------------------------------------------------------------------
// Expiry — Java `MessageDeletionTaskManager`
// ---------------------------------------------------------------------------

/// `scheduleAtFixedRate(this, 10000, 10000)`: the manager sweeps every 10 s.
const SWEEP_TICKS: u64 = 100;

/// Arm the deletion timer for one message: the first 10 s sweep (counted
/// from boot, as Java's manager starts with the server) at which the time is
/// past the expiration (`currentTime > entry.getValue()`).
pub(crate) fn schedule_expiry(world: &mut World, message_id: i32) {
    let Some(m) = world.mail.get(message_id) else {
        return;
    };
    let delay_ms = (m.expiration - commons::util::now_millis() + 1).max(0);
    let due = (world.tick + ms_to_ticks(delay_ms))
        .div_ceil(SWEEP_TICKS)
        .max(1)
        * SWEEP_TICKS;
    world.scheduler.schedule(
        due,
        crate::game_loop::scheduler::ScheduledTask::MailExpire { message_id },
    );
}

/// Arm a timer for every loaded message — Java re-registers the whole table
/// with `MessageDeletionTaskManager` at boot.
pub(crate) fn schedule_all_expiries(world: &mut World) {
    let ids: Vec<i32> = world.mail.messages.keys().copied().collect();
    for id in ids {
        schedule_expiry(world, id);
    }
}

/// `ScheduledTask::MailExpire`: return any attachments to the sender and drop
/// the message. A timer that fires early (the expiration moved) re-arms.
pub(crate) fn handle_expiry(world: &mut World, message_id: i32) {
    let Some(m) = world.mail.get(message_id) else {
        return; // already gone
    };
    // `currentTime > entry.getValue()`: strictly past.
    if commons::util::now_millis() <= m.expiration {
        schedule_expiry(world, message_id);
        return;
    }
    let (sender_id, receiver_id, has_attachments) = (m.sender_id, m.receiver_id, m.has_attachments);
    let parcel = world.mail.attachments.remove(&message_id);
    // The letter's rows go before the owner's are written: a crash in between
    // must not leave the parcel in both. No `ExUnReadMailCount` here: Java
    // sends it only at login and arrival.
    delete_message(world, message_id);

    if has_attachments {
        // Java returns the items to the sender's *warehouse* — no inventory
        // capacity to fail against, and it works while they are offline.
        // System mail (sender -1: the auction house, custom mail) has no
        // sender to return to, so its items go to the **receiver's**
        // warehouse. Java bug, fixed: Java does that only for a receiver who
        // is online and otherwise drops the items; here an offline
        // receiver's warehouse rows take them.
        let owner_id = if sender_id == -1 {
            receiver_id
        } else {
            sender_id
        };
        // Java `Mail.returnToWh`.
        if let Some(parcel) = parcel {
            delivery::hand_over(world, owner_id, Container::Warehouse, &parcel);
        }
        for who in [sender_id, receiver_id] {
            send_sm(
                world,
                who,
                sm_ids::THE_MAIL_WAS_RETURNED_DUE_TO_THE_EXCEEDED_WAITING_TIME,
                &[],
            );
        }
    }
}
