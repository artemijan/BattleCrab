//! `serverpackets/monsterbook`.

use super::opcodes;
use commons::network::{Field::U8, Opcode};
use commons::number::ToNumber;

/// `ExMonsterBook`: `(card, rewards taken, kills)` of each card begun.
#[must_use]
pub fn ex_monster_book(cards: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_MONSTER_BOOK.writer();
    w.write_i16(cards.len().to_i16());
    for &(card, taken, kills) in cards {
        w.write_short(card);
        w.write_byte(taken);
        w.write_i32(kills);
    }
    w.into_bytes()
}

/// `ExMonsterBookOpenResult`.
#[must_use]
pub fn ex_monster_book_open_result(open: bool) -> Vec<u8> {
    opcodes::EX_MONSTER_BOOK_OPEN_RESULT.packet(&[U8(u8::from(open))])
}
