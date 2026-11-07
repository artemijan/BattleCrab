//! The `data/FenceData.xml` rows Java's `FenceData.parseDocument` spawns
//! (`game_loop::space::fences::spawn_at_boot`).
//!
//! Java reads every attribute through `StatSet.getInt`/`getString`, which
//! throw on a missing one, and the throw ends the file's parse: the rows
//! before it are kept, the rest are not. Ported as written.

use crate::data::xml;
use crate::data::xml::attr_str;
use crate::model::fence::FenceState;
use quick_xml::events::Event;

pub const FENCE_FILE: &str = "data/FenceData.xml";

#[derive(Debug, Clone)]
pub struct FenceTemplate {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub width: i32,
    pub length: i32,
    pub height: i32,
    pub state: FenceState,
}

/// Parse `root` + [`FENCE_FILE`]; a missing file is no fences.
pub fn load_from(root: &str) -> Vec<FenceTemplate> {
    let mut out = Vec::new();
    let Ok(content) = std::fs::read_to_string(format!("{root}{FENCE_FILE}")) else {
        return out;
    };
    for event in xml::events(&content) {
        let e = match event {
            Event::Start(e) | Event::Empty(e) => e,
            _ => continue,
        };
        if e.name().as_ref() != "fence" {
            continue;
        }
        let int = |key: &str| attr_str(&e, key).and_then(|v| v.parse::<i32>().ok());
        let (Some(name), Some(x), Some(y), Some(z), Some(width), Some(length), Some(height)) = (
            attr_str(&e, "name"),
            int("x"),
            int("y"),
            int("z"),
            int("width"),
            int("length"),
            int("height"),
        ) else {
            break;
        };
        // `getEnum(…, CLOSED)`: the default only when the attribute is absent;
        // a bad name throws like a bad number.
        let state = match attr_str(&e, "state") {
            None => FenceState::Closed,
            Some(s) => match FenceState::from_name(&s) {
                Some(st) => st,
                None => break,
            },
        };
        out.push(FenceTemplate {
            name,
            x,
            y,
            z,
            width,
            length,
            height,
            state,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn loads_the_demo_fence() {
        let rows = super::load_from(crate::data::DIST_GAME);
        assert_eq!(rows.len(), 1);
        let f = &rows[0];
        assert_eq!(f.name, "demo");
        assert_eq!((f.x, f.y, f.z), (-114552, -251256, -2992));
        assert_eq!((f.width, f.length, f.height), (100, 100, 3));
        assert_eq!(f.state, crate::model::fence::FenceState::Closed);
    }
}
