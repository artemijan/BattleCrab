//! The clan dungeon ranking window (Java `ExDungeonRankingMyInfo`,
//! `ExDungeonRankingList`).

use commons::network::PacketWriter;

use super::opcodes;

/// One `ExDungeonRankingList` row.
pub struct InzoneRankingRow<'a> {
    pub name: &'a str,
    pub class_id: i32,
    pub race: i32,
    pub level: i32,
    /// The clan's name and level, `("", 0)` without one.
    pub clan_name: &'a str,
    pub clan_level: i32,
    pub score: i64,
    pub rank: i32,
}

/// `ExDungeonRankingMyInfo`: the asked ranking id, the score, then the rank
/// twice (now and before), 0s when unranked.
pub fn ex_inzone_ranking_my_info(ranking_id: i32, score: i64, rank: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_INZONE_RANKING_MY_INFO);
    w.write_i32(ranking_id);
    w.write_i64(score);
    let rank = rank.max(0);
    w.write_i32(rank);
    w.write_i32(rank);
    w.into_bytes()
}

/// `ExDungeonRankingList`.
pub fn ex_inzone_ranking_list(
    ranking_id: i32,
    scope: u8,
    season: u8,
    rows: &[InzoneRankingRow],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_INZONE_RANKING_LIST);
    w.write_i32(ranking_id);
    w.write_u8(scope);
    w.write_u8(season);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_sized_string(row.name);
        w.write_i32(row.class_id);
        w.write_i32(row.race);
        w.write_i32(row.level);
        w.write_sized_string(row.clan_name);
        w.write_i32(row.clan_level);
        w.write_i64(row.score);
        w.write_i32(row.rank);
        w.write_i32(0);
    }
    w.into_bytes()
}
