//! Grand Olympiad observer-mode packets — `ExOlympiadMode` (enter/leave the
//! spectator camera) and `ExOlympiadMatchList` (the ongoing-match picker).

use commons::network::PacketWriter;

use super::ex;
use super::opcodes::{self, EX};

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

/// `ExOlympiadInfo` (`EX_OLYMPIAD_INFO`, 0xFE:0x1FD): the window state (0
/// closed, 1 open, 2 after a match-making request) and the seconds until it
/// closes, then the game-rule type.
pub fn ex_olympiad_info(open: u8, remaining_seconds: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x1FD);
    w.write_u8(open);
    w.write_i32(remaining_seconds);
    w.write_u8(1); // GameRuleType
    w.into_bytes()
}

/// `ExOlympiadMatchMakingResult`: `kind` 1 after a match-making request, 0
/// after a cancel, then the game-rule type.
pub fn ex_olympiad_match_making_result(game_rule_type: i32, kind: u8) -> Vec<u8> {
    let mut w = ex(opcodes::EX_OLYMPIAD_MATCH_MAKING_RESULT);
    w.write_u8(kind);
    w.write_i32(game_rule_type);
    w.into_bytes()
}

/// The fields of [`ex_olympiad_record`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OlympiadRecord {
    pub points: i32,
    pub won: i32,
    pub lost: i32,
    pub remaining_weekly_matches: i32,
    pub previous_class: i32,
    pub previous_place_total: i32,
    pub previous_place: i32,
    pub previous_points: i32,
    pub previous_wins: i32,
    pub previous_loses: i32,
    pub season_year: i32,
    pub season_month: i32,
    pub in_comp_period: bool,
    pub current_cycle: i32,
    pub registered: bool,
    pub game_rule_type: i32,
}

/// `ExOlympiadRecord`: the live season's points and record, the previous
/// season's, and the window state. Java writes the counts it has no data
/// for as the constants 2, 4, 5 and 6.
pub fn ex_olympiad_record(r: &OlympiadRecord) -> Vec<u8> {
    let mut w = ex(opcodes::EX_OLYMPIAD_RECORD);
    w.write_i32(r.points);
    w.write_i32(r.won);
    w.write_i32(r.lost);
    w.write_i32(r.remaining_weekly_matches);
    w.write_i32(r.previous_class);
    w.write_i32(r.previous_place_total);
    w.write_i32(2);
    w.write_i32(r.previous_place);
    w.write_i32(4);
    w.write_i32(5);
    w.write_i32(6);
    w.write_i32(r.previous_points);
    w.write_i32(r.previous_wins);
    w.write_i32(r.previous_loses);
    w.write_i32(r.previous_place);
    w.write_i32(r.season_year);
    w.write_i32(r.season_month);
    w.write_u8(r.in_comp_period as u8);
    w.write_i32(r.current_cycle);
    w.write_u8(r.registered as u8);
    w.write_i32(r.game_rule_type);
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
