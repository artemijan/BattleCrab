use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::attr_str as attr;
use crate::xml::{attr_i32, attr_i64};
use quick_xml::events::Event;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct FunctionLevel {
    pub cost_id: i32,
    pub cost_count: i64,
    pub duration_ms: i64,
    pub value: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResidenceFunctionDef {
    pub func_id: i32,
    pub func_type: String,
    pub levels: FxHashMap<i32, FunctionLevel>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ResidenceFunctionData {
    by_id: FxHashMap<i32, ResidenceFunctionDef>,
}

impl ResidenceFunctionData {
    #[must_use]
    pub fn level(&self, func_id: i32, level: i32) -> Option<&FunctionLevel> {
        self.by_id.get(&func_id).and_then(|d| d.levels.get(&level))
    }

    #[must_use]
    pub fn type_of(&self, func_id: i32) -> Option<&str> {
        self.by_id.get(&func_id).map(|d| d.func_type.as_str())
    }

    #[must_use]
    pub fn id_of_type(&self, type_name: &str) -> Option<i32> {
        self.by_id
            .values()
            .find(|d| d.func_type == type_name)
            .map(|d| d.func_id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        let mut by_id = FxHashMap::default();
        let path = format!("{file_path}data/ResidenceFunctions.xml");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Self { by_id };
        };
        let mut current: Option<ResidenceFunctionDef> = None;
        for event in xml::events_trimmed(&content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "function" => {
                    current = Some(ResidenceFunctionDef {
                        func_id: attr_i32(&e, "id").unwrap_or(0),
                        func_type: attr(&e, "type").unwrap_or_default(),
                        levels: FxHashMap::default(),
                    });
                }
                Event::Empty(e) if e.name().as_ref() == "function" => {
                    if let Some(def) = current.as_mut()
                        && let Some(level) = attr_i32(&e, "level")
                    {
                        def.levels.insert(
                            level,
                            FunctionLevel {
                                cost_id: attr_i32(&e, "costId").unwrap_or(0),
                                cost_count: attr_i64(&e, "costCount").unwrap_or(0),
                                duration_ms: parse_duration(
                                    &attr(&e, "duration").unwrap_or_default(),
                                ),
                                value: attr(&e, "value")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0.0),
                            },
                        );
                    }
                }
                Event::End(e) if e.name().as_ref() == "function" => {
                    if let Some(def) = current.take() {
                        by_id.insert(def.func_id, def);
                    }
                }
                _ => {}
            }
        }
        Self { by_id }
    }
}

/// Milliseconds; 0 when the text is not a duration.
fn parse_duration(s: &str) -> i64 {
    commons::util::parse_duration_ms(s).unwrap_or(0)
}
