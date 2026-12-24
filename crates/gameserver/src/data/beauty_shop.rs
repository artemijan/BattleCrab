//! `data/BeautyShop.xml` — Java `BeautyShopData`: the hair styles (each with
//! its colours) and faces the Beauty Shop offers, per race and sex, with
//! their adena, reset adena and Beauty Shop Ticket prices.
//!
//! F153: Java files every race's sexes into one shared map, so every race
//! ends up with the last race's lists for each sex: Human females get the
//! Ertheia female list, and Kamael females a list the file never gives them.
//! The port keeps each race's own.

use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

use quick_xml::events::Event;
use tracing::info;

pub const BEAUTY_SHOP_FILE: &str = "data/BeautyShop.xml";

/// Java `BeautyItem`: a hair, a face or a hair colour.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BeautyItem {
    pub id: i32,
    pub adena: i32,
    pub reset_adena: i32,
    pub beauty_shop_ticket: i32,
    /// A hair's colours, by id.
    pub colors: BTreeMap<i32, BeautyItem>,
}

/// Java `BeautyData`: one race and sex's hairs and faces, by id.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BeautyData {
    pub hairs: BTreeMap<i32, BeautyItem>,
    pub faces: BTreeMap<i32, BeautyItem>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BeautyShopData {
    /// (race id, female).
    lists: FxHashMap<(i32, bool), BeautyData>,
}

fn item(e: &quick_xml::events::BytesStart) -> BeautyItem {
    BeautyItem {
        id: attr_i32(e, "id").unwrap_or(0),
        adena: attr_i32(e, "adena").unwrap_or(0),
        reset_adena: attr_i32(e, "reset_adena").unwrap_or(0),
        beauty_shop_ticket: attr_i32(e, "beauty_shop_ticket").unwrap_or(0),
        colors: BTreeMap::new(),
    }
}

impl BeautyShopData {
    pub fn load_from(root: &str) -> Self {
        let path = format!("{root}{BEAUTY_SHOP_FILE}");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse(&content)
    }

    fn parse(content: &str) -> Self {
        let mut lists: FxHashMap<(i32, bool), BeautyData> = FxHashMap::default();
        let mut race = None;
        let mut key = None;
        let mut hair: Option<BeautyItem> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "race" => {
                    race = attr_str(&e, "type")
                        .and_then(|n| crate::enums::Race::from_name(&n))
                        .map(|r| r as i32);
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "sex" => {
                    key = race.zip(attr_str(&e, "type").map(|s| s == "FEMALE"));
                    if let Some(k) = key {
                        lists.entry(k).or_default();
                    }
                }
                Event::Start(e) if e.name().as_ref() == "hair" => hair = Some(item(&e)),
                Event::Empty(e) if e.name().as_ref() == "hair" => {
                    if let Some(list) = key.and_then(|k| lists.get_mut(&k)) {
                        let h = item(&e);
                        list.hairs.insert(h.id, h);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "color" => {
                    if let Some(h) = hair.as_mut() {
                        let c = item(&e);
                        h.colors.insert(c.id, c);
                    }
                }
                Event::End(e) if e.name().as_ref() == "hair" => {
                    if let (Some(h), Some(list)) =
                        (hair.take(), key.and_then(|k| lists.get_mut(&k)))
                    {
                        list.hairs.insert(h.id, h);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "face" => {
                    if let Some(list) = key.and_then(|k| lists.get_mut(&k)) {
                        let f = item(&e);
                        list.faces.insert(f.id, f);
                    }
                }
                _ => {}
            }
        }
        info!("BeautyShopData: Loaded {} race and sex lists.", lists.len());
        Self { lists }
    }

    /// Java `getBeautyData(race, sex)`.
    pub fn get(&self, race: i32, female: bool) -> Option<&BeautyData> {
        self.lists.get(&(race, female))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dist_lists_load_per_race() {
        let data = BeautyShopData::load_from(crate::data::DIST_GAME);
        let human_male = data.get(0, false).expect("human male");
        let hair = &human_male.hairs[&10003];
        assert_eq!(hair.reset_adena, 1_000_000);
        assert_eq!(hair.beauty_shop_ticket, 4);
        assert_eq!(hair.colors.len(), 10);
        assert_eq!(hair.colors[&104].adena, 3_000_000);
        assert_eq!(human_male.hairs[&10001].adena, 15_000_000);
        assert!(!human_male.faces.is_empty());
        // F153: Kamael has no female list, Ertheia no male one.
        assert!(data.get(5, true).is_none());
        assert!(data.get(6, false).is_none());
        assert!(data.get(6, true).is_some());
    }
}
