//! Castle / fortress residence packets — the world map's ownership overlay.
//! Ported from `serverpackets/{ExShowCastleInfo,ExShowFortressInfo}`.
//!
//! The castle overlay carries live data: owner, tax, siege schedule and side.
//! The **fortress** overlay is still the static all-unowned list, and that is
//! not a deferral — fort sieges are an explicit scope-out (`docs/SCOPE.md`:
//! off-chronicle for this build), so no fort on this dist
//! can ever have an owner. The wire shape matches a fresh Java DB.

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::castle::TaxType;
use crate::world::World;

/// Port of `serverpackets/ExShowCastleInfo` — per castle: id, owner clan
/// name, buy-tax percent, siege date (epoch seconds), siege-in-progress and
/// castle-side bytes.
///
/// Java iterates `CastleManager.getCastles()`, so the count and order are the
/// server's castle list rather than a hard-coded 1..=9 range — this port's
/// `world.castles` is that list.
///
/// Two details worth keeping: the owner name is looked up through the clan
/// table and Java writes an **empty string** (with a warning) when the id has
/// no clan behind it, so a dangling owner id must not drop the entry or shift
/// the fields after it; and the siege date goes out in **seconds**, not the
/// milliseconds it is stored in.
pub fn ex_show_castle_info(world: &World) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_CASTLE_INFO);
    w.write_i32(world.castles.len() as i32);
    for castle in &world.castles {
        w.write_i32(castle.id);
        // `ClanTable.getClan(castle.getOwnerId()).getName()`, via the clan's
        // own `castle_id` back-reference. Java's else-branch writes "" rather
        // than skipping, so an ownerless castle still occupies its slot.
        let owner = world
            .clans
            .values()
            .find(|c| c.castle_id == castle.id)
            .map(|c| c.name.as_str())
            .unwrap_or("");
        w.write_string(owner);
        w.write_i32(crate::game_loop::siege::treasury::tax_percent(
            world,
            castle.id,
            TaxType::Buy,
        ));
        // `getSiegeDate().getTimeInMillis() / 1000`.
        w.write_i32((castle.siege_date / 1000) as i32);
        w.write_u8(u8::from(
            world.sieges.get(&castle.id).is_some_and(|s| s.in_progress),
        ));
        w.write_u8(castle.side as u8);
    }
    w.into_bytes()
}

/// `ExShowSeedMapInfo.STATIC_PACKET` (0xFE:0xA2): two seeds, Destruction
/// with sysmsg 2771 (Java's `2770 + 1`, the state manager commented out)
/// and Infinity with 2766.
pub fn ex_show_seed_map_info() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_SEED_MAP_INFO);
    for v in [2, 1, 2771, 2, 2766] {
        w.write_i32(v);
    }
    w.into_bytes()
}

/// `ExShowAgitInfo` (0xFE:0x16): per hall in `ClanHallData`'s map order, the
/// residence id, the owner clan's name and leader's name ("" unowned), and
/// the hall type's client value. Java dereferences the owner's clan without
/// a check (a missing one throws in the static initialiser); "" is written.
pub fn ex_show_agit_info(world: &World) -> Vec<u8> {
    let order = crate::data::pet_data::java_hash_order(world.clan_halls.keys().copied().collect());
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_AGIT_INFO);
    w.write_i32(order.len() as i32);
    for id in order {
        let hall = &world.clan_halls[&id];
        let owner = (hall.owner_id > 0)
            .then(|| world.clans.get(&hall.owner_id))
            .flatten();
        w.write_i32(id);
        w.write_string(owner.map_or("", |c| c.name.as_str()));
        w.write_string(owner.map_or("", |c| c.leader_name()));
        w.write_i32(hall.hall_type.client_val());
    }
    w.into_bytes()
}

/// `ExShowFortressInfo` (0xFE:0x15): per fortress, its id, the owner
/// clan's name, whether its siege runs, and the seconds it has been owned.
pub fn ex_show_fortress_info(forts: &[(i32, String, bool, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_INFO);
    w.write_i32(forts.len() as i32);
    for (id, owner, in_progress, owned_time) in forts {
        w.write_i32(*id);
        w.write_string(owner);
        w.write_i32(i32::from(*in_progress));
        w.write_i32(*owned_time);
    }
    w.into_bytes()
}

/// `ExShowFortressSiegeInfo` (0xFE:0x17) for a fortress with no commander
/// spawns: the id, the barracks count, and a 0 for each barracks.
pub fn ex_show_fortress_siege_info(fort_id: i32, size: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_SIEGE_INFO);
    w.write_i32(fort_id);
    w.write_i32(size);
    for _ in 0..size {
        w.write_i32(0);
    }
    w.into_bytes()
}

/// `ExShowFortressMapInfo` (0xFE:0x7E) for a fortress with no commander
/// spawns: the id, whether its siege runs, the barracks count, and a 0 for
/// each barracks.
pub fn ex_show_fortress_map_info(fort_id: i32, in_progress: bool, size: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_MAP_INFO);
    w.write_i32(fort_id);
    w.write_i32(i32::from(in_progress));
    w.write_i32(size);
    for _ in 0..size {
        w.write_i32(0);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExCastleState` — one castle's id and the ordinal of
/// its side (NEUTRAL 0, LIGHT 1, DARK 2).
pub fn ex_castle_state(castle_id: i32, side: crate::model::castle::CastleSide) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CASTLE_STATE);
    w.write_i32(castle_id);
    w.write_i32(side as i32);
    w.into_bytes()
}

/// Port of `serverpackets/AgitDecoInfo`: the hall's decorations, one byte per
/// slot (0 none, 1 the small look, 2 the large one), graded from the level of
/// the hall's active function of that type. `level` is Java
/// `getFunction(type)`'s level, 0 when the hall has none.
///
/// Kept from Java: the carpet/statue slot writes its byte twice, the crystal
/// slot is always 0, the ITEM function feeds both the magic-curtain slot and
/// the trailing "item create" slot, and its grade test
/// `(GRADE_NONE && lv < 2) || lv < 3` reduces to `lv < 3`.
pub fn agit_deco_info(
    hall_id: i32,
    grade: crate::model::clan_hall::ClanHallGrade,
    level: impl Fn(&str) -> i32,
) -> Vec<u8> {
    use crate::model::clan_hall::ClanHallGrade as G;
    let deco = |lv: i32, small: bool| -> u8 {
        if lv == 0 {
            0
        } else if small {
            1
        } else {
            2
        }
    };
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::AGIT_DECO_INFO);
    w.write_i32(hall_id);
    // Fireplace.
    let lv = level("HP_REGEN");
    w.write_u8(deco(
        lv,
        (grade == G::None && lv < 2)
            || (grade == G::D && lv < 3)
            || (grade == G::C && lv < 4)
            || (grade == G::B && lv < 5),
    ));
    // Carpet - Statue.
    let lv = level("MP_REGEN");
    let b = deco(
        lv,
        ((grade == G::None || grade == G::D) && lv < 2)
            || (grade == G::C && lv < 3)
            || (grade == G::B && lv < 4),
    );
    w.write_u8(b);
    w.write_u8(b);
    // Chandelier.
    let lv = level("EXP_RESTORE");
    w.write_u8(deco(lv, lv < 2));
    // Mirror.
    let lv = level("TELEPORT");
    w.write_u8(deco(lv, lv < 2));
    // Crystal.
    w.write_u8(0);
    // Curtain.
    let lv = level("CURTAIN");
    w.write_u8(deco(lv, lv < 2));
    // Magic Curtain.
    let item = level("ITEM");
    w.write_u8(deco(item, (grade == G::None && item < 2) || item < 3));
    // Support.
    let lv = level("BUFF");
    w.write_u8(deco(
        lv,
        (grade == G::None && lv < 2)
            || (grade == G::D && lv < 4)
            || (grade == G::C && lv < 5)
            || (grade == G::B && lv < 8),
    ));
    // Flag.
    let lv = level("OUTERFLAG");
    w.write_u8(deco(lv, lv < 2));
    // Front platform.
    let lv = level("PLATFORM");
    w.write_u8(deco(lv, lv < 2));
    // Item create?
    w.write_u8(deco(item, (grade == G::None && item < 2) || item < 3));
    w.into_bytes()
}
