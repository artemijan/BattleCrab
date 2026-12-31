//! Party packets (G10).

use super::opcodes;
use commons::network::{
    Field::{I32, I64, Str, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

/// The per-member fields the party-window packets write, gathered from the
/// member's components by `game_loop/party.rs`.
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
    /// The member's pet and servitors, in Java's order (pet first).
    pub summons: Vec<PartySummonView>,
}

/// One summon row inside a party-window member entry.
#[derive(Debug, Clone)]
pub struct PartySummonView {
    pub object_id: i32,
    /// Java writes `getId() + 1000000` — the client's summon-template space.
    pub npc_id: i32,
    /// `getSummonType()`: 1 = servitor, 2 = pet (as `PetSummonInfo`).
    pub summon_type: u8,
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
    pub mp: i32,
    pub max_mp: i32,
    pub level: i32,
}

/// Java's offset into the client's summon-template space.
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

/// `serverpackets/AskJoinParty`, plus the seconds the invite waits for its
/// answer: our client shows them as a bar; a client that does not know the
/// field ignores it.
#[must_use]
pub fn ask_join_party(requestor_name: &str, loot_rule_id: i32, timeout_secs: i32) -> Vec<u8> {
    opcodes::ASK_JOIN_PARTY.packet(&[Str(requestor_name), I32(loot_rule_id), I32(timeout_secs)])
}

/// `serverpackets/JoinParty` — the answer echoed to the requestor. The
/// trailing int is a field Java labels "Find me!" and does not identify;
/// written 0 there too.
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

/// `serverpackets/PartySmallWindowAll` — the receiver's full party window
/// (every member **except the receiver**, leader first).
#[must_use]
pub fn party_small_window_all(
    leader_object_id: i32,
    loot_rule_id: i32,
    others: &[PartyMemberView],
) -> Vec<u8> {
    let mut w = opcodes::PARTY_SMALL_WINDOW_ALL.writer();
    w.write_i32(leader_object_id);
    w.write_byte(loot_rule_id);
    // `AltPartyMaxMembers` may be set past what the count's byte holds.
    let others = &others[..others.len().min(255)];
    w.write_u8(others.len().to_u8());
    for m in others {
        write_party_member(&mut w, m);
        w.write_u8(1); // unused: the client drops this byte and the race
        w.write_short(m.race);
        write_summons(&mut w, &m.summons);
    }
    w.into_bytes()
}

/// `serverpackets/PartySmallWindowAdd` — one new member for existing members'
/// windows (note: loot rule is an **int** here, a byte in `…All`).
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

/// `serverpackets/PartySmallWindowDelete`.
#[must_use]
pub fn party_small_window_delete(object_id: i32, name: &str) -> Vec<u8> {
    opcodes::PARTY_SMALL_WINDOW_DELETE.packet(&[I32(object_id), Str(name)])
}

/// `serverpackets/PartySmallWindowDeleteAll`.
#[must_use]
pub fn party_small_window_delete_all() -> Vec<u8> {
    vec![opcodes::PARTY_SMALL_WINDOW_DELETE_ALL]
}

/// `PartySmallWindowUpdateType` masks — **natural** bit values written as one
/// short (`writeShort(_flags)`), NOT the reversed-array masked-packet scheme.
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
    /// The CP/HP/MP block `broadcastStatusUpdate` sends.
    pub const VITALS: u16 = CURRENT_CP | MAX_CP | CURRENT_HP | MAX_HP | CURRENT_MP | MAX_MP;
    /// `PartySmallWindowUpdate(member, true)` — every component.
    pub const ALL: u16 = VITALS | LEVEL | CLASS_ID | PARTY_SUBSTITUTE | VITALITY_POINTS;
}

/// `serverpackets/PartySmallWindowUpdate` — masked member-field refresh for
/// the other members' windows.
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

/// `serverpackets/PartyMemberPosition` — the 12 s member-location refresh.
#[must_use]
pub fn party_member_position(locations: &[(i32, i32, i32, i32)]) -> Vec<u8> {
    opcodes::PARTY_MEMBER_POSITION.rows(locations, |&(object_id, x, y, z)| {
        [I32(object_id), I32(x), I32(y), I32(z)]
    })
}

/// `serverpackets/ExAskModifyPartyLooting` — the leader wants a new loot rule.
#[must_use]
pub fn ex_ask_modify_party_looting(leader_name: &str, loot_rule_id: i32) -> Vec<u8> {
    opcodes::EX_ASK_MODIFY_PARTY_LOOTING.packet(&[Str(leader_name), I32(loot_rule_id)])
}

/// `serverpackets/ExSetPartyLooting` — the loot-rule change verdict.
#[must_use]
pub fn ex_set_party_looting(result: i32, loot_rule_id: i32) -> Vec<u8> {
    opcodes::EX_SET_PARTY_LOOTING.ints(&[result, loot_rule_id])
}

/// `serverpackets/ExTacticalSign` — put token `token_id` over `target`'s head,
/// or clear whatever token it wears with `token_id = 0`. There is no "clear
/// everything" form: each sign is removed by naming its target again.
#[must_use]
pub fn ex_tactical_sign(target: i32, token_id: i32) -> Vec<u8> {
    opcodes::EX_TACTICAL_SIGN.ints(&[target, token_id])
}

/// `ExInzoneWaiting` — the `/instancezone` re-enter window: the template id of
/// the instance the player is standing in (`-1` for the overworld) and one
/// `(templateId, secondsLeft)` pair per instance still on cooldown. Java's
/// leading byte is `!hide`: the user command always passes `hide = false`,
/// `RequestInzoneWaitingTime` passes what the client asked.
#[must_use]
pub fn ex_inzone_waiting(show: bool, current_template_id: i32, reuse: &[(i32, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_INZONE_WAITING_INFO.writer();
    w.write_u8(u8::from(show)); // !hide
    w.write_i32(current_template_id);
    w.write_rows(reuse, |&(template_id, seconds)| {
        [I32(template_id), I32(seconds)]
    });
    w.into_bytes()
}

/// `ExRequestPartyMatchingHistory`: `(title, leader)` of the last rooms.
#[must_use]
pub fn ex_party_matching_room_history(rows: &[(String, String)]) -> Vec<u8> {
    opcodes::EX_PARTY_MATCHING_ROOM_HISTORY.rows(rows, |(title, leader)| [Str(title), Str(leader)])
}

/// `ExDivideAdenaStart`: open the distributor's split window.
#[must_use]
pub fn ex_divide_adena_start() -> Vec<u8> {
    opcodes::EX_DIVIDE_ADENA_START.packet(&[])
}

/// `ExDivideAdenaCancel`: close the split window.
#[must_use]
pub fn ex_divide_adena_cancel() -> Vec<u8> {
    opcodes::EX_DIVIDE_ADENA_CANCEL.packet(&[U8(0)])
}

/// `ExDivideAdenaDone`: the split's result, as one member sees it.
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

/// `PartySpelled` (0xF4): the buff icons of a party member, or of a summon
/// for its party or owner (`EffectList.updateEffectIcons`). `kind` is Java's
/// `isServitor() ? 2 : isPet() ? 1 : 0`; `buffs` are the rows Java added
/// (displayed, not a toggle, not a healing potion). The `addSkill(Skill)`
/// list Java also writes is never filled on this dist.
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
        // Sub level 0 and the plain `getTime()`, aura or not.
        crate::enter_world::write_spelled_buff(&mut w, buff, now_tick, 0, false);
    }
    w.into_bytes()
}
