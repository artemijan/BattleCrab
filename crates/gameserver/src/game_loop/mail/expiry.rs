use super::delete_message;
use crate::game_loop::helpers::send_sm_to_player as send_sm;
use crate::game_loop::items::delivery::{self, Container};
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;
use network::server_packets::sm_ids;

const SWEEP_TICKS: u64 = 100;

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

pub(crate) fn schedule_all_expiries(world: &mut World) {
    let ids: Vec<i32> = world.mail.messages.keys().copied().collect();
    for id in ids {
        schedule_expiry(world, id);
    }
}

pub(crate) fn handle_expiry(world: &mut World, message_id: i32) {
    let Some(m) = world.mail.get(message_id) else {
        return;
    };
    if commons::util::now_millis() <= m.expiration {
        schedule_expiry(world, message_id);
        return;
    }
    let (sender_id, receiver_id, has_attachments) = (m.sender_id, m.receiver_id, m.has_attachments);
    let parcel = world.mail.attachments.remove(&message_id);
    // The letter's rows go before the owner's are written: a crash in between
    // must not leave the parcel in both.
    delete_message(world, message_id);

    if has_attachments {
        // Items return to the sender's warehouse. System mail (sender -1) has
        // no sender, so they go to the receiver's warehouse, online or not.
        let owner_id = if sender_id == -1 {
            receiver_id
        } else {
            sender_id
        };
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
