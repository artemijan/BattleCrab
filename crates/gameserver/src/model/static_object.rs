//! The `StaticObject` world object (Java `model/actor/instance/
//! StaticObject`) — G12's decoration slice: town map panels and castle
//! thrones spawn at boot and render via `StaticObjectInfo`; the click is in
//! `game_loop::combat::target`.

use bevy_ecs::component::Component;

#[derive(Debug, Clone, Component)]
pub struct StaticObj {
    pub object_id: i32,
    /// Template id (`StaticObjects.xml` `id`), the packet's staticObjectId.
    pub static_id: i32,
    /// `StaticObject._meshIndex`: 1 for a flagpole with the flag up.
    pub mesh: i32,
}
