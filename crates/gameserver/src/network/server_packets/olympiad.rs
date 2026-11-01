//! Grand Olympiad observer-mode packets — `ExOlympiadMode` (enter/leave the
//! spectator camera) and `ExOlympiadMatchList` (the ongoing-match picker).

use commons::network::PacketWriter;

use super::opcodes::EX;

/// `ExOlympiadMode` (`EX_OLYMPIAD_MODE`, 0xFE:0x7D): the `OlympiadMode`
/// ordinal — 0 none, 1 blue side, 2 red side, 3 observer (the client swaps
/// its HUD/camera).
pub fn ex_olympiad_mode(mode: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7D);
    w.write_u8(mode);
    w.into_bytes()
}

/// `ExOlympiadInfo` (`EX_OLYMPIAD_INFO`, 0xFE:0x1FD): whether the competition
/// window is open and the seconds until it closes, then the game-rule type.
pub fn ex_olympiad_info(open: bool, remaining_seconds: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x1FD);
    w.write_u8(open as u8);
    w.write_i32(remaining_seconds);
    w.write_u8(1); // GameRuleType
    w.into_bytes()
}

/// One hero row for [`ex_hero_list`].
pub struct HeroListRow {
    pub name: String,
    pub class_id: i32,
    pub clan_name: String,
    pub ally_name: String,
    pub count: i32,
}

/// `ExHeroList` (`EX_HERO_LIST`, 0xFE:0x7A): the roll of currently-crowned
/// heroes shown by the Monument of Heroes / Olympiad Manager. Essence sends
/// both crests as 0 and the server id after the count.
pub fn ex_hero_list(heroes: &[HeroListRow], server_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7A);
    w.write_i32(heroes.len() as i32);
    for h in heroes {
        w.write_string(&h.name);
        w.write_i32(h.class_id);
        w.write_string(&h.clan_name);
        w.write_i32(0);
        w.write_string(&h.ally_name);
        w.write_i32(0);
        w.write_i32(h.count);
        w.write_i32(server_id);
        w.write_u8(0);
    }
    w.into_bytes()
}

/// One ongoing match row for [`ex_olympiad_match_list`].
pub struct OlympiadMatchRow {
    /// Stadium/arena id (arena 1 = 0).
    pub arena: i32,
    /// `true` once the fight is under way (else "standby").
    pub running: bool,
    pub player_a: String,
    pub player_b: String,
}

/// `ExOlympiadMatchList` (`EX_RECEIVE_OLYMPIAD`, 0xFE:0xD5): the list of ongoing
/// matches a spectator can jump between. Interlude only runs the non-classed 1v1
/// type, so every row's game type is `1`.
pub fn ex_olympiad_match_list(games: &[OlympiadMatchRow]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0xD8);
    w.write_i32(0); // 0 = match list (1 = match result)
    w.write_i32(games.len() as i32);
    w.write_i32(0);
    for g in games {
        w.write_i32(g.arena);
        w.write_i32(1); // game type: 1 = non-classed
        w.write_i32(if g.running { 2 } else { 1 }); // 2 = playing, 1 = standby
        w.write_string(&g.player_a);
        w.write_string(&g.player_b);
    }
    w.into_bytes()
}
