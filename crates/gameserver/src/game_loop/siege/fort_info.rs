//! The fortress windows: `RequestAllFortressInfo` (0xD0:0x3A),
//! `RequestFortressSiegeInfo` (0x3C) and `RequestFortressMapInfo` (0x45).
//! `FortManager.getForts()` is the one fortress Essence ships, the Orc
//! Fortress (122), when its row loaded.
//!
//! SKIP(census): the commander legs of `ExShowFortressSiegeInfo` and
//! `ExShowFortressMapInfo`. `FortSiege.ini` lists no `OrcFortessCommander`
//! spawn, so both packets write a 0 for each of the five barracks.

use commons::network::PacketReader;

use crate::game_loop::helpers::{player_of, send_to_client};
use crate::model::fort::Fort;
use crate::network::server_packets as sp;
use crate::world::World;

/// `FortManager.getForts()`.
fn forts(world: &World) -> impl Iterator<Item = &Fort> {
    world.orc_fortress.iter()
}

/// `RequestAllFortressInfo`: `ExShowFortressInfo.STATIC_PACKET`.
pub(crate) fn handle_all_fortress_info(world: &mut World, client_id: u32) {
    if player_of(world, client_id).is_none() {
        return;
    }
    let now = world.now_millis();
    let rows: Vec<(i32, String, bool, i32)> = forts(world)
        .map(|f| {
            let owner = world
                .clans
                .get(&f.owner_clan_id)
                .map_or_else(String::new, |c| c.name.clone());
            (f.id, owner, f.in_progress, f.owned_time(now))
        })
        .collect();
    send_to_client(world, client_id, sp::ex_show_fortress_info(&rows));
}

/// `RequestFortressSiegeInfo` (0x3C): an `ExShowFortressSiegeInfo` for each
/// fortress whose siege runs.
pub(crate) fn handle_fortress_siege_info(world: &mut World, client_id: u32) {
    if player_of(world, client_id).is_none() {
        return;
    }
    let packets: Vec<Vec<u8>> = forts(world)
        .filter(|f| f.in_progress)
        .map(|f| sp::ex_show_fortress_siege_info(f.id, f.fort_size()))
        .collect();
    for packet in packets {
        send_to_client(world, client_id, packet);
    }
}

/// `RequestFortressMapInfo` (0x45): `d fortressId`. An unknown fortress is
/// logged and answered with `ActionFailed`.
pub(crate) fn handle_fortress_map_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(fort_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let packet = match forts(world).find(|f| f.id == fort_id) {
        Some(f) => sp::ex_show_fortress_map_info(f.id, f.in_progress, f.fort_size()),
        None => {
            tracing::warn!(
                "Fort is not found with id ({fort_id}) in all forts with size of ({}) called by player ({player})",
                forts(world).count()
            );
            sp::action_failed()
        }
    };
    send_to_client(world, client_id, packet);
}
