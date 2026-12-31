//! Status-bar and relation packets.

use commons::network::PacketWriter;

use super::opcodes;

/// Java `StatusUpdateType` client ids used so far (grow as more stats need to
/// be pushed — regen, level-up, gear/buff changes, …).
pub mod status_update_type {
    /// `StatusUpdateType.PVP_FLAG` — the purple-name flag value (0/1/2).
    pub const PVP_FLAG: u8 = 0x1A;
    pub const CUR_HP: u8 = 0x09;
    pub const MAX_HP: u8 = 0x0A;
    pub const CUR_MP: u8 = 0x0B;
    pub const MAX_MP: u8 = 0x0C;
    pub const CUR_CP: u8 = 0x21;
    pub const MAX_CP: u8 = 0x22;
}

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

/// Port of `serverpackets/StatusUpdate`. `updates` is a list of
/// `(StatusUpdateType client id, value)` pairs, in the order Java's
/// `LinkedHashMap` would iterate (insertion order).
///
/// `playable` is Java's `object.isPlayable()`: for a player or a summon, any
/// `CUR_HP`/`CUR_MP`/`CUR_CP` entry makes the update *visible* (`_isVisible`),
/// and only a visible update carries the caster id (`addCaster`, which the
/// heal effects pass as `broadcastStatusUpdate(effector)`) — that pair is what
/// draws the floating "+HP" over a healed target. `caster` is 0 for none.
pub fn status_update(
    object_id: i32,
    playable: bool,
    caster: i32,
    updates: &[(u8, i32)],
) -> Vec<u8> {
    use status_update_type::{CUR_CP, CUR_HP, CUR_MP};
    let visible = playable
        && updates
            .iter()
            .any(|&(kind, _)| matches!(kind, CUR_HP | CUR_MP | CUR_CP));
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::STATUS_UPDATE);
    w.write_i32(object_id);
    w.write_i32(if visible { caster } else { 0 });
    w.write_u8(u8::from(visible));
    w.write_u8(updates.len() as u8);
    for &(kind, value) in updates {
        w.write_u8(kind);
        w.write_i32(value);
    }
    w.into_bytes()
}

/// One `RelationChanged.Relation` entry: how a playable relates to the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relation {
    pub object_id: i32,
    pub relation: i32,
    pub auto_attackable: bool,
    pub reputation: i32,
    pub pvp_flag: u8,
}

fn write_relation(w: &mut PacketWriter, r: &Relation) {
    w.write_i32(r.object_id);
    w.write_i32(r.relation);
    w.write_u8(r.auto_attackable as u8);
    w.write_i32(r.reputation);
    w.write_u8(r.pvp_flag);
}

/// `new RelationChanged()` + `addRelation` per playable — the `SEND_MULTI`
/// form `Player.sendInfo`, `broadcastRelationChanged` and `updatePvPFlag` use
/// for a player and its summons in one packet. The caller leaves out an
/// invisible playable (`addRelation`'s `isInvisible()` skip).
pub fn relation_changed_multi(relations: &[Relation]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::RELATION_CHANGED);
    w.write_u8(0x04); // SEND_MULTI
    w.write_i16(relations.len() as i16);
    for r in relations {
        write_relation(&mut w, r);
    }
    w.into_bytes()
}

/// Port of `serverpackets/RelationChanged` in its single-relation `SEND_ONE`
/// form (`new RelationChanged(playable, relation, autoAttackable)`): tells one
/// viewer how `object_id` relates to it now — the purple-flag/attackable state
/// under the target's name. `relation` is the party/clan/war bitmask (0 in a
/// world with no clans/parties yet); `reputation` is the karma value and
/// `pvp_flag` the 0/1/2 flag byte.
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
    write_relation(
        &mut w,
        &Relation {
            object_id,
            relation,
            auto_attackable,
            reputation,
            pvp_flag,
        },
    );
    w.into_bytes()
}

/// Port of `serverpackets/ExBrPremiumState` — a player's premium flag.
pub fn ex_br_premium_state(object_id: i32, premium: bool) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_BR_PREMIUM_STATE);
    w.write_i32(object_id);
    w.write_u8(u8::from(premium));
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java `StatusUpdate.addUpdate`: a playable's HP/MP/CP change is
    /// *visible* and carries the caster (`addCaster`, the healer); anything
    /// else — a level, a door's HP, an NPC — writes caster 0 and visible 0.
    #[test]
    fn status_update_marks_a_playables_vitals_visible_with_the_caster() {
        let healed = status_update(7, true, 9, &[(status_update_type::CUR_HP, 500)]);
        assert_eq!(healed[0], opcodes::STATUS_UPDATE);
        assert_eq!(i32::from_le_bytes(healed[1..5].try_into().unwrap()), 7);
        assert_eq!(
            i32::from_le_bytes(healed[5..9].try_into().unwrap()),
            9,
            "caster"
        );
        assert_eq!(healed[9], 1, "visible");
        assert_eq!(healed[10], 1, "one entry");

        let flag = status_update(7, true, 9, &[(status_update_type::PVP_FLAG, 1)]);
        assert_eq!((&flag[5..9], flag[9]), (&[0u8; 4][..], 0), "not a vital");

        let npc = status_update(8, false, 9, &[(status_update_type::CUR_HP, 500)]);
        assert_eq!((&npc[5..9], npc[9]), (&[0u8; 4][..], 0), "not a playable");
    }

    /// `SEND_MULTI` (0x04): a short count, then one entry per playable — the
    /// form `Player.sendInfo` sends for a player and its summons.
    #[test]
    fn relation_changed_multi_lists_every_entry() {
        let first = Relation {
            object_id: 1,
            relation: 0x80,
            auto_attackable: true,
            reputation: -5,
            pvp_flag: 1,
        };
        let second = Relation {
            object_id: 2,
            ..first
        };
        let pkt = relation_changed_multi(&[first, second]);
        assert_eq!((pkt[0], pkt[1]), (opcodes::RELATION_CHANGED, 0x04));
        assert_eq!(i16::from_le_bytes(pkt[2..4].try_into().unwrap()), 2);
        assert_eq!(pkt.len(), 4 + 2 * 14);
        let one = relation_changed(1, 0x80, true, -5, 1);
        assert_eq!(pkt[4..18], one[2..], "each entry is the SEND_ONE body");
        assert_eq!(i32::from_le_bytes(pkt[18..22].try_into().unwrap()), 2);
    }
}
