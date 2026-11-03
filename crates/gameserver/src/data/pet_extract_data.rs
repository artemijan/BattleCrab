//! Port of `data/xml/PetExtractData` — `data/PetExtractData.xml`, what
//! extracting an Essence pet costs and yields, per pet type and level.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const PET_EXTRACT_DATA_FILE: &str = "data/PetExtractData.xml";

/// Java `PetExtractionHolder`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PetExtraction {
    /// The pet exp one extract item is worth.
    pub extract_exp: i64,
    pub extract_item: i32,
    /// Paid once.
    pub default_cost: (i32, i64),
    /// Paid per extract item.
    pub extract_cost: (i32, i64),
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PetExtractData {
    /// `petId` (the pet type) → `petLevel` → row.
    rows: HashMap<i32, HashMap<i32, PetExtraction>>,
}

impl PetExtractData {
    pub fn load_from(file_path: &str) -> Self {
        let mut rows: HashMap<i32, HashMap<i32, PetExtraction>> = HashMap::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{PET_EXTRACT_DATA_FILE}"))
        {
            for event in xml::events(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "extraction"
                {
                    let int = |k: &str| xml::attr_i32(&e, k).unwrap_or(0);
                    rows.entry(int("petId")).or_default().insert(
                        int("petLevel"),
                        PetExtraction {
                            extract_exp: xml::attr_i64(&e, "extractExp").unwrap_or(0),
                            extract_item: int("extractItem"),
                            default_cost: (
                                int("defaultCostId"),
                                i64::from(int("defaultCostCount")),
                            ),
                            extract_cost: (
                                int("extractCostId"),
                                i64::from(int("extractCostCount")),
                            ),
                        },
                    );
                }
            }
        }
        info!("PetExtractData: Loaded {} pet extraction data.", rows.len());
        Self { rows }
    }

    /// `getExtraction(petId, petLevel)`; a type with no rows logs, as Java does.
    pub fn get(&self, pet_type: i32, level: i32) -> Option<&PetExtraction> {
        let Some(levels) = self.rows.get(&pet_type) else {
            warn!(
                "PetExtractData: Missing pet extraction data: [PetId: {pet_type}] [PetLevel: {level}]"
            );
            return None;
        };
        levels.get(&level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_dist_pet_extract_data_loads() {
        let data = PetExtractData::load_from(crate::data::DIST_GAME);
        let row = data.get(12, 82).unwrap();
        assert_eq!(
            *row,
            PetExtraction {
                extract_exp: 2_350_000_000,
                extract_item: 94517,
                default_cost: (57, 80_000_000),
                extract_cost: (91663, 1),
            }
        );
        assert!(data.get(12, 49).is_none());
    }
}
