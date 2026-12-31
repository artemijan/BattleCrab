use super::opcodes;
use commons::network::{Opcode, PacketWriter};
use commons::number::ToNumber;

/// `can_set_time`: the viewer is the leader of the owning clan. A non-empty
/// `hour_options` (the hour can still be picked) is sent instead of the fixed
/// `siege_date_secs`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn siege_info(
    castle_id: i32,
    can_set_time: bool,
    owner_id: i32,
    owner_name: &str,
    owner_leader: &str,
    owner_ally_id: i32,
    owner_ally_name: &str,
    now_secs: i32,
    siege_date_secs: i32,
    hour_options: &[i32],
) -> Vec<u8> {
    let mut w = opcodes::CASTLE_SIEGE_INFO.writer();
    w.write_i32(castle_id);
    w.write_i32(i32::from(can_set_time));
    w.write_i32(owner_id);
    if owner_id > 0 {
        w.write_string(owner_name);
        w.write_string(owner_leader);
        w.write_i32(owner_ally_id);
        w.write_string(owner_ally_name);
    } else {
        w.write_string("");
        w.write_string("");
        w.write_i32(0);
        w.write_string("");
    }
    w.write_i32(now_secs);
    if hour_options.is_empty() {
        w.write_i32(siege_date_secs);
        w.write_i32(0);
    } else {
        w.write_i32(0);
        w.write_i32(hour_options.len().to_i32());
        for &secs in hour_options {
            w.write_i32(secs);
        }
    }
    w.into_bytes()
}

fn write_roster_header(w: &mut PacketWriter, castle_id: i32, clans: usize) {
    w.write_i32(castle_id);
    w.write_i32(0);
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(clans.to_i32());
    w.write_i32(clans.to_i32());
}

fn write_roster_clan(w: &mut PacketWriter, id: i32, name: &str, leader: &str, crest_id: i32) {
    w.write_i32(id);
    w.write_string(name);
    w.write_string(leader);
    w.write_i32(crest_id);
    w.write_i32(0);
}

pub struct AttackerEntry {
    pub clan_id: i32,
    pub name: String,
    pub leader_name: String,
    pub crest_id: i32,
    pub ally_id: i32,
    pub ally_name: String,
    pub ally_crest_id: i32,
}

#[must_use]
pub fn siege_attacker_list(castle_id: i32, attackers: &[AttackerEntry]) -> Vec<u8> {
    let mut w = opcodes::CASTLE_SIEGE_ATTACKER_LIST.writer();
    write_roster_header(&mut w, castle_id, attackers.len());
    for a in attackers {
        write_roster_clan(&mut w, a.clan_id, &a.name, &a.leader_name, a.crest_id);
        w.write_i32(a.ally_id);
        w.write_string(&a.ally_name);
        w.write_string("");
        w.write_i32(a.ally_crest_id);
    }
    w.into_bytes()
}

pub struct DefenderEntry {
    pub clan_id: i32,
    pub name: String,
    pub leader_name: String,
    pub crest_id: i32,
    /// 1 owner, 2 pending defender, 3 defender.
    pub type_value: i32,
    pub ally_id: i32,
    pub ally_name: String,
    pub ally_leader_name: String,
    pub ally_crest_id: i32,
}

#[must_use]
pub fn siege_defender_list(castle_id: i32, defenders: &[DefenderEntry]) -> Vec<u8> {
    let mut w = opcodes::CASTLE_SIEGE_DEFENDER_LIST.writer();
    write_roster_header(&mut w, castle_id, defenders.len());
    for d in defenders {
        write_roster_clan(&mut w, d.clan_id, &d.name, &d.leader_name, d.crest_id);
        w.write_i32(d.type_value);
        w.write_i32(d.ally_id);
        if d.ally_id != 0 {
            w.write_string(&d.ally_name);
            w.write_string(&d.ally_leader_name);
            w.write_i32(d.ally_crest_id);
        } else {
            w.write_string("");
            w.write_string("");
            w.write_i32(0);
        }
    }
    w.into_bytes()
}

/// The side is 0 neutral, 1 light, 2 dark.
#[must_use]
pub fn ex_castle_state(castle_id: i32, side: data::model::castle::CastleSide) -> Vec<u8> {
    use data::model::castle::CastleSide;
    let mut w = opcodes::EX_CASTLE_STATE.writer();
    w.write_i32(castle_id);
    w.write_i32(match side {
        CastleSide::Neutral => 0,
        CastleSide::Light => 1,
        CastleSide::Dark => 2,
    });
    w.into_bytes()
}
