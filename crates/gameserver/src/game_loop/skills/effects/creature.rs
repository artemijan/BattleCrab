use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};

pub(crate) fn creature_level(world: &World, oid: i32) -> i32 {
    // A cubic casts at its owner's level; it is neither player nor NPC, so it
    // is checked first.
    if let Some(c) = world
        .objects
        .get_component::<data::model::components::summons::CubicOf>(&oid)
    {
        return world
            .objects
            .get_component::<data::model::Player>(&c.owner_object_id)
            .map_or(1, |p| p.level);
    }
    if crate::game_loop::combat::is_npc_oid(oid) {
        npc::npc_template(world, oid).map_or(1, |t| t.level)
    } else {
        world
            .objects
            .get_component::<data::model::Player>(&oid)
            .map_or(1, |p| p.level)
    }
}

#[cfg(test)]
pub(crate) fn creature_level_for_test(world: &World, oid: i32) -> i32 {
    creature_level(world, oid)
}

pub(crate) fn creature_name(world: &World, oid: i32) -> String {
    if crate::game_loop::combat::is_npc_oid(oid) {
        npc::npc_name_or_empty(world, oid)
    } else {
        helpers::player_name_or_empty(world, oid)
    }
}
