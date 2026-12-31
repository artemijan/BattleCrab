use super::opcodes;
use commons::network::{
    Field::{I32, Str, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a flag bit of the packet"
)]
pub struct AttackHit {
    pub target_object_id: i32,
    pub damage: i32,
    pub miss: bool,
    pub crit: bool,
    pub soulshot: bool,
    /// The weapon's grade ordinal (none 0 to S 5, R 6); 0 unless a soulshot was
    /// spent on the swing.
    pub ss_grade: i32,
    /// The hit landed on a shield block or an HP-blocked target.
    pub blocked: bool,
}

fn hit_flags(hit: &AttackHit) -> i32 {
    if hit.miss {
        return 0x01;
    }
    let mut flags = if hit.crit { 0x04 } else { 0 };
    if hit.soulshot {
        flags |= 0x08;
    }
    if hit.blocked {
        flags |= 0x02;
    }
    flags
}

/// `hits` must not be empty. `soulshot_visual` is the item id of a player
/// attacker's active ruby, else sapphire, else 0.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn attack(
    attacker_object_id: i32,
    soulshot_visual: i32,
    hits: &[AttackHit],
    ax: i32,
    ay: i32,
    az: i32,
    tx: i32,
    ty: i32,
    tz: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    let Some(first) = hits.first() else {
        return Vec::new();
    };
    w.write_u8(opcodes::ATTACK);
    w.write_i32(attacker_object_id);
    w.write_i32(first.target_object_id);
    w.write_i32(soulshot_visual);
    w.write_i32(first.damage);
    w.write_i32(hit_flags(first));
    w.write_i32(first.ss_grade);
    w.write_i32(ax);
    w.write_i32(ay);
    w.write_i32(az);
    w.write_i16((hits.len() - 1).to_i16());
    for hit in &hits[1..] {
        w.write_i32(hit.target_object_id);
        w.write_i32(hit.damage);
        w.write_i32(hit_flags(hit));
        w.write_i32(hit.ss_grade);
    }
    w.write_i32(tx);
    w.write_i32(ty);
    w.write_i32(tz);
    w.into_bytes()
}

/// The client only sends `RequestRestartPoint` for a button it was told exists,
/// so a flag left false makes that restart unreachable.
#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a button of the death window"
)]
pub struct DieOptions {
    pub to_village: bool,
    pub to_clan_hall: bool,
    pub to_castle: bool,
    pub to_outpost: bool,
    pub to_fortress: bool,
    pub sweepable: bool,
    /// The fixed-resurrection button.
    pub use_feather: bool,
}

#[must_use]
pub fn die(object_id: i32, opts: DieOptions) -> Vec<u8> {
    opcodes::DIE.packet(&[
        I32(object_id),
        I32(i32::from(opts.to_village)),
        I32(i32::from(opts.to_clan_hall)),
        I32(i32::from(opts.to_castle)),
        I32(i32::from(opts.to_outpost)),
        I32(i32::from(opts.sweepable)),
        I32(i32::from(opts.use_feather)),
        I32(i32::from(opts.to_fortress)),
        I32(0),
        I32(0),
        U8(0),
        I32(0),
        I32(0),
    ])
}

pub mod wait_type {
    pub const _SITTING: i32 = 0;
    pub const _STANDING: i32 = 1;
    pub const START_FAKEDEATH: i32 = 2;
    pub const STOP_FAKEDEATH: i32 = 3;
}

#[must_use]
pub fn change_wait_type(object_id: i32, move_type: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::CHANGE_WAIT_TYPE.ints(&[object_id, move_type, x, y, z])
}

/// `static_object_id` is the object's template id, not its object id.
#[must_use]
pub fn chair_sit(object_id: i32, static_object_id: i32) -> Vec<u8> {
    opcodes::CHAIR_SIT.ints(&[object_id, static_object_id])
}

#[must_use]
pub fn revive(object_id: i32) -> Vec<u8> {
    opcodes::REVIVE.ints(&[object_id])
}

#[must_use]
pub fn auto_attack_start(object_id: i32) -> Vec<u8> {
    opcodes::AUTO_ATTACK_START.ints(&[object_id])
}

#[must_use]
pub fn auto_attack_stop(object_id: i32) -> Vec<u8> {
    opcodes::AUTO_ATTACK_STOP.ints(&[object_id])
}

#[must_use]
pub fn dice(object_id: i32, item_id: i32, number: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::DICE.ints(&[object_id, item_id, number, x, y, z])
}

pub const SOCIAL_ACTION_LEVEL_UP: i32 = 2122;
#[must_use]
pub fn social_action(object_id: i32, action_id: i32) -> Vec<u8> {
    opcodes::SOCIAL_ACTION.ints(&[object_id, action_id, 0])
}

pub mod magic_attack_info {
    pub const CRITICAL: i32 = 1;
    pub const CRITICAL_HEAL: i32 = 2;
    pub const OVERHIT: i32 = 3;
    pub const RESISTED: i32 = 6;
}

#[must_use]
pub fn ex_magic_attack_info(caster: i32, target: i32, kind: i32) -> Vec<u8> {
    opcodes::EX_MAGIC_ATTACK_INFO.ints(&[caster, target, kind])
}

#[must_use]
pub fn ex_duel_ask_start(requestor_name: &str, party_duel: i32) -> Vec<u8> {
    opcodes::EX_DUEL_ASK_START.packet(&[Str(requestor_name), I32(party_duel)])
}

#[must_use]
pub fn ex_duel_ready(party_duel: i32) -> Vec<u8> {
    opcodes::EX_DUEL_READY.ints(&[party_duel])
}

#[must_use]
pub fn ex_duel_start(party_duel: i32) -> Vec<u8> {
    opcodes::EX_DUEL_START.ints(&[party_duel])
}

#[must_use]
pub fn ex_duel_end(party_duel: i32) -> Vec<u8> {
    opcodes::EX_DUEL_END.ints(&[party_duel])
}

#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn ex_duel_update_user_info(
    name: &str,
    object_id: i32,
    class_id: i32,
    cur_hp: i32,
    max_hp: i32,
    cur_mana: i32,
    max_mana: i32,
    cur_combat: i32,
    max_combat: i32,
    level: i32,
) -> Vec<u8> {
    opcodes::EX_DUEL_UPDATE_USER_INFO.packet(&[
        Str(name),
        I32(object_id),
        I32(class_id),
        I32(level),
        I32(cur_hp),
        I32(max_hp),
        I32(cur_mana),
        I32(max_mana),
        I32(cur_combat),
        I32(max_combat),
    ])
}

#[must_use]
pub fn ex_ask_couple_action(requester: i32, action_id: i32) -> Vec<u8> {
    opcodes::EX_ASK_COUPLE_ACTION.ints(&[action_id, requester])
}

#[must_use]
pub fn ex_rotation(object_id: i32, heading: i32) -> Vec<u8> {
    opcodes::EX_ROTATION.ints(&[object_id, heading])
}
