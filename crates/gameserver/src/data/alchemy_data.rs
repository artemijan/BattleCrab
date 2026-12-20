//! `data/AlchemyData.xml` — Java's `AlchemyData`: what each alchemy skill
//! turns into what, and how often.

use crate::data::xml::{self, attr_i32, attr_str};
use quick_xml::events::Event;
use tracing::info;

pub const ALCHEMY_FILE: &str = "data/AlchemyData.xml";

/// `AlchemyCraftData`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AlchemyCraft {
    pub skill_id: i32,
    pub level: i32,
    pub grade: i32,
    /// Percent; 0 leaves it to the grade.
    chance: f32,
    /// `(item, count)`.
    pub ingredients: Vec<(i32, i64)>,
    pub on_success: (i32, i64),
    pub on_failure: (i32, i64),
}

impl AlchemyCraft {
    /// Percent a try succeeds.
    pub fn chance(&self) -> f32 {
        if self.chance > 0.0 {
            return self.chance;
        }
        match self.grade {
            1 => 100.0,
            2 => 80.0,
            3 => 60.0,
            _ => 50.0,
        }
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct AlchemyData {
    crafts: Vec<AlchemyCraft>,
}

impl AlchemyData {
    pub fn load_from(root: &str) -> Self {
        let Ok(content) = std::fs::read_to_string(format!("{root}{ALCHEMY_FILE}")) else {
            return Self::default();
        };
        let mut crafts: Vec<AlchemyCraft> = Vec::new();
        for event in xml::events(&content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            let int = |key: &str| attr_i32(&e, key).unwrap_or(0);
            match e.name().as_ref() {
                "skill" => crafts.push(AlchemyCraft {
                    skill_id: int("id"),
                    level: int("level"),
                    grade: int("grade"),
                    chance: attr_str(&e, "chance")
                        .and_then(|c| c.parse().ok())
                        .unwrap_or(0.0),
                    ..Default::default()
                }),
                "item" => {
                    let Some(craft) = crafts.last_mut() else {
                        continue;
                    };
                    let item = (int("id"), i64::from(int("count")));
                    match attr_str(&e, "type").as_deref() {
                        Some("ON_SUCCESS") => craft.on_success = item,
                        Some("ON_FAILURE") => craft.on_failure = item,
                        _ => craft.ingredients.push(item),
                    }
                }
                _ => {}
            }
        }
        info!("AlchemyData: Loaded {} alchemy craft skills.", crafts.len());
        Self { crafts }
    }

    pub fn get(&self, skill_id: i32, level: i32) -> Option<&AlchemyCraft> {
        self.crafts
            .iter()
            .find(|c| c.skill_id == skill_id && c.level == level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_craft_takes_and_gives_something() {
        let data = AlchemyData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.crafts.len(), 114);
        for c in &data.crafts {
            assert!(!c.ingredients.is_empty(), "{c:?}");
            assert!(c.on_success.1 > 0 && c.on_failure.1 > 0, "{c:?}");
        }
        let potion = data.get(17920, 3).unwrap();
        assert_eq!(potion.ingredients, [(39467, 1), (39461, 80)]);
        assert_eq!(potion.on_success, (39468, 2));
        assert_eq!(potion.chance(), 80.0);
    }
}
