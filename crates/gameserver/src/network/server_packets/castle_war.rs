//! The castle war mercenary window's packets (`serverpackets/castlewar`).

use commons::network::PacketWriter;

use super::{ex, opcodes};

/// The castle owner's fields for [`mercenary_castle_war_castle_info`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CastleWarCastleInfo {
    pub castle_id: i32,
    pub crest_id: i32,
    pub crest_large_id: i32,
    pub clan_name: String,
    pub leader_name: String,
    pub tax_percent: i32,
    pub temp_treasury: i64,
    pub total_income: i64,
    pub next_siege_secs: i32,
}

/// `MercenaryCastleWarCastleInfo`.
pub fn mercenary_castle_war_castle_info(i: &CastleWarCastleInfo) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MERCENARY_CASTLEWAR_CASTLE_INFO);
    w.write_i32(i.castle_id);
    w.write_i32(i.crest_id);
    w.write_i32(i.crest_large_id);
    w.write_sized_string(&i.clan_name);
    w.write_sized_string(&i.leader_name);
    w.write_i32(i.tax_percent);
    w.write_i64(i.temp_treasury);
    w.write_i64(i.total_income);
    w.write_i32(i.next_siege_secs);
    w.into_bytes()
}

/// `MercenaryCastleWarCastleSiegeInfo`: `None` for an unknown castle, else
/// the owner's name and leader and the two side counts.
/// `MercenaryCastleWarCastleSiegeHudInfo`: the castle, whether its siege
/// runs, a 0, and the seconds to its start or end.
pub fn mercenary_castle_war_castle_siege_hud_info(
    castle_id: i32,
    in_progress: bool,
    seconds: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_HUD_INFO);
    w.write_i32(castle_id);
    w.write_i32(i32::from(in_progress));
    w.write_i32(0);
    w.write_i32(seconds);
    w.into_bytes()
}

pub fn mercenary_castle_war_castle_siege_info(
    castle_id: i32,
    castle: Option<(&str, &str, i32, i32)>,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_INFO);
    w.write_i32(castle_id);
    match castle {
        None => {
            w.write_i32(0);
            w.write_i32(0);
            w.write_sized_string("-");
            w.write_sized_string("-");
            w.write_i32(0);
            w.write_i32(0);
            w.write_i32(0);
        }
        Some((owner, leader, attackers, defenders)) => {
            w.write_i32(0); // seconds?
            w.write_i32(0); // crest?
            w.write_sized_string(owner);
            w.write_sized_string(leader);
            w.write_i32(0); // crest?
            w.write_i32(attackers);
            w.write_i32(defenders);
        }
    }
    w.into_bytes()
}

/// One clan row of the attacker and defender lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CastleWarClanRow {
    pub clan_id: i32,
    pub name: String,
    pub leader_name: String,
    pub crest_id: i32,
    /// `SiegeClanType` ordinal; the attacker list writes none.
    pub kind: Option<i32>,
    pub recruit: bool,
    pub reward: i32,
    pub mercenaries: i32,
    pub ally_id: i32,
    pub ally_name: String,
    pub ally_crest_id: i32,
}

fn write_clan_row(w: &mut PacketWriter, c: &CastleWarClanRow) {
    w.write_i32(c.clan_id);
    w.write_string(&c.name);
    w.write_string(&c.leader_name);
    w.write_i32(c.crest_id);
    w.write_i32(0); // time
    if let Some(kind) = c.kind {
        w.write_i32(kind);
    }
    w.write_i32(c.recruit as i32);
    // Java writes the int reward as a long.
    w.write_i64(i64::from(c.reward));
    w.write_i32(c.mercenaries);
    w.write_i64(0);
    w.write_i64(0);
    if c.ally_id != 0 {
        w.write_i32(c.ally_id);
        w.write_string(&c.ally_name);
        w.write_string("");
        w.write_i32(c.ally_crest_id);
    } else {
        w.write_i32(0);
        w.write_string("");
        w.write_string("");
        w.write_i32(0);
    }
}

fn clan_list(opcode: i16, castle_id: i32, rows: &[CastleWarClanRow]) -> Vec<u8> {
    let mut w = ex(opcode);
    w.write_i32(castle_id);
    w.write_i32(0);
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(rows.len() as i32);
    w.write_i32(rows.len() as i32);
    for row in rows {
        write_clan_row(&mut w, row);
    }
    w.into_bytes()
}

/// `MercenaryCastleWarCastleSiegeAttackerList`.
pub fn mercenary_castle_war_castle_siege_attacker_list(
    castle_id: i32,
    rows: &[CastleWarClanRow],
) -> Vec<u8> {
    clan_list(
        opcodes::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_ATTACKER_LIST,
        castle_id,
        rows,
    )
}

/// `MercenaryCastleWarCastleSiegeDefenderList`: the owner, the defenders
/// and the waiting defenders, each row with its side.
pub fn mercenary_castle_war_castle_siege_defender_list(
    castle_id: i32,
    rows: &[CastleWarClanRow],
) -> Vec<u8> {
    clan_list(
        opcodes::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_DEFENDER_LIST,
        castle_id,
        rows,
    )
}

/// One row of [`mercenary_pledge_member_list`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MercenaryMemberRow {
    pub is_self: bool,
    pub online: bool,
    pub name: String,
    pub class_id: i32,
}

/// `MercenaryPledgeMemberList`.
pub fn mercenary_pledge_member_list(
    castle_id: i32,
    clan_id: i32,
    rows: &[MercenaryMemberRow],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_PLEDGE_MERCENARY_MEMBER_LIST);
    w.write_i32(castle_id);
    w.write_i32(clan_id);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_i32(row.is_self as i32);
        w.write_i32(row.online as i32);
        w.write_sized_string(&row.name);
        w.write_i32(row.class_id);
    }
    w.into_bytes()
}
