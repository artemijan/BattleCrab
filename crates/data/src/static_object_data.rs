//! Port of `data/xml/StaticObjectData` — `data/StaticObjects.xml` (159
//! entries: town map panels, castle thrones/chairs, and a few flagpoles).
//! They render via `StaticObjectInfo`; a click opens a town map or an arena
//! sign, and a flagpole is what Flag Display aims at.

use crate::xml;
use crate::xml::XmlTable;
use crate::xml::attr_str;
use quick_xml::events::Event;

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

impl XmlTable for StaticObjectData {
    const FILE: &'static str = "data/StaticObjects.xml";
    const NAME: &'static str = "StaticObjectData";
    const ENTRIES: &'static str = "static objects";

    fn parse(&mut self, content: &str) {
        for event in xml::events(content) {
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
            self.objects.push(StaticObjectTemplate {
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

    fn entries(&self) -> usize {
        self.objects.len()
    }
}

impl StaticObjectData {
    pub fn get(&self, id: i32) -> Option<&StaticObjectTemplate> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self::default()
    }
}
