use bevy_ecs::component::Component;

#[derive(Debug, Clone, Component)]
pub struct StaticObj {
    pub object_id: i32,
    pub static_id: i32,
    /// 1 for a flagpole with the flag up.
    pub mesh: i32,
}
