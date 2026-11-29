//! `data/ShuttleData.xml`, as Java's `ShuttleData.parseDocument` reads it:
//! each shuttle's id, name and location, its two doors, its stops (an id and
//! three dimension points each) and its routes (one list of points each).
//! The world side is `game_loop::space::shuttles`.

use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};
use quick_xml::events::Event;

pub const SHUTTLE_FILE: &str = "data/ShuttleData.xml";

/// One `<stop>`: its id and `<dimension>` points.
#[derive(Debug, Clone, Default)]
pub struct ShuttleStopDef {
    pub id: i32,
    pub dimensions: Vec<(i32, i32, i32)>,
}

/// One `<shuttle>` (`ShuttleDataHolder`).
#[derive(Debug, Clone, Default)]
pub struct ShuttleDef {
    pub id: i32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub doors: Vec<i32>,
    pub stops: Vec<ShuttleStopDef>,
    pub routes: Vec<Vec<(i32, i32, i32)>>,
}

/// Parse `root` + [`SHUTTLE_FILE`] in document order; a missing file is no
/// shuttles. A later shuttle with an id already read replaces it (Java's
/// map `put`), keeping the first one's place.
pub fn load_from(root: &str) -> Vec<ShuttleDef> {
    let mut out: Vec<ShuttleDef> = Vec::new();
    let Ok(content) = std::fs::read_to_string(format!("{root}{SHUTTLE_FILE}")) else {
        return out;
    };
    let mut cur: Option<ShuttleDef> = None;
    let mut in_routes = false;
    for event in xml::events(&content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                if e.name().as_ref() == "shuttle" {
                    cur = Some(ShuttleDef {
                        id: attr_i32(&e, "id").unwrap_or(0),
                        name: attr_str(&e, "name").unwrap_or_default(),
                        x: attr_i32(&e, "x").unwrap_or(0),
                        y: attr_i32(&e, "y").unwrap_or(0),
                        z: attr_i32(&e, "z").unwrap_or(0),
                        heading: attr_i32(&e, "heading").unwrap_or(0),
                        ..Default::default()
                    });
                    continue;
                }
                let Some(def) = cur.as_mut() else {
                    continue;
                };
                let point = || {
                    (
                        attr_i32(&e, "x").unwrap_or(0),
                        attr_i32(&e, "y").unwrap_or(0),
                        attr_i32(&e, "z").unwrap_or(0),
                    )
                };
                match e.name().as_ref() {
                    "door" => def.doors.push(attr_i32(&e, "id").unwrap_or(0)),
                    "stop" => def.stops.push(ShuttleStopDef {
                        id: attr_i32(&e, "id").unwrap_or(0),
                        dimensions: Vec::new(),
                    }),
                    "dimension" => {
                        if let Some(stop) = def.stops.last_mut() {
                            stop.dimensions.push(point());
                        }
                    }
                    "routes" => in_routes = true,
                    "route" if in_routes => def.routes.push(Vec::new()),
                    "loc" if in_routes => {
                        if let Some(route) = def.routes.last_mut() {
                            route.push(point());
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "routes" => in_routes = false,
                "shuttle" => {
                    if let Some(def) = cur.take() {
                        match out.iter_mut().find(|d| d.id == def.id) {
                            Some(slot) => *slot = def,
                            None => out.push(def),
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// The dist's three Magmeld shuttles, each with two doors, two stops of
    /// three dimensions and an up and a down route.
    #[test]
    fn loads_the_magmeld_shuttles() {
        let defs = super::load_from(crate::data::DIST_GAME);
        assert_eq!(defs.len(), 3);
        let first = &defs[0];
        assert_eq!((first.id, first.name.as_str()), (1, "Magmeld 1"));
        assert_eq!((first.x, first.y, first.z), (206580, 82700, -1035));
        assert_eq!(first.doors, [26200002, 26200005]);
        assert_eq!(first.stops.len(), 2);
        assert_eq!(
            first.stops[0].dimensions,
            [(0, 0, -50), (0, 0, 0), (0, 200, 45)]
        );
        assert_eq!(
            first.routes,
            [vec![(206580, 82700, 323)], vec![(206580, 82700, -1035)]]
        );
    }
}
