//! Status-bar and relation packets.

use commons::network::PacketWriter;

use super::opcodes;

/// Java `StatusUpdateType` client ids used so far (grow as more stats need to
/// be pushed — regen, level-up, gear/buff changes, …). Essence renumbers
/// everything from P_ATK on one lower.
pub mod status_update_type {
    /// `StatusUpdateType.PVP_FLAG` — the purple-name flag value (0/1/2).
    pub const PVP_FLAG: u8 = 0x19;
    pub const CUR_HP: u8 = 0x09;
    pub const MAX_HP: u8 = 0x0A;
    pub const CUR_MP: u8 = 0x0B;
    pub const MAX_MP: u8 = 0x0C;
    pub const CUR_CP: u8 = 0x20;
    pub const MAX_CP: u8 = 0x21;
    /// The Essence class point gauges.
    pub const CUR_DP: u8 = 0x27;
    pub const MAX_DP: u8 = 0x28;
    pub const CUR_BP: u8 = 0x2A;
    pub const MAX_BP: u8 = 0x2B;
    pub const CUR_AP: u8 = 0x2C;
    pub const MAX_AP: u8 = 0x2D;
    pub const CUR_LP: u8 = 0x2E;
    pub const MAX_LP: u8 = 0x2F;
    pub const CUR_WP: u8 = 0x32;
    pub const MAX_WP: u8 = 0x33;
}

/// Port of `serverpackets/StatusUpdate`. `updates` is a list of
/// `(StatusUpdateType client id, value)` pairs, in the order Java's
/// `LinkedHashMap` would iterate (insertion order). `isVisible`/caster id
/// (used to tell nearby players who's responsible for the change) are scoped
/// to "not visible" — self-only updates, no known-list broadcast yet (G7).
/// Essence writes the two HP values as longs, the rest as ints.
/// `ExRegenMax(time, tickInterval, amountPerTick)` — the HP-recover potion
/// bar that `HealOverTime.onStart` shows its drinker.
pub fn ex_regen_max(time: i32, tick_interval: i32, amount_per_tick: f64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_REGEN_MAX);
    w.write_i32(1);
    w.write_i32(time);
    w.write_i32(tick_interval);
    w.write_f64(amount_per_tick);
    w.into_bytes()
}

pub fn status_update(object_id: i32, updates: &[(u8, i32)]) -> Vec<u8> {
    status_update_visible(object_id, false, updates)
}

/// [`status_update`] with Java's `_isVisible` byte, which `addUpdate` raises
/// for a playable's current HP, MP, CP, DP or BP. The caster id stays 0: no
/// caller here adds one.
pub fn status_update_visible(object_id: i32, visible: bool, updates: &[(u8, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::STATUS_UPDATE);
    w.write_i32(object_id);
    w.write_i32(0); // caster id
    w.write_u8(visible as u8);
    w.write_u8(updates.len() as u8);
    for &(kind, value) in updates {
        w.write_u8(kind);
        if kind == status_update_type::CUR_HP || kind == status_update_type::MAX_HP {
            w.write_i64(value as i64);
        } else {
            w.write_i32(value);
        }
    }
    w.into_bytes()
}

/// Port of `serverpackets/RelationChanged` in its single-relation `SEND_ONE`
/// form (`new RelationChanged(playable, relation, autoAttackable)`): tells one
/// viewer how `object_id` relates to it now — the purple-flag/attackable state
/// under the target's name. `relation` is the party/clan/war bitmask (0 in a
/// world with no clans/parties yet); `reputation` is the karma value and
/// `pvp_flag` the 0/1/2 flag byte. Essence widens the relation to a long.
pub fn relation_changed(
    object_id: i32,
    relation: i32,
    auto_attackable: bool,
    reputation: i32,
    pvp_flag: u8,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::RELATION_CHANGED);
    w.write_u8(0x02); // SEND_ONE
    w.write_i32(object_id);
    // Java's long: the i32 mask's bit 31 is `RELATION_SURVEILLANCE`, not a sign.
    w.write_i64(i64::from(relation as u32));
    w.write_u8(auto_attackable as u8);
    w.write_i32(reputation);
    w.write_u8(pvp_flag);
    w.into_bytes()
}

/// `new RelationChanged()` + `addRelation(...)` rows: `SEND_MULTI`, a short
/// count, then each row as the single form writes it. Rows are
/// `(object id, relation, auto-attackable, reputation, pvp flag)`.
pub fn relation_changed_multi(rows: &[(i32, i32, bool, i32, u8)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::RELATION_CHANGED);
    w.write_u8(0x04); // SEND_MULTI
    w.write_i16(rows.len() as i16);
    for &(object_id, relation, auto_attackable, reputation, pvp_flag) in rows {
        w.write_i32(object_id);
        w.write_i64(i64::from(relation as u32));
        w.write_u8(auto_attackable as u8);
        w.write_i32(reputation);
        w.write_u8(pvp_flag);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExItemScore` — the Combat Power total, then its
/// item, relic, relic collection, Aden Lab, ensoul and bless parts. The Aden
/// Lab and blessing are not ported, so those parts are 0.
pub fn ex_item_score(cp: &crate::model::components::stats::CombatPower) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_ITEM_SCORE);
    w.write_i32(cp.total());
    w.write_i32(cp.item);
    w.write_i32(cp.relic_effect);
    w.write_i32(cp.relic_collection);
    w.write_i32(cp.aden_lab);
    w.write_i32(cp.ensoul);
    w.write_i32(0);
    w.into_bytes()
}
