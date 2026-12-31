use crate::xml;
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
    pub location: (i32, i32, i32),
    pub heading: i32,
    pub doors: Vec<i32>,
    pub stops: Vec<ShuttleStop>,
    /// To the second landing, then back.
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
                let int = |key: &str| xml::attr_i32(&e, key).unwrap_or(0);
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
