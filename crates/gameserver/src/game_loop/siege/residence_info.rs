use commons::network::PacketWriter;
use commons::number::ToNumber;

use crate::game_loop::world::World;
use data::model::castle::TaxType;
use data::model::fort::Fort;
use network::server_packets::opcodes;

/// The siege date goes out in seconds, not the stored milliseconds. A dangling
/// owner id writes an empty name, never drops the entry.
pub(crate) fn ex_show_castle_info(world: &World) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_CASTLE_INFO);
    w.write_i32(world.castles.len().to_i32());
    for castle in &world.castles {
        w.write_i32(castle.id);
        let owner = world
            .clans
            .values()
            .find(|c| c.castle_id == castle.id)
            .map_or("", |c| c.name.as_str());
        w.write_string(owner);
        w.write_i32(castle.tax_percent(&world.cfg.feature, TaxType::Buy));
        w.write_i32((castle.siege_date / 1000).to_i32());
        w.write_u8(u8::from(
            world.sieges.get(&castle.id).is_some_and(|s| s.in_progress),
        ));
        w.write_u8(castle.side as u8);
    }
    w.into_bytes()
}

pub(crate) fn ex_show_fortress_info(world: &World) -> Vec<u8> {
    let now = commons::util::now_millis();
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_FORTRESS_INFO);
    w.write_i32(world.forts.len().to_i32());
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

/// A big fortress' fifth barracks, the control room, has no commander and
/// counts as taken.
pub(crate) fn ex_show_fortress_siege_info(world: &World, fort: &Fort) -> Vec<u8> {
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
        w.write_i32(size - fort.commanders().len().to_i32());
    }
    w.into_bytes()
}

/// 1 for each barracks that fell, with the control room before the last.
pub(crate) fn ex_show_fortress_map_info(world: &World, fort: &Fort) -> Vec<u8> {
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
