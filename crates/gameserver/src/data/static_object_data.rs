//! Port of `data/xml/StaticObjectData` — `data/StaticObjects.xml` (159
//! entries: town map panels, castle thrones/chairs, and a few flagpoles).
//! They render via `StaticObjectInfo`; a click opens a town map or an arena
//! sign, and a flagpole is what Flag Display aims at.

use crate::data::xml;
use crate::data::xml::attr_str;
use quick_xml::events::Event;
use tracing::info;

pub const STATIC_OBJECT_FILE: &str = "data/StaticObjects.xml";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StaticObjectTemplate {
    pub id: i32,
    pub name: String,
    /// 0 = town map, 1 = throne/chair, 2 = arena sign, 3 = flagpole; the info
    /// packet always writes type 0 like Java's `StaticObjectInfo` ctor.
    pub kind: i32,
    /// The town map's picture and where this object is on it.
    pub texture: String,
    pub map: (i32, i32),
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct StaticObjectData {
    pub objects: Vec<StaticObjectTemplate>,
}

impl StaticObjectData {
    pub fn get(&self, id: i32) -> Option<&StaticObjectTemplate> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut objects = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{STATIC_OBJECT_FILE}")) {
            for event in xml::events(&content) {
                let e = match event {
                    Event::Start(e) | Event::Empty(e) => e,
                    _ => continue,
                };
                if e.name().as_ref() != "object" {
                    continue;
                }
                let attr = |key: &str| attr_str(&e, key);
                let get_i32 = |key: &str| attr(key).and_then(|v| v.parse::<i32>().ok());
                let (Some(id), Some(x), Some(y), Some(z)) =
                    (get_i32("id"), get_i32("x"), get_i32("y"), get_i32("z"))
                else {
                    continue;
                };
                objects.push(StaticObjectTemplate {
                    id,
                    name: attr("name").unwrap_or_default(),
                    kind: get_i32("type").unwrap_or(0),
                    texture: attr("texture").unwrap_or_else(|| "none".to_string()),
                    map: (get_i32("map_x").unwrap_or(0), get_i32("map_y").unwrap_or(0)),
                    x,
                    y,
                    z,
                });
            }
        }
        info!("StaticObjectData: Loaded {} static objects.", objects.len());
        Self { objects }
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_dist_file() {
        let data = StaticObjectData::load_from(crate::data::DIST_GAME);
        // 159 <object> lines, 73 of them commented out ("custom static
        // objects" missing from the NA/EU client) — Java's DOM parse loads 86.
        assert_eq!(data.objects.len(), 86);
        let map = data
            .objects
            .iter()
            .find(|o| o.id == 17250001)
            .expect("talking island town map");
        assert_eq!(map.kind, 0);
        assert_eq!((map.x, map.y, map.z), (-82873, 244808, -3717));
        assert_eq!(map.name, "town_map_talking_1");
        assert_eq!(data.objects.iter().filter(|o| o.kind == 1).count(), 44);
    }
}
