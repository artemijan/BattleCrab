//! Faction amity: the points a player has with each guild and clan, the
//! level they make and the factions window. Java
//! `Player.getFactionPoints` and its neighbours; the `Faction` enum itself is
//! [`data::enums::Faction`]. (The good/evil `FactionSystem.ini` is another
//! thing, and off on this dist.)

use crate::game_loop::helpers::{
    player_var_int, send_sm_to_player, send_to_player, set_player_var_int,
};
use crate::game_loop::world::World;
use data::enums::Faction;
use network::server_packets::{self, SmParam, sm_ids};

fn points(world: &World, player: i32, faction: Faction) -> i32 {
    player_var_int(world, player, faction.variable(), 0)
}

/// `Player.getFactionLevel`.
pub(crate) fn level(world: &World, player: i32, faction: Faction) -> i32 {
    faction.level_at(points(world, player, faction)) as i32
}

/// `Player.getFactionProgress`: how far through the level the player is.
///
/// F211: Java measures from the end of the last level to the end of the
/// next one, so the bar fell back to nothing long before it was full.
fn progress(world: &World, player: i32, faction: Faction) -> f32 {
    let points = points(world, player, faction);
    let level = faction.level_at(points);
    let from = level.checked_sub(1).map_or(0, |l| faction.points()[l]);
    (points - from) as f32 / (faction.points()[level] - from) as f32
}

/// `Player.addFactionPoints`.
pub(crate) fn add_points(world: &mut World, player: i32, faction: Faction, count: i32) {
    let old_level = level(world, player, faction);
    let points = points(world, player, faction) + count;
    let most = faction.points()[faction.points().len() - 1];
    set_player_var_int(world, player, faction.variable(), points.min(most));
    let name = SmParam::FactionName(faction.id());
    if points < most {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_OBTAINED_S1_FACTION_POINTS_FOR_S2,
            &[SmParam::Int(count), name.clone()],
        );
    }
    if old_level < level(world, player, faction) {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_AMITY_LEVEL_OF_S1_HAS_INCREASED_OPEN_THE_FACTIONS_WINDOW_TO_CHECK,
            &[name],
        );
    }
}

/// `RequestUserFactionInfo`.
pub(crate) fn handle_request_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let (Some(_), Some(open)) = (r.read_i32(), r.read_u8()) else {
        return;
    };
    let rows = Faction::ALL.map(|f| (f.id(), level(world, player, f), progress(world, player, f)));
    let pkt = server_packets::ex_faction_info(player, open != 0, &rows);
    send_to_player(world, player, pkt);
}
