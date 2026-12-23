//! Grand Olympiad packets: the mode switch, what the arena shows of the
//! fighters, the result window, the spectators' match list and the heroes.

use commons::network::PacketWriter;

use super::opcodes::EX;

/// `ExOlympiadMode` (`EX_OLYMPIAD_MODE`, 0xFE:0x7D): `2` for a fighter, `3`
/// for a spectator, `0` out of either (the client swaps its HUD/camera).
pub fn ex_olympiad_mode(mode: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7D);
    w.write_u8(mode);
    w.into_bytes()
}

/// One hero row for [`ex_hero_list`].
pub struct HeroListRow {
    pub name: String,
    pub class_id: i32,
    pub clan_name: String,
    pub clan_crest: i32,
    pub ally_name: String,
    pub ally_crest: i32,
    pub count: i32,
}

/// `ExHeroList` (`EX_HERO_LIST`, 0xFE:0x7A): the roll of currently-crowned
/// heroes shown by the Monument of Heroes / Olympiad Manager.
pub fn ex_hero_list(heroes: &[HeroListRow]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7A);
    w.write_i32(heroes.len() as i32);
    for h in heroes {
        w.write_string(&h.name);
        w.write_i32(h.class_id);
        w.write_string(&h.clan_name);
        w.write_i32(h.clan_crest);
        w.write_string(&h.ally_name);
        w.write_i32(h.ally_crest);
        w.write_i32(h.count);
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `ExOlympiadMatchEnd` (0xFE:0x2D): the arena is no longer a combat zone.
pub fn ex_olympiad_match_end() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x2D);
    w.into_bytes()
}

/// `ExOlympiadUserInfo` (0xFE:0x7B): the HP/CP bar of one side (1 or 2).
/// `hp` and `cp` are `(current, maximum)`.
pub fn ex_olympiad_user_info(
    side: u8,
    object_id: i32,
    name: &str,
    class_id: i32,
    hp: (i32, i32),
    cp: (i32, i32),
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7B);
    w.write_u8(side);
    w.write_i32(object_id);
    w.write_string(name);
    w.write_i32(class_id);
    for (current, max) in [hp, cp] {
        w.write_i32(current);
        w.write_i32(max);
    }
    w.into_bytes()
}

/// `ExOlympiadSpelledInfo` (0xFE:0x7C): a fighter's effects, for the
/// spectators.
pub fn ex_olympiad_spelled_info(
    object_id: i32,
    buffs: &crate::model::components::skills::Buffs,
    now_tick: u64,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0x7C);
    w.write_i32(object_id);
    let shown = buffs.0.iter().filter(|b| b.on_buff_bar());
    w.write_i32(shown.clone().count() as i32);
    for buff in shown {
        write_spelled_buff(&mut w, buff, now_tick);
    }
    w.into_bytes()
}

/// One `BuffInfo` row of `ExOlympiadSpelledInfo` and `PartySpelled` (the two
/// write it the same way): display id, display level, sub-level 0, the
/// `AbnormalType` client id and `writeOptionalInt(getTime())`.
pub(super) fn write_spelled_buff(
    w: &mut PacketWriter,
    buff: &crate::model::skill::active_buff::ActiveBuff,
    now_tick: u64,
) {
    w.write_i32(buff.skill_id);
    w.write_i16(buff.skill_level as i16);
    w.write_i16(0); // sub-level
    w.write_i32(buff.abnormal_type_client_id);
    crate::network::enter_world::write_optional_int(w, buff.remaining_secs(now_tick));
}

/// One fighter's line of [`ex_olympiad_match_result`].
pub struct OlympiadResultRow {
    pub name: String,
    pub clan_name: String,
    pub clan_id: i32,
    pub class_id: i32,
    pub damage: i32,
    /// After the bout.
    pub points: i32,
    pub change: i32,
}

/// `ExOlympiadMatchResult` (`EX_RECEIVE_OLYMPIAD`, 0xFE:0xD5, type 1). `team`
/// is the side that won: 1 or 2, or 0 for neither.
pub fn ex_olympiad_match_result(
    tie: bool,
    team: i32,
    winner_name: &str,
    winner: Option<&OlympiadResultRow>,
    loser: Option<&OlympiadResultRow>,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0xD5);
    w.write_i32(1); // 0 = match list, 1 = match result
    w.write_i32(i32::from(tie));
    w.write_string(winner_name);
    let win_team = if team == 0 { 1 } else { team };
    for (team, row) in [(win_team, winner), (3 - win_team, loser)] {
        w.write_i32(team);
        w.write_i32(i32::from(row.is_some()));
        if let Some(r) = row {
            w.write_string(&r.name);
            w.write_string(&r.clan_name);
            w.write_i32(r.clan_id);
            w.write_i32(r.class_id);
            w.write_i32(r.damage);
            w.write_i32(r.points);
            w.write_i32(r.change);
            w.write_i32(0);
        }
    }
    w.into_bytes()
}

/// One ongoing match row for [`ex_olympiad_match_list`].
pub struct OlympiadMatchRow {
    /// Stadium/arena id (arena 1 = 0).
    pub arena: i32,
    pub classed: bool,
    pub player_a: String,
    pub player_b: String,
}

/// `ExOlympiadMatchList` (`EX_RECEIVE_OLYMPIAD`, 0xFE:0xD5): the list of ongoing
/// matches a spectator can jump between.
pub fn ex_olympiad_match_list(games: &[OlympiadMatchRow]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(0xD5);
    w.write_i32(0); // 0 = match list (1 = match result)
    w.write_i32(games.len() as i32);
    w.write_i32(0);
    for g in games {
        w.write_i32(g.arena);
        w.write_i32(if g.classed { 2 } else { 1 });
        w.write_i32(2); // 2 = playing, 1 = standby
        w.write_string(&g.player_a);
        w.write_string(&g.player_b);
    }
    w.into_bytes()
}
