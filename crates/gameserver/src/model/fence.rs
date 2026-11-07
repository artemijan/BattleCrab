//! The `Fence` world object (Java `entity/actor/instance/Fence` and
//! `FenceState`). The behaviour lives in `game_loop::space::fences`.

use bevy_ecs::component::Component;

/// Java `FenceState`, in its declaration order (`//setfencestate` takes the
/// ordinal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FenceState {
    Hidden,
    Opened,
    Closed,
    ClosedHidden,
}

impl FenceState {
    /// `FenceState.values()`.
    pub const ALL: [Self; 4] = [Self::Hidden, Self::Opened, Self::Closed, Self::ClosedHidden];

    /// `getClientId()`: `CLOSED_HIDDEN` draws like `HIDDEN`.
    pub fn client_id(self) -> i32 {
        match self {
            Self::Hidden | Self::ClosedHidden => 0,
            Self::Opened => 1,
            Self::Closed => 2,
        }
    }

    /// `isGeodataEnabled()`: the two closed states block.
    pub fn is_geodata_enabled(self) -> bool {
        matches!(self, Self::Closed | Self::ClosedHidden)
    }

    /// `toString()`, the constant's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hidden => "HIDDEN",
            Self::Opened => "OPENED",
            Self::Closed => "CLOSED",
            Self::ClosedHidden => "CLOSED_HIDDEN",
        }
    }

    /// `Enum.valueOf`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// A spawned fence: Java `Fence`'s fields. The box itself is in the geo
/// fence grid; `Position` holds the spawn point.
#[derive(Debug, Clone, Component)]
pub struct Fence {
    /// `null` for an admin-placed fence.
    pub name: Option<String>,
    pub width: i32,
    pub length: i32,
    pub state: FenceState,
    /// `_heightFences`: one extra object id per height above 1, each drawn as
    /// a copy of the fence.
    pub height_ids: Vec<i32>,
}
