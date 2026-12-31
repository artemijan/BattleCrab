//! Port of `data/xml/ShuttleData` — `data/ShuttleData.xml`: the two lifts of
//! Magmeld and the one into Cruma Tower. A lift has two landings, each with a
//! door of `DoorData.xml` and the doorway the client draws, and a route to
//! the other landing from each.

use crate::xml::{self, attr_str};
use quick_xml::events::Event;
use tracing::info;

pub const SHUTTLE_FILE: &str = "data/ShuttleData.xml";

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ShuttleStop {
    pub id: i32,
    pub dimensions: Vec<(i32, i32, i32)>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ShuttleTemplate {
    pub id: i32,
    /// Where it starts: at its first landing.
    pub location: (i32, i32, i32),
    pub heading: i32,
    /// The door of each landing.
    pub doors: Vec<i32>,
    pub stops: Vec<ShuttleStop>,
    /// The way to the second landing, and back.
    pub routes: Vec<Vec<(i32, i32, i32)>>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ShuttleData {
    pub shuttles: Vec<ShuttleTemplate>,
}

impl ShuttleData {
    pub fn load_from(root: &str) -> Self {
        let mut shuttles: Vec<ShuttleTemplate> = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{SHUTTLE_FILE}")) {
            for event in xml::events(&content) {
                let (Event::Start(e) | Event::Empty(e)) = event else {
                    continue;
                };
                let int = |key: &str| {
                    attr_str(&e, key)
                        .and_then(|v| v.parse::<i32>().ok())
                        .unwrap_or(0)
                };
                let point = || (int("x"), int("y"), int("z"));
                if e.name().as_ref() == "shuttle" {
                    shuttles.push(ShuttleTemplate {
                        id: int("id"),
                        location: point(),
                        heading: int("heading"),
                        ..Default::default()
                    });
                    continue;
                }
                let Some(shuttle) = shuttles.last_mut() else {
                    continue;
                };
                match e.name().as_ref() {
                    "door" => shuttle.doors.push(int("id")),
                    "stop" => shuttle.stops.push(ShuttleStop {
                        id: int("id"),
                        dimensions: Vec::new(),
                    }),
                    "dimension" => {
                        if let Some(stop) = shuttle.stops.last_mut() {
                            stop.dimensions.push(point());
                        }
                    }
                    "route" => shuttle.routes.push(Vec::new()),
                    "loc" => {
                        if let Some(route) = shuttle.routes.last_mut() {
                            route.push(point());
                        }
                    }
                    _ => {}
                }
            }
        }
        info!("ShuttleData: Loaded {} shuttles.", shuttles.len());
        Self { shuttles }
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&ShuttleTemplate> {
        self.shuttles.iter().find(|s| s.id == id)
    }
}
