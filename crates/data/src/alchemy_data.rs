//! `data/AlchemyData.xml` — Java's `AlchemyData`: what each alchemy skill
//! turns into what, and how often.

use crate::xml::{self, attr_i32, attr_str};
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
    #[must_use]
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
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let content = std::fs::read_to_string(format!("{root}{ALCHEMY_FILE}"));
        Self::parse_str(&content.unwrap_or_default())
    }

    fn parse_str(content: &str) -> Self {
        let mut crafts: Vec<AlchemyCraft> = Vec::new();
        for event in xml::events(content) {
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

    #[must_use]
    pub fn get(&self, skill_id: i32, level: i32) -> Option<&AlchemyCraft> {
        self.crafts
            .iter()
            .find(|c| (c.skill_id, c.level) == (skill_id, level))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_go_by_type_and_the_chance_falls_back_to_the_grade() {
        let data = AlchemyData::parse_str(
            r#"<list>
            <skill id="1" level="1" grade="1">
                <item id="10" count="2" /><item id="11" count="30" />
                <item id="12" count="4" type="ON_SUCCESS" />
                <item id="13" count="5" type="ON_FAILURE" />
            </skill>
            <skill id="1" level="2" grade="2" />
            <skill id="1" level="3" grade="3" />
            <skill id="1" level="4" grade="9" />
            <skill id="1" level="5" grade="1" chance="35.5" />
            </list>"#,
        );
        let craft = data.get(1, 1).unwrap();
        assert_eq!(craft.ingredients, [(10, 2), (11, 30)]);
        assert_eq!(craft.on_success, (12, 4));
        assert_eq!(craft.on_failure, (13, 5));
        for (level, chance) in [(1, 100.0), (2, 80.0), (3, 60.0), (4, 50.0), (5, 35.5)] {
            assert_eq!(
                data.get(1, level).unwrap().chance(),
                chance,
                "level {level}"
            );
        }
        assert!(data.get(1, 6).is_none());
    }
}
