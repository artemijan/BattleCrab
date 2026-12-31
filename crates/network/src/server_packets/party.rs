use super::opcodes;
use commons::network::{
    Field::{I32, I64, Str, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

#[derive(Debug, Clone)]
pub struct PartyMemberView {
    pub object_id: i32,
    pub name: String,
    pub cp: i32,
    pub max_cp: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    pub vitality: i32,
    pub level: i32,
    pub class_id: i32,
    pub race: i32,
    /// The pet comes first.
    pub summons: Vec<PartySummonView>,
}

#[derive(Debug, Clone)]
pub struct PartySummonView {
    pub object_id: i32,
    /// Sent as the template id + 1000000.
    pub npc_id: i32,
    /// 1 servitor, 2 pet.
    pub summon_type: u8,
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    pub level: i32,
}

const SUMMON_TEMPLATE_OFFSET: i32 = 1_000_000;

fn write_summons(w: &mut PacketWriter, summons: &[PartySummonView]) {
    w.write_i32(summons.len().to_i32());
    for s in summons {
        w.write_i32(s.object_id);
        w.write_i32(s.npc_id + SUMMON_TEMPLATE_OFFSET);
        w.write_u8(s.summon_type);
        w.write_string(&s.name);
        w.write_i32(s.hp);
        w.write_i32(s.max_hp);
        w.write_i32(s.mp);
        w.write_i32(s.max_mp);
        w.write_byte(s.level);
    }
}

/// Also carries the seconds the invite waits, which our client shows as a bar;
/// other clients ignore it.
#[must_use]
pub fn ask_join_party(requestor_name: &str, loot_rule_id: i32, timeout_secs: i32) -> Vec<u8> {
    opcodes::ASK_JOIN_PARTY.packet(&[Str(requestor_name), I32(loot_rule_id), I32(timeout_secs)])
}

#[must_use]
pub fn join_party(response: i32) -> Vec<u8> {
    opcodes::JOIN_PARTY.ints(&[response, 0])
}

fn write_party_member(w: &mut PacketWriter, m: &PartyMemberView) {
    w.write_i32(m.object_id);
    w.write_string(&m.name);
    w.write_i32(m.cp);
    w.write_i32(m.max_cp);
    w.write_i32(m.hp);
    w.write_i32(m.max_hp);
    w.write_i32(m.mp);
    w.write_i32(m.max_mp);
    w.write_i32(m.vitality);
    w.write_byte(m.level);
    w.write_short(m.class_id);
}

/// Lists every member except the receiver, leader first.
#[must_use]
pub fn party_small_window_all(
    leader_object_id: i32,
    loot_rule_id: i32,
    others: &[PartyMemberView],
) -> Vec<u8> {
    let mut w = opcodes::PARTY_SMALL_WINDOW_ALL.writer();
    w.write_i32(leader_object_id);
    w.write_byte(loot_rule_id);
    // The count is one byte on the wire.
    let others = &others[..others.len().min(255)];
    w.write_u8(others.len().to_u8());
    for m in others {
        write_party_member(&mut w, m);
        w.write_u8(1);
        w.write_short(m.race);
        write_summons(&mut w, &m.summons);
    }
    w.into_bytes()
}

/// The loot rule is an int here but a byte in `PartySmallWindowAll`.
#[must_use]
pub fn party_small_window_add(
    leader_object_id: i32,
    loot_rule_id: i32,
    member: &PartyMemberView,
) -> Vec<u8> {
    let mut w = opcodes::PARTY_SMALL_WINDOW_ADD.writer();
    w.write_i32(leader_object_id);
    w.write_i32(loot_rule_id);
    write_party_member(&mut w, member);
    w.write_u8(0);
    w.write_short(member.race);
    w.into_bytes()
}

#[must_use]
pub fn party_small_window_delete(object_id: i32, name: &str) -> Vec<u8> {
    opcodes::PARTY_SMALL_WINDOW_DELETE.packet(&[I32(object_id), Str(name)])
}

#[must_use]
pub fn party_small_window_delete_all() -> Vec<u8> {
    vec![opcodes::PARTY_SMALL_WINDOW_DELETE_ALL]
}

/// Plain bit values written as one short, not the reversed bit array of the
/// masked packets.
pub mod party_window_flags {
    pub const CURRENT_CP: u16 = 1;
    pub const MAX_CP: u16 = 2;
    pub const CURRENT_HP: u16 = 4;
    pub const MAX_HP: u16 = 8;
    pub const CURRENT_MP: u16 = 16;
    pub const MAX_MP: u16 = 32;
    pub const LEVEL: u16 = 64;
    pub const CLASS_ID: u16 = 128;
    pub const PARTY_SUBSTITUTE: u16 = 256;
    pub const VITALITY_POINTS: u16 = 512;
    pub const VITALS: u16 = CURRENT_CP | MAX_CP | CURRENT_HP | MAX_HP | CURRENT_MP | MAX_MP;
    pub const ALL: u16 = VITALS | LEVEL | CLASS_ID | PARTY_SUBSTITUTE | VITALITY_POINTS;
}

#[must_use]
pub fn party_small_window_update(m: &PartyMemberView, flags: u16) -> Vec<u8> {
    use party_window_flags as f;
    let mut w = opcodes::PARTY_SMALL_WINDOW_UPDATE.writer();
    w.write_i32(m.object_id);
    w.write_i16(flags.cast_signed());
    for (flag, value) in [
        (f::CURRENT_CP, m.cp),
        (f::MAX_CP, m.max_cp),
        (f::CURRENT_HP, m.hp),
        (f::MAX_HP, m.max_hp),
        (f::CURRENT_MP, m.mp),
        (f::MAX_MP, m.max_mp),
    ] {
        if flags & flag != 0 {
            w.write_i32(value);
        }
    }
    if flags & f::LEVEL != 0 {
        w.write_byte(m.level);
    }
    if flags & f::CLASS_ID != 0 {
        w.write_short(m.class_id);
    }
    if flags & f::PARTY_SUBSTITUTE != 0 {
        w.write_u8(0);
    }
    if flags & f::VITALITY_POINTS != 0 {
        w.write_i32(m.vitality);
    }
    w.into_bytes()
}

#[must_use]
pub fn party_member_position(locations: &[(i32, i32, i32, i32)]) -> Vec<u8> {
    opcodes::PARTY_MEMBER_POSITION.rows(locations, |&(object_id, x, y, z)| {
        [I32(object_id), I32(x), I32(y), I32(z)]
    })
}

#[must_use]
pub fn ex_ask_modify_party_looting(leader_name: &str, loot_rule_id: i32) -> Vec<u8> {
    opcodes::EX_ASK_MODIFY_PARTY_LOOTING.packet(&[Str(leader_name), I32(loot_rule_id)])
}

#[must_use]
pub fn ex_set_party_looting(result: i32, loot_rule_id: i32) -> Vec<u8> {
    opcodes::EX_SET_PARTY_LOOTING.ints(&[result, loot_rule_id])
}

/// `token_id` 0 clears the target's token. There is no clear-all: each sign is
/// removed by naming its target again.
#[must_use]
pub fn ex_tactical_sign(target: i32, token_id: i32) -> Vec<u8> {
    opcodes::EX_TACTICAL_SIGN.ints(&[target, token_id])
}

/// `current_template_id` is -1 in the overworld; `reuse` holds `(templateId,
/// secondsLeft)`.
#[must_use]
pub fn ex_inzone_waiting(show: bool, current_template_id: i32, reuse: &[(i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_INZONE_WAITING_INFO.writer();
    w.write_u8(u8::from(show));
    w.write_i32(current_template_id);
    w.write_rows(reuse, |&(template_id, seconds)| {
        [I32(template_id), I32(seconds)]
    });
    w.into_bytes()
}

#[must_use]
pub fn ex_party_matching_room_history(rows: &[(String, String)]) -> Vec<u8> {
    opcodes::EX_PARTY_MATCHING_ROOM_HISTORY.rows(rows, |(title, leader)| [Str(title), Str(leader)])
}

#[must_use]
pub fn ex_divide_adena_start() -> Vec<u8> {
    opcodes::EX_DIVIDE_ADENA_START.packet(&[])
}

#[must_use]
pub fn ex_divide_adena_cancel() -> Vec<u8> {
    opcodes::EX_DIVIDE_ADENA_CANCEL.packet(&[U8(0)])
}

#[must_use]
pub fn ex_divide_adena_done(
    is_party_leader: bool,
    is_cc_leader: bool,
    adena_count: i64,
    share: i64,
    member_count: i32,
    distributor: &str,
) -> Vec<u8> {
    opcodes::EX_DIVIDE_ADENA_DONE.packet(&[
        U8(u8::from(is_party_leader)),
        U8(u8::from(is_cc_leader)),
        I32(member_count),
        I64(share),
        I64(adena_count),
        Str(distributor),
    ])
}

/// `kind`: 2 servitor, 1 pet, 0 party member. `buffs` holds the displayed
/// effects only, without toggles and healing potions.
#[must_use]
pub fn party_spelled(
    kind: i32,
    object_id: i32,
    buffs: &[&data::model::skill::active_buff::ActiveBuff],
    now_tick: u64,
) -> Vec<u8> {
    let mut w = opcodes::PARTY_SPELLED.writer();
    w.write_i32(kind);
    w.write_i32(object_id);
    w.write_i32(buffs.len().to_i32());
    for buff in buffs {
        crate::enter_world::write_spelled_buff(&mut w, buff, now_tick, 0, false);
    }
    w.into_bytes()
}
