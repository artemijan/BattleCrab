//! Port of `data/xml/MagicLampData` — `data/MagicLampData.xml`, the lamps a
//! full magic lamp can give: by level range, each with its exp, sp and
//! chance. Java loads it whatever `MagicLampEnabled` says.

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const MAGIC_LAMP_FILE: &str = "data/MagicLampData.xml";

/// Java `LampType`'s grade: RED 1, PURPLE 2, BLUE 3, GREEN 4.
fn grade_of(name: &str) -> Option<i32> {
    Some(match name {
        "RED" => 1,
        "PURPLE" => 2,
        "BLUE" => 3,
        "GREEN" => 4,
        _ => return None,
    })
}

/// Java `MagicLampDataHolder`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lamp {
    /// The `LampType` grade, 1 to 4.
    pub grade: i32,
    pub exp: i64,
    pub sp: i64,
    pub chance: f64,
    pub from_level: i32,
    pub to_level: i32,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MagicLampData {
    lamps: Vec<Lamp>,
}

impl MagicLampData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{MAGIC_LAMP_FILE}")) {
            data.parse(&content);
        }
        info!(
            "MagicLampData: Loaded {} magic lamps exp types.",
            data.lamps.len()
        );
        data
    }

    fn parse(&mut self, content: &str) {
        let mut range: Option<(i32, i32)> = None;
        for event in xml::events(content) {
            let e = match &event {
                Event::Start(e) | Event::Empty(e) => e,
                _ => continue,
            };
            match e.name().as_ref() {
                "levelRange" => {
                    range = xml::attr_i32(e, "fromLevel").zip(xml::attr_i32(e, "toLevel"));
                }
                "lamp" => {
                    let Some((from_level, to_level)) = range else {
                        continue;
                    };
                    let grade = xml::attr_str(e, "type").as_deref().and_then(grade_of);
                    let int = |k: &str| xml::attr_i32(e, k);
                    if let (Some(grade), Some(exp), Some(sp), Some(chance)) =
                        (grade, int("exp"), int("sp"), int("chance"))
                    {
                        self.lamps.push(Lamp {
                            grade,
                            exp: i64::from(exp),
                            sp: i64::from(sp),
                            chance: f64::from(chance),
                            from_level,
                            to_level,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// `getLamps()`, in file order.
    pub fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    #[cfg(test)]
    pub fn set_for_test(&mut self, lamps: Vec<Lamp>) {
        self.lamps = lamps;
    }
}
