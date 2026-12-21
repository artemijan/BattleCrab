//! Port of `data/xml/FenceData`'s file — `data/FenceData.xml`: the fences that
//! stand from the start. The live ones are `game_loop::space::fences`.

use crate::data::xml::{self, attr_str};
use quick_xml::events::Event;
use tracing::info;

pub const FENCE_FILE: &str = "data/FenceData.xml";

/// `FenceState`, in Java's order (`//setfencestate` takes the number).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FenceState {
    Hidden,
    Opened,
    #[default]
    Closed,
    ClosedHidden,
}

impl FenceState {
    pub const ALL: [Self; 4] = [Self::Hidden, Self::Opened, Self::Closed, Self::ClosedHidden];

    /// Java's enum constant.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hidden => "HIDDEN",
            Self::Opened => "OPENED",
            Self::Closed => "CLOSED",
            Self::ClosedHidden => "CLOSED_HIDDEN",
        }
    }

    /// `getClientId`: nothing, the posts, or the whole fence.
    pub fn client_id(self) -> i32 {
        match self {
            Self::Hidden | Self::ClosedHidden => 0,
            Self::Opened => 1,
            Self::Closed => 2,
        }
    }

    /// `isGeodataEnabled`: does it bar the way?
    pub fn blocks(self) -> bool {
        matches!(self, Self::Closed | Self::ClosedHidden)
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FenceTemplate {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub width: i32,
    pub length: i32,
    /// How many fences stand on top of each other.
    pub height: i32,
    pub state: FenceState,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FenceData {
    pub fences: Vec<FenceTemplate>,
}

impl FenceData {
    pub fn load_from(root: &str) -> Self {
        let mut fences = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{FENCE_FILE}")) {
            for event in xml::events(&content) {
                let (Event::Start(e) | Event::Empty(e)) = event else {
                    continue;
                };
                if e.name().as_ref() != "fence" {
                    continue;
                }
                let int = |key: &str| {
                    attr_str(&e, key)
                        .and_then(|v| v.parse::<i32>().ok())
                        .unwrap_or(0)
                };
                let state = attr_str(&e, "state").unwrap_or_default();
                fences.push(FenceTemplate {
                    name: attr_str(&e, "name").unwrap_or_default(),
                    x: int("x"),
                    y: int("y"),
                    z: int("z"),
                    width: int("width"),
                    length: int("length"),
                    height: int("height"),
                    state: FenceState::ALL
                        .into_iter()
                        .find(|s| s.name() == state)
                        .unwrap_or_default(),
                });
            }
        }
        info!("FenceData: Loaded {} fences.", fences.len());
        Self { fences }
    }
}
