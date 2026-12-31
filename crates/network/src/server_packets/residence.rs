use super::opcodes;
use commons::network::{
    Field::{I16, I32, Str},
    Opcode,
};

/// `(residence id, owner clan, its leader, hall type)` for every clan hall.
#[must_use]
pub fn ex_show_agit_info(halls: &[(i32, String, String, i32)]) -> Vec<u8> {
    opcodes::EX_SHOW_AGIT_INFO.rows(halls, |(id, clan, leader, kind)| {
        [I32(*id), Str(clan), Str(leader), I32(*kind)]
    })
}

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
