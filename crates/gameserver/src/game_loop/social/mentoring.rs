//! Mentoring, 0xD0:0xB7–0xBB: `ConfirmMenteeAdd`, `RequestMentorCancel`,
//! `RequestMentorList`, `RequestMenteeAdd` and `RequestMenteeWaitingList`.
//!
//! In Essence `ConfirmMenteeAdd.validate` returns `false` and its body is
//! commented out. So no offer is made, no contract is written to
//! `character_mentees`, and nobody is a mentor or a mentee. What is left:
//! - Declining an offer still sends both decline messages when the named
//!   mentor is online.
//! - The mentor list is type 0 with no rows.
//! - The waiting list is empty, its gathering being commented out too.
//! - An offer and a cancel do nothing.
//!
//! SKIP(census): `MentorManager`'s contracts, penalties and mentoring buffs
//! are not ported, since nothing can create a contract.

use commons::network::PacketReader;

use crate::game_loop::helpers;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// `ConfirmMenteeAdd` (0xB7): yes or no, and the mentor's name.
pub(crate) fn handle_confirm_mentee_add(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(confirmed), Some(mentor_name)) = (r.read_i32(), r.read_string()) else {
        return;
    };
    let Some(mentee) = world.player_oid(client_id) else {
        return;
    };
    let Some(mentor) = crate::game_loop::social::chat::player_by_name(world, &mentor_name) else {
        return;
    };
    // `validate` is `false`, so a yes does nothing.
    if confirmed != 0 {
        return;
    }
    let mentor_name = helpers::player_name_or_empty(world, mentor);
    let mentee_name = helpers::player_name_or_empty(world, mentee);
    helpers::send_sm_to_player(
        world,
        mentee,
        sm_ids::YOU_HAVE_DECLINED_S1_S_MENTORING_OFFER,
        &[SmParam::Text(mentor_name)],
    );
    helpers::send_sm_to_player(
        world,
        mentor,
        sm_ids::S1_HAS_DECLINED_BECOMING_YOUR_MENTEE,
        &[SmParam::Text(mentee_name)],
    );
}

/// `RequestMentorCancel` (0xB8): nobody is a mentor or a mentee.
pub(crate) fn handle_mentor_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    if r.read_i32().is_none() || r.read_string().is_none() {
        return;
    }
    let _ = world.player_oid(client_id);
}

/// `RequestMentorList` (0xB9).
pub(crate) fn handle_mentor_list(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_some() {
        helpers::send_to_client(world, client_id, sp::ex_mentor_list_empty());
    }
}

/// `RequestMenteeAdd` (0xBA): the would-be mentee's name. `validate` is
/// `false`, so no offer goes out.
pub(crate) fn handle_mentee_add(world: &mut World, client_id: u32, body: &[u8]) {
    if PacketReader::new(body).read_string().is_none() {
        return;
    }
    let _ = world.player_oid(client_id);
}

/// `RequestMenteeWaitingList` (0xBB): page and level range.
pub(crate) fn handle_mentee_waiting_list(world: &mut World, client_id: u32, body: &[u8]) {
    if PacketReader::new(body).read_i32_array::<3>().is_none() {
        return;
    }
    if world.player_oid(client_id).is_some() {
        helpers::send_to_client(world, client_id, sp::list_mentee_waiting_empty());
    }
}
