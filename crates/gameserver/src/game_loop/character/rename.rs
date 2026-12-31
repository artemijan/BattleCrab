use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::world::World;
use data::model::Player;

pub(crate) fn name_exists(world: &World, name: &str) -> bool {
    crate::game_loop::mail::char_id_by_name(world, name).is_some()
        || crate::game_loop::party::find_player_by_name(world, name).is_some()
}

pub(crate) fn rename(world: &mut World, object_id: i32, new_name: &str) {
    let Some(old_name) = world
        .objects
        .get_component_mut::<Player>(&object_id)
        .map(|p| std::mem::replace(&mut p.name, new_name.to_string()))
    else {
        return;
    };
    world.char_ids_by_name.remove(&old_name.to_lowercase());
    world
        .char_ids_by_name
        .insert(new_name.to_lowercase(), object_id);
    world
        .char_names_by_id
        .insert(object_id, new_name.to_string());
    crate::game_loop::net::store_player_now(world, object_id);
    broadcast_user_info(world, object_id);
    crate::game_loop::party::membership::redraw_windows_of_others(world, object_id);
    if let Some(clan_id) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.clan_id)
        .filter(|&c| c != 0)
    {
        crate::game_loop::clans::broadcast_clan_status(world, clan_id);
    }
}
