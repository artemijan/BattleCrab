//! The elemental spirit packets: ports of `serverpackets/elementalspirits`'
//! `ElementalSpiritInfo`, the `UpdateElementalSpiritPacket` family
//! (`ElementalSpiritSetTalent`, `…Absorb`, `…Extract`, `…Evolution`), the
//! absorb, extract and evolution windows, `ExElementalSpiritGetExp` and
//! `ExElementalSpiritAttackType`. The runtime flow lives in
//! `game_loop/character/elemental_spirits.rs`.

use commons::network::PacketWriter;

use super::{ex, opcodes};

/// What `AbstractElementalSpiritPacket.writeSpiritInfo` reads off a spirit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpiritView {
    pub spirit_type: i32,
    pub stage: i32,
    pub npc_id: i32,
    pub experience: i64,
    pub experience_to_next_level: i64,
    pub level: i32,
    pub max_level: i32,
    pub available_points: i32,
    pub attack_points: i32,
    pub defense_points: i32,
    pub crit_rate_points: i32,
    pub crit_damage_points: i32,
    pub max_characteristics: i32,
}

/// `writeSpiritInfo`: the next-level exp twice, the cap four times, and a
/// fixed `(2, 100)` pair at the end.
fn write_spirit_info(w: &mut PacketWriter, s: &SpiritView) {
    w.write_u8(s.stage as u8);
    w.write_i32(s.npc_id);
    w.write_i64(s.experience);
    w.write_i64(s.experience_to_next_level);
    w.write_i64(s.experience_to_next_level);
    w.write_i32(s.level);
    w.write_i32(s.max_level);
    w.write_i32(s.available_points);
    w.write_i32(s.attack_points);
    w.write_i32(s.defense_points);
    w.write_i32(s.crit_rate_points);
    w.write_i32(s.crit_damage_points);
    for _ in 0..4 {
        w.write_i32(s.max_characteristics);
    }
    w.write_u8(1); // unk
    w.write_i16(2);
    w.write_i64(100);
}

/// Port of `ElementalSpiritInfo`: `packet_type` 0 updates, 1 opens the
/// window, 2 changes the type. `None` (no spirits yet) writes three zeros.
pub fn elemental_spirit_info(packet_type: u8, spirits: Option<&[SpiritView]>) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ELEMENTAL_SPIRIT_INFO);
    let Some(spirits) = spirits else {
        w.write_u8(0);
        w.write_u8(0);
        w.write_u8(0);
        return w.into_bytes();
    };
    w.write_u8(packet_type);
    w.write_u8(spirits.len() as u8);
    for s in spirits {
        w.write_u8(s.spirit_type as u8);
        w.write_u8(1);
        write_spirit_info(&mut w, s);
    }
    // The characteristics reset's fee: 50000 adena.
    w.write_i32(1);
    w.write_i32(crate::data::item_data::ADENA_ID);
    w.write_i64(crate::data::elemental_spirit_data::TALENT_INIT_FEE);
    w.into_bytes()
}

/// `UpdateElementalSpiritPacket.writeUpdate` under `opcode`: the result and
/// the type, then, on success, the type again and the spirit (nothing more
/// when the player has none of that type).
pub fn update_elemental_spirit(
    opcode: i16,
    spirit_type: i32,
    update: bool,
    spirit: Option<&SpiritView>,
) -> Vec<u8> {
    let mut w = ex(opcode);
    w.write_u8(update as u8);
    w.write_u8(spirit_type as u8);
    if update && let Some(s) = spirit {
        w.write_u8(spirit_type as u8);
        write_spirit_info(&mut w, s);
    }
    w.into_bytes()
}

/// Port of `ExElementalSpiritAttackType`: wind is sent as 4 and earth as 8,
/// fire and water (and none) as their ids.
pub fn ex_elemental_spirit_attack_type(active: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ELEMENTAL_SPIRIT_ATTACK_TYPE);
    w.write_u8(match active {
        3 => 4,
        4 => 8,
        other => other as u8,
    });
    w.into_bytes()
}

/// Port of `ExElementalSpiritGetExp`: the spirit's exp after a gain.
pub fn ex_elemental_spirit_get_exp(spirit_type: i32, experience: i64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ELEMENTAL_SPIRIT_GET_EXP);
    w.write_u8(spirit_type as u8);
    w.write_i64(experience);
    w.into_bytes()
}

/// Port of `ElementalSpiritAbsorbInfo`: the spirit's exp and levels, then
/// each absorb item as `(id, count held, exp)`. `None` (no such spirit)
/// writes two zeros.
pub fn elemental_spirit_absorb_info(
    spirit_type: i32,
    spirit: Option<(&SpiritView, &[(i32, i32, i32)])>,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ELEMENTAL_SPIRIT_ABSORB_INFO);
    let Some((s, items)) = spirit else {
        w.write_u8(0);
        w.write_u8(0);
        return w.into_bytes();
    };
    w.write_u8(1);
    w.write_u8(spirit_type as u8);
    w.write_u8(s.stage as u8);
    w.write_i64(s.experience);
    w.write_i64(s.experience_to_next_level); // NextExp
    w.write_i64(s.experience_to_next_level); // MaxExp
    w.write_i32(s.level);
    w.write_i32(s.max_level);
    w.write_i32(items.len() as i32);
    for &(id, count, experience) in items {
        w.write_i32(id);
        w.write_i32(count);
        w.write_i32(experience);
    }
    w.into_bytes()
}

/// Port of `ElementalSpiritExtractInfo`: the adena fee, then the item and
/// amount an extraction gives, as `(fee, item, amount)`. `None` (no such
/// spirit) writes two zeros.
pub fn elemental_spirit_extract_info(
    spirit_type: i32,
    extract: Option<(i32, i32, i32)>,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ELEMENTAL_SPIRIT_EXTRACT_INFO);
    let Some((fee, item, amount)) = extract else {
        w.write_u8(0);
        w.write_u8(0);
        return w.into_bytes();
    };
    w.write_u8(spirit_type as u8);
    w.write_u8(1); // is extract ?
    w.write_u8(1); // cost count
    w.write_i32(crate::data::item_data::ADENA_ID);
    w.write_i32(fee);
    w.write_i32(item);
    w.write_i32(amount);
    w.into_bytes()
}

/// Port of `ElementalSpiritEvolutionInfo`: the spirit's npc and stage, a
/// fixed 100 chance, and the evolution cost. `None` (no such spirit) writes
/// a zero byte and a zero int.
pub fn elemental_spirit_evolution_info(
    spirit_type: i32,
    spirit: Option<(i32, i32, &[(i32, i64)])>,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_ELEMENTAL_SPIRIT_EVOLUTION_INFO);
    let Some((npc_id, stage, items)) = spirit else {
        w.write_u8(0);
        w.write_i32(0);
        return w.into_bytes();
    };
    w.write_u8(spirit_type as u8);
    w.write_i32(npc_id);
    w.write_i32(1); // unk
    w.write_i32(stage);
    w.write_f64(100.0); // chance ??
    w.write_i32(items.len() as i32);
    for &(id, count) in items {
        w.write_i32(id);
        w.write_i64(count);
    }
    w.into_bytes()
}
