use bevy_ecs::component::Component;

/// Open state is not stored here: the `geo::doors::DoorGrid` atomic is the only
/// truth, as the path worker reads it too.
#[derive(Debug, Clone, Component)]
pub struct Door {
    pub object_id: i32,
    pub door_id: i32,
    /// Bumped by every open and close, which voids the pending auto-close task.
    pub auto_close_seq: u64,
    /// 0 = breached (open and dead).
    pub current_hp: i32,
}

#[derive(Debug, Clone, Copy, Component)]
pub struct AttackableDoor;
