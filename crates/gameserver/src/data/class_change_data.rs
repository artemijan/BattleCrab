//! Port of the `ClassChangeManager` script's loader —
//! `data/scripts/ai/others/ClassChange/config.xml`: the coupon item ids under
//! `<configuration>` and the Cardinal's high-grade skill ids under `<skills>`,
//! both as `<param name value>` pairs.

use crate::data::xml;
use quick_xml::events::Event;
use std::collections::HashMap;
use tracing::info;

pub const CLASS_CHANGE_FILE: &str = "data/scripts/ai/others/ClassChange/config.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassChangeData {
    settings: HashMap<String, String>,
    skills: HashMap<String, i32>,
}

impl ClassChangeData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{CLASS_CHANGE_FILE}")) {
            let mut section = "";
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) => match e.name().as_ref() {
                        "configuration" => section = "configuration",
                        "skills" => section = "skills",
                        _ => {}
                    },
                    Event::Empty(e) if e.name().as_ref() == "param" => {
                        let (Some(name), Some(value)) =
                            (xml::attr_str(&e, "name"), xml::attr_str(&e, "value"))
                        else {
                            continue;
                        };
                        match section {
                            "configuration" => {
                                data.settings.insert(name, value);
                            }
                            "skills" => {
                                if let Ok(id) = value.trim().parse() {
                                    data.skills.insert(name, id);
                                }
                            }
                            _ => {}
                        }
                    }
                    Event::End(_) => {}
                    _ => {}
                }
            }
        }
        info!(
            "ClassChangeManager: Loaded {} settings and {} skills.",
            data.settings.len(),
            data.skills.len()
        );
        data
    }

    /// `getSkillId(name)` — 0 when absent.
    pub fn skill_id(&self, name: &str) -> i32 {
        self.skills.get(name).copied().unwrap_or(0)
    }

    /// `getCouponId(name)` — `_settings.getInt(name, 0)`.
    pub fn coupon_id(&self, name: &str) -> i32 {
        self.settings
            .get(name)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }
}
