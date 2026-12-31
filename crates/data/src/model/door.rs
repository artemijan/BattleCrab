//! The `Door` world object (Java `model/actor/instance/Door`), scoped to
//! G12's static-world slice: every `DoorData.xml` door spawns at boot as an
//! entity in `World.objects`, renders to clients (`StaticObjectInfo` +
//! `DoorStatusUpdate`), blocks LOS/movement while closed (the collision
//! side lives in `geo::doors::DoorGrid`, registered before the engine is
//! shared), and opens/closes through `game_loop/doors.rs` — `BY_TIME` cycles
//! at boot, everything else when a script/system calls open/close. Siege
//! doors carry HP and can be targeted + attacked — melee via
//! `DoorAction`/`AttackRequest` and by offensive skills — breaching the gate.
//! Not ported: clan-hall/fort door-owner open-on-click, `masterClose`
//! cascades, emitters.

use bevy_ecs::component::Component;

/// The door residual core: identity + task bookkeeping. Open state is *not*
/// here — the `geo::doors::DoorGrid` atomic is the single source of truth
/// (the geo queries on the path worker read it too).
#[derive(Debug, Clone, Component)]
pub struct Door {
    pub object_id: i32,
    /// Template id (`world.data.door_data.get(door_id)`).
    pub door_id: i32,
    /// Generation guard for the auto-close task (bumped by every open/close,
    /// like Java cancelling `_autoCloseTask`).
    pub auto_close_seq: u64,
    /// Java `Door._currentHp`. Only siege (castle) doors take damage; the rest
    /// sit at `baseHpMax` forever. 0 = breached (open + `isDead`).
    pub current_hp: i32,
}

/// Java `Door.setIsAttackableDoor(true)`: anyone may break it down, siege or
/// none.
#[derive(Debug, Clone, Copy, Component)]
pub struct AttackableDoor;
