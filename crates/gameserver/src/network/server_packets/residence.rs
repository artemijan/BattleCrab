//! Castle / fortress residence packets — the world map's ownership overlay.
//! Ported from `serverpackets/{ExShowCastleInfo,ExShowFortressInfo}`.
//!
//! Both carry live data, and the fortress' two pages show its barracks.

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::castle::TaxType;
use crate::model::fort::Fort;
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

/// Port of `serverpackets/ExShowFortressInfo` — per fort: id, owner clan
/// name, siege-in-progress int, owned-time seconds.
pub fn ex_show_fortress_info(world: &World) -> Vec<u8> {
    let now = commons::util::now_millis();
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_INFO);
    w.write_i32(world.forts.len() as i32);
    for fort in world.forts.values() {
        w.write_i32(fort.id);
        w.write_string(
            world
                .clans
                .get(&fort.owner_id)
                .map_or("", |c| c.name.as_str()),
        );
        w.write_i32(i32::from(crate::game_loop::fort::is_under_siege(
            world, fort.id,
        )));
        w.write_i32(fort.owned_seconds(now));
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExShowFortressSiegeInfo`: how many barracks fell.
/// A big fortress' fifth, the control room, has no commander and counts as
/// taken.
pub fn ex_show_fortress_siege_info(world: &World, fort: &Fort) -> Vec<u8> {
    let size = fort.size();
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_SIEGE_INFO);
    w.write_i32(fort.id);
    w.write_i32(size);
    if world.data.fort_siege.commanders(&fort.name).is_empty() {
        for _ in 0..size {
            w.write_i32(0);
        }
    } else {
        w.write_i32(size - fort.commanders().len() as i32);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExShowFortressMapInfo`: 1 for each barracks that
/// fell, with the control room before the last.
pub fn ex_show_fortress_map_info(world: &World, fort: &Fort) -> Vec<u8> {
    let size = fort.size();
    let siege = crate::game_loop::fort::is_under_siege(world, fort.id);
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_MAP_INFO);
    w.write_i32(fort.id);
    w.write_i32(i32::from(siege));
    w.write_i32(size);
    let posts = world.data.fort_siege.commanders(&fort.name);
    if siege && !posts.is_empty() {
        let alive = fort.commanders();
        for (i, (_, n)) in posts.iter().enumerate() {
            if i == 3 {
                w.write_i32(1);
            }
            w.write_i32(i32::from(!alive.contains(n)));
        }
    } else {
        for _ in 0..size {
            w.write_i32(0);
        }
    }
    w.into_bytes()
}

/// `ExShowAgitInfo`: `(residence id, owner clan, its leader, ClanHallType)`
/// for every clan hall.
pub fn ex_show_agit_info(halls: &[(i32, String, String, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_AGIT_INFO);
    w.write_i32(halls.len() as i32);
    for (id, clan, leader, kind) in halls {
        w.write_i32(*id);
        w.write_string(clan);
        w.write_string(leader);
        w.write_i32(*kind);
    }
    w.into_bytes()
}

/// `ExItemAuctionStatus`: the auction manager's spawn point and whether its
/// auction is running.
pub fn ex_item_auction_status(pos: (i32, i32, i32), running: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ITEM_AUCTION_STATUS);
    w.write_i32(pos.0);
    w.write_i32(pos.1);
    w.write_i32(pos.2);
    w.write_i32(0);
    w.write_i16(running as i16);
    w.into_bytes()
}

/// Port of `serverpackets/AgitDecoInfo` — which stage (0 none, 1 or 2) each of
/// a clan hall's decorations shows, from the levels of its active functions.
/// The thresholds between stage 1 and 2 depend on the hall's grade.
///
/// Twelve bytes after the residence id, in Java's order: fireplace
/// (HP_REGEN), carpet and statue (MP_REGEN, written twice), chandelier
/// (EXP_RESTORE), mirror (TELEPORT), crystal (always 0), curtain (CURTAIN),
/// magic curtain (ITEM), support (BUFF), flag (OUTERFLAG), front platform
/// (PLATFORM), item create (ITEM again).
pub fn agit_deco_info(world: &World, hall_id: i32) -> Vec<u8> {
    use crate::model::clan_hall::ClanHallGrade as G;
    let grade = world.clan_halls.get(&hall_id).map_or(G::None, |h| h.grade);
    // `getFunction(type)` then `getLevel()`; a missing function reads 0.
    let level = |type_name: &str| -> i32 {
        world
            .data
            .residence_functions
            .id_of_type(type_name)
            .and_then(|func_id| {
                world
                    .clan_hall_functions
                    .get(&hall_id)
                    .and_then(|f| f.get(&func_id))
            })
            .map_or(0, |f| f.level)
    };
    // 0 without the function, else 1 while `low` holds and 2 past it.
    let stage = |lvl: i32, low: bool| -> u8 {
        if lvl == 0 {
            0
        } else if low {
            1
        } else {
            2
        }
    };

    let mut w = PacketWriter::new();
    w.write_u8(opcodes::AGIT_DECO_INFO);
    w.write_i32(hall_id);

    // Fireplace.
    let hp = level("HP_REGEN");
    w.write_u8(stage(
        hp,
        (grade == G::None && hp < 2)
            || (grade == G::D && hp < 3)
            || (grade == G::C && hp < 4)
            || (grade == G::B && hp < 5),
    ));
    // Carpet, statue.
    let mp = level("MP_REGEN");
    let mp_stage = stage(
        mp,
        ((grade == G::None || grade == G::D) && mp < 2)
            || (grade == G::C && mp < 3)
            || (grade == G::B && mp < 4),
    );
    w.write_u8(mp_stage);
    w.write_u8(mp_stage);
    // Chandelier.
    let exp = level("EXP_RESTORE");
    w.write_u8(stage(exp, exp < 2));
    // Mirror.
    let teleport = level("TELEPORT");
    w.write_u8(stage(teleport, teleport < 2));
    // Crystal.
    w.write_u8(0);
    // Curtain.
    let curtain = level("CURTAIN");
    w.write_u8(stage(curtain, curtain < 2));
    // Magic curtain.
    let item = level("ITEM");
    let item_stage = stage(item, (grade == G::None && item < 2) || item < 3);
    w.write_u8(item_stage);
    // Support.
    let buff = level("BUFF");
    w.write_u8(stage(
        buff,
        (grade == G::None && buff < 2)
            || (grade == G::D && buff < 4)
            || (grade == G::C && buff < 5)
            || (grade == G::B && buff < 8),
    ));
    // Flag.
    let flag = level("OUTERFLAG");
    w.write_u8(stage(flag, flag < 2));
    // Front platform.
    let platform = level("PLATFORM");
    w.write_u8(stage(platform, platform < 2));
    // Item create.
    w.write_u8(item_stage);
    w.into_bytes()
}
