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

/// `ExOlympiadUserInfo` (`EX_OLYMPIAD_USER_INFO`, 0xFE:0x7B): one fighter's
/// HUD row. Built from a live player, or from the participant's snapshot when
/// the player is gone (`0/100` vitals, the base class).
pub struct OlympiadUserInfo<'a> {
    pub side: i32,
    pub object_id: i32,
    pub name: &'a str,
    pub class_id: i32,
    pub cur_hp: i32,
    pub max_hp: i32,
    pub cur_cp: i32,
    pub max_cp: i32,
}

pub fn ex_olympiad_user_info(u: &OlympiadUserInfo) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7B);
    w.write_u8(u.side as u8);
    w.write_i32(u.object_id);
    w.write_string(u.name);
    w.write_i32(u.class_id);
    w.write_i32(u.cur_hp);
    w.write_i32(u.max_hp);
    w.write_i32(u.cur_cp);
    w.write_i32(u.max_cp);
    w.into_bytes()
}

/// `ExOlympiadMatchEnd` (`EX_OLYMPIAD_MATCH_END`, 0xFE:0x2D): no body.
pub fn ex_olympiad_match_end() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x2D);
    w.into_bytes()
}

/// One row of [`ex_olympiad_match_result`] (Java `OlympiadInfo`). Its own
/// current/diff points are carried but not written: every row shows the
/// recipient's.
pub struct OlympiadInfoRow {
    pub name: String,
    pub clan_name: String,
    pub clan_id: i32,
    pub class_id: i32,
    pub damage: i32,
    pub current_points: i32,
    pub diff_points: i32,
}

/// `ExOlympiadMatchResult` (`EX_GFX_OLYMPIAD`, 0xFE:0xD8, type 1). `win_team`
/// 0 is written as 1, and the losing team is 2 unless the winner is 2. Every
/// row carries `current_points`/`diff_points`, the recipient's own (Java
/// quirk). `winners` must not be empty: Java reads its first name.
#[allow(clippy::too_many_arguments)]
pub fn ex_olympiad_match_result(
    tie: bool,
    win_team: i32,
    winners: &[OlympiadInfoRow],
    losers: &[OlympiadInfoRow],
    rounds: (u8, u8, u8),
    current_points: i32,
    diff_points: i32,
) -> Vec<u8> {
    let (win_team, lose_team) = match win_team {
        2 => (2, 1),
        0 => (1, 2),
        w => (w, 2),
    };
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0xD8);
    w.write_i32(1); // match result
    w.write_i32(i32::from(tie));
    w.write_string(&winners[0].name);
    w.write_i32(win_team);
    for (team, list) in [(None, winners), (Some(lose_team), losers)] {
        if let Some(t) = team {
            w.write_i32(t);
        }
        w.write_i32(list.len() as i32);
        for r in list {
            w.write_string(&r.name);
            w.write_string(&r.clan_name);
            w.write_i32(r.clan_id);
            w.write_i32(r.class_id);
            w.write_i64(i64::from(r.damage));
            w.write_i32(current_points);
            w.write_i32(diff_points);
            w.write_i32(0);
        }
    }
    w.write_u8(rounds.0);
    w.write_u8(rounds.1);
    w.write_u8(rounds.2);
    w.write_i32(15); // bonus reward
    w.write_i32(0); // bonus reward for the loser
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

/// `ExOlympiadSpelledInfo` (`EX_OLYMPIAD_SPELLED_INFO`, 0xFE:0x7C): a fighter's
/// displayed buffs for the observers — the `AbnormalStatusUpdate` rows with
/// the remaining time as an optional int (`-1` for an aura or a permanent
/// one). Java counts only the in-use infos it writes, which is every listed
/// one here.
pub fn ex_olympiad_spelled_info(
    object_id: i32,
    buffs: &crate::model::components::skills::Buffs,
    now_tick: u64,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7C);
    w.write_i32(object_id);
    let shown: Vec<_> = buffs
        .0
        .iter()
        .filter(|b| !b.passive && b.displayed)
        .collect();
    w.write_i32(shown.len() as i32);
    for b in shown {
        w.write_i32(b.skill_id);
        w.write_i16(b.skill_level as i16);
        w.write_i16(0); // sub level
        w.write_i32(b.abnormal_type_client_id);
        let time = if b.expires_at_tick == u64::MAX {
            -1
        } else {
            (b.expires_at_tick.saturating_sub(now_tick) / 10) as i32
        };
        // `writeOptionalInt`.
        if time >= i16::MAX as i32 {
            w.write_i16(i16::MAX);
            w.write_i32(time);
        } else {
            w.write_i16(time as i16);
        }
    }
    w.into_bytes()
}
