//! `serverpackets/monsterbook`.

use super::{ex, opcodes};

/// `ExMonsterBook`: `(card, rewards taken, kills)` of each card begun.
pub fn ex_monster_book(cards: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MONSTER_BOOK);
    w.write_i16(cards.len() as i16);
    for &(card, taken, kills) in cards {
        w.write_i16(card as i16);
        w.write_u8(taken as u8);
        w.write_i32(kills);
    }
    w.into_bytes()
}

/// `ExMonsterBookOpenResult`.
pub fn ex_monster_book_open_result(open: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MONSTER_BOOK_OPEN_RESULT);
    w.write_u8(u8::from(open));
    w.into_bytes()
}
