//! Clan-hall residence packets and the item-auction status. The castle /
//! fortress map overlay, which reads the live world, is built in
//! `game_loop::siege::residence_info`; `AgitDecoInfo` in
//! `game_loop::clans::hall_function`.

use super::opcodes;
use commons::network::{
    Field::{I16, I32, Str},
    Opcode,
};

/// `ExShowAgitInfo`: `(residence id, owner clan, its leader, ClanHallType)`
/// for every clan hall.
#[must_use]
pub fn ex_show_agit_info(halls: &[(i32, String, String, i32)]) -> Vec<u8> {
    opcodes::EX_SHOW_AGIT_INFO.rows(halls, |(id, clan, leader, kind)| {
        [I32(*id), Str(clan), Str(leader), I32(*kind)]
    })
}

/// `ExItemAuctionStatus`: the auction manager's spawn point and whether its
/// auction is running.
#[must_use]
pub fn ex_item_auction_status(pos: (i32, i32, i32), running: bool) -> Vec<u8> {
    opcodes::EX_ITEM_AUCTION_STATUS.packet(&[
        I32(pos.0),
        I32(pos.1),
        I32(pos.2),
        I32(0),
        I16(i16::from(running)),
    ])
}
