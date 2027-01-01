use crate::game_loop::helpers::{
    player_and_fields, player_var_int, send_sm_to_player, send_to_player, set_player_var_int,
};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::enums::Faction;
use network::server_packets::{self, SmParam, sm_ids};

fn points(world: &World, player: i32, faction: Faction) -> i32 {
    player_var_int(world, player, faction.into_str(), 0)
}

pub(crate) fn level(world: &World, player: i32, faction: Faction) -> i32 {
    faction.level_at(points(world, player, faction)).to_i32()
}

fn progress(world: &World, player: i32, faction: Faction) -> f32 {
    let points = points(world, player, faction);
    let level = faction.level_at(points);
    let from = level.checked_sub(1).map_or(0, |l| faction.points()[l]);
    (points - from).to_f32() / (faction.points()[level] - from).to_f32()
}

pub(crate) fn add_points(world: &mut World, player: i32, faction: Faction, count: i32) {
    if !world.cfg.character.factions_enabled {
        return;
    }
    let old_level = level(world, player, faction);
    let points = points(world, player, faction) + count;
    let most = faction.points()[faction.points().len() - 1];
    set_player_var_int(world, player, faction.into_str(), points.min(most));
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

pub(crate) fn handle_request_info(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.character.factions_enabled {
        return;
    }
    let Some((player, (_, open))) = player_and_fields::<(i32, u8)>(world, client_id, body) else {
        return;
    };
    let rows = Faction::ALL.map(|f| (f.id(), level(world, player, f), progress(world, player, f)));
    let pkt = server_packets::ex_faction_info(player, open != 0, &rows);
    send_to_player(world, player, pkt);
}
