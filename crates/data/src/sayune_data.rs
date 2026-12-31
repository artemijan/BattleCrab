//! Port of `data/xml/SayuneData` — the Sayune jump maps from
//! `data/SayuneData.xml`.
//!
//! A `<map>` holds a tree of points: a `<loc>` is one hop, a `<selector>` is a
//! junction whose `<choice>` children the player picks between, and any of the
//! three may carry further points inside it (the path that follows a choice).

use crate::xml;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use tracing::info;

pub const SAYUNE_DATA_FILE: &str = "data/SayuneData.xml";

/// Java `SayuneEntry` — a map (`id` only, no position) or one point on it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SayuneEntry {
    /// `<selector>`: the player chooses among `inner` from here.
    pub selector: bool,
    pub id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Java `_innerEntries`.
    pub inner: Vec<SayuneEntry>,
}

impl SayuneEntry {
    #[must_use]
    pub fn xyz(&self) -> (i32, i32, i32) {
        (self.x, self.y, self.z)
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SayuneData {
    maps: FxHashMap<i32, SayuneEntry>,
}

impl SayuneData {
    pub fn load_from(file_path: &str) -> Self {
        let data = std::fs::read_to_string(format!("{file_path}{SAYUNE_DATA_FILE}"))
            .map_or_default(|content| Self::parse(&content));
        info!("SayuneData: Loaded {} maps.", data.maps.len());
        data
    }

    fn parse(content: &str) -> Self {
        let mut maps = FxHashMap::default();
        // The open `<map>` and, above it, every open point: a finished
        // element is added to the entry below it on the stack.
        let mut stack: Vec<SayuneEntry> = Vec::new();
        for event in xml::events(content) {
            let (e, open) = match &event {
                Event::Start(e) => (e, true),
                Event::Empty(e) => (e, false),
                Event::End(end) => {
                    if matches!(end.name().as_ref(), "map" | "selector" | "choice" | "loc")
                        && let Some(done) = stack.pop()
                    {
                        match stack.last_mut() {
                            Some(parent) => parent.inner.push(done),
                            None => {
                                maps.insert(done.id, done);
                            }
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            let name = e.name();
            let entry = match name.as_ref() {
                "map" if stack.is_empty() => SayuneEntry {
                    id: xml::attr_i32(e, "id").unwrap_or(0),
                    ..Default::default()
                },
                "selector" | "choice" | "loc" if !stack.is_empty() => SayuneEntry {
                    selector: name.as_ref() == "selector",
                    id: xml::attr_i32(e, "id").unwrap_or(0),
                    x: xml::attr_i32(e, "x").unwrap_or(0),
                    y: xml::attr_i32(e, "y").unwrap_or(0),
                    z: xml::attr_i32(e, "z").unwrap_or(0),
                    inner: Vec::new(),
                },
                _ => continue,
            };
            if open {
                stack.push(entry);
            } else {
                match stack.last_mut() {
                    Some(parent) => parent.inner.push(entry),
                    None => {
                        maps.insert(entry.id, entry);
                    }
                }
            }
        }
        Self { maps }
    }

    /// Java `getMap(id)`.
    #[must_use]
    pub fn map(&self, id: i32) -> Option<&SayuneEntry> {
        self.maps.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path inside a `<choice>` belongs to that choice, and the points after
    /// a `<selector>` to the map.
    #[test]
    fn points_nest_under_the_element_that_holds_them() {
        let data = SayuneData::parse(
            r#"<list><map id="7">
                <selector id="1" x="10" y="20" z="30">
                    <choice id="2" x="11" y="21" z="31"><loc id="3" x="12" y="22" z="32"/></choice>
                    <choice id="4" x="13" y="23" z="33"/>
                </selector>
                <loc id="5" x="14" y="24" z="34"/>
            </map></list>"#,
        );
        let point = |selector, id, x, inner| SayuneEntry {
            selector,
            id,
            x,
            y: x + 10,
            z: x + 20,
            inner,
        };
        let fork = vec![
            point(false, 2, 11, vec![point(false, 3, 12, vec![])]),
            point(false, 4, 13, vec![]),
        ];
        let map = data.map(7).unwrap();
        assert_eq!(
            map.inner,
            [point(true, 1, 10, fork), point(false, 5, 14, vec![])]
        );
        assert!(data.map(8).is_none());
    }
}
