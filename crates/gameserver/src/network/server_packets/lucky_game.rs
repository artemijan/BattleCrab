//! The fortune-reading lucky game (Java `ExStartLuckyGame`,
//! `ExBettingLuckyGameResult`).

use commons::network::PacketWriter;

use super::opcodes;

/// `ExStartLuckyGame`: the game window, with the type's ordinal
/// (1 normal, 2 luxury) and the tickets held.
pub fn ex_start_lucky_game(game_type: i32, tickets: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_START_LUCKY_GAME);
    w.write_i32(game_type);
    w.write_i32(tickets as i32);
    w.into_bytes()
}

/// `ExBettingLuckyGameResult`: the result's client id (1 success, -1 too
/// few tickets, -2 no room), the type's ordinal, the tickets left and each
/// reward as (grade, item id, count), grade 1 common, 2 unique, 3 rare.
pub fn ex_betting_lucky_game_result(
    result: i32,
    game_type: i32,
    tickets: i32,
    rewards: &[(i32, i32, i64)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_BETTING_LUCKY_GAME_RESULT);
    w.write_i32(result);
    w.write_i32(game_type);
    w.write_i32(tickets);
    w.write_i32(rewards.len() as i32);
    for &(grade, item_id, count) in rewards {
        w.write_i32(grade);
        w.write_i32(item_id);
        w.write_i32(count as i32);
    }
    w.into_bytes()
}
