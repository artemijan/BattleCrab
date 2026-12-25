//! Clan-hall residence packets and the item-auction status. The castle /
//! fortress map overlay, which reads the live world, is built in
//! `game_loop::siege::residence_info`; `AgitDecoInfo` in
//! `game_loop::clans::hall_function`.

use commons::network::PacketWriter;

use super::opcodes;

/// `ExShowAgitInfo`: `(residence id, owner clan, its leader, ClanHallType)`
/// for every clan hall.
pub fn ex_show_agit_info(halls: &[(i32, String, String, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_AGIT_INFO);
    w.write_i32(halls.len() as i32);
    for (id, clan, leader, kind) in halls {
        w.write_i32(*id);
        w.write_string(clan);
        w.write_string(leader);
        w.write_i32(*kind);
    }
    w.into_bytes()
}

/// `ExItemAuctionStatus`: the auction manager's spawn point and whether its
/// auction is running.
pub fn ex_item_auction_status(pos: (i32, i32, i32), running: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ITEM_AUCTION_STATUS);
    w.write_i32(pos.0);
    w.write_i32(pos.1);
    w.write_i32(pos.2);
    w.write_i32(0);
    w.write_i16(running as i16);
    w.into_bytes()
}
