//! `data/BeautyShop.xml`, as Java's `BeautyShopData` reads it: the beauty
//! shop's hair styles (each with its colours) and faces, by race and sex.
//! The world side is `game_loop::character::beauty`.
//!
//! Java keeps one `Map<Sex, BeautyData>` field and puts that same map under
//! every race it reads, so each `<sex>` block replaces the one before it for
//! *every* race. In the dist, every race listed (Human through Ertheia) gets
//! the last male block (Kamael's) and the last female block (Ertheia's). A
//! race not in the file has no data.
//!
//! The hairs, faces and colours are `HashMap<Integer, BeautyItem>`s, and the
//! packets list them in that map's order. This keeps them in Java's
//! iteration order (`java_hash_insertion_order`).

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::xml::{self, attr_i32, attr_str};
use crate::enums::Race;

pub const BEAUTY_SHOP_FILE: &str = "data/BeautyShop.xml";

/// `BeautyItem`: a hair, face or colour.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BeautyItem {
    pub id: i32,
    pub adena: i32,
    pub reset_adena: i32,
    pub beauty_shop_ticket: i32,
    /// A hair's colours, in `HashMap` order.
    pub colors: Vec<BeautyItem>,
}

/// `BeautyData`: the hairs and faces, each in `HashMap` order.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BeautyData {
    pub hairs: Vec<BeautyItem>,
    pub faces: Vec<BeautyItem>,
}

impl BeautyData {
    /// `getHairList().get(id)`.
    pub fn hair(&self, id: i32) -> Option<&BeautyItem> {
        self.hairs.iter().find(|h| h.id == id)
    }

    /// `getFaceList().get(id)`.
    pub fn face(&self, id: i32) -> Option<&BeautyItem> {
        self.faces.iter().find(|f| f.id == id)
    }
}

impl BeautyItem {
    /// `getColors().get(id)`.
    pub fn color(&self, id: i32) -> Option<&BeautyItem> {
        self.colors.iter().find(|c| c.id == id)
    }
}

/// `BeautyShopData`: the races read, and the one shared sex map (male at 0,
/// female at 1).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BeautyShopData {
    /// `Race` ordinals that have the shared map.
    pub races: Vec<i32>,
    pub by_sex: [Option<BeautyData>; 2],
}

/// `HashMap.put` into a list kept in insertion order: a key read again
/// replaces its value in place.
fn put(list: &mut Vec<BeautyItem>, item: BeautyItem) {
    match list.iter_mut().find(|i| i.id == item.id) {
        Some(slot) => *slot = item,
        None => list.push(item),
    }
}

/// `list` in Java's `HashMap<Integer, _>` iteration order.
fn hash_ordered(list: Vec<BeautyItem>) -> Vec<BeautyItem> {
    let order =
        crate::data::pet_data::java_hash_insertion_order(list.iter().map(|i| i.id).collect());
    let mut by_id: HashMap<i32, BeautyItem> = list.into_iter().map(|i| (i.id, i)).collect();
    order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect()
}

fn item_from(e: &quick_xml::events::BytesStart) -> BeautyItem {
    BeautyItem {
        id: attr_i32(e, "id").unwrap_or(0),
        adena: attr_i32(e, "adena").unwrap_or(0),
        reset_adena: attr_i32(e, "reset_adena").unwrap_or(0),
        beauty_shop_ticket: attr_i32(e, "beauty_shop_ticket").unwrap_or(0),
        colors: Vec::new(),
    }
}

impl BeautyShopData {
    pub fn load_from(root: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{BEAUTY_SHOP_FILE}")) {
            data.parse(&content);
        }
        info!("BeautyShopData: Loaded {} races.", data.races.len());
        data
    }

    fn parse(&mut self, content: &str) {
        let mut sex: Option<usize> = None;
        let mut block = BeautyData::default();
        let mut hair: Option<BeautyItem> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "race" => {
                    if let Some(r) = attr_str(&e, "type").as_deref().and_then(Race::from_name) {
                        let r = r as i32;
                        if !self.races.contains(&r) {
                            self.races.push(r);
                        }
                    }
                }
                Event::Start(e) if e.name().as_ref() == "sex" => {
                    sex = match attr_str(&e, "type").as_deref() {
                        Some("MALE") => Some(0),
                        Some("FEMALE") => Some(1),
                        _ => sex,
                    };
                    block = BeautyData::default();
                }
                Event::Start(e) if e.name().as_ref() == "hair" => hair = Some(item_from(&e)),
                Event::Empty(e) if e.name().as_ref() == "hair" => {
                    put(&mut block.hairs, item_from(&e))
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "color" => {
                    if let Some(h) = hair.as_mut() {
                        put(&mut h.colors, item_from(&e));
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "face" => {
                    put(&mut block.faces, item_from(&e));
                }
                Event::End(e) => match e.name().as_ref() {
                    "hair" => {
                        if let Some(mut h) = hair.take() {
                            h.colors = hash_ordered(std::mem::take(&mut h.colors));
                            put(&mut block.hairs, h);
                        }
                    }
                    "sex" => {
                        if let Some(s) = sex {
                            let mut done = std::mem::take(&mut block);
                            done.hairs = hash_ordered(done.hairs);
                            done.faces = hash_ordered(done.faces);
                            self.by_sex[s] = Some(done);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// `getBeautyData(race, sex)`: `None` for a race not read.
    pub fn get(&self, race: i32, female: bool) -> Option<&BeautyData> {
        if !self.races.contains(&race) {
            return None;
        }
        self.by_sex[usize::from(female)].as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every race reads the last male and the last female block; a race not
    /// in the file has none.
    #[test]
    fn every_race_shares_the_last_blocks() {
        let data = BeautyShopData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.races.len(), 7);
        let human_male = data.get(Race::Human as i32, false).unwrap();
        let kamael_male = data.get(Race::Kamael as i32, false).unwrap();
        assert_eq!(
            human_male.hairs.iter().map(|h| h.id).collect::<Vec<_>>(),
            kamael_male.hairs.iter().map(|h| h.id).collect::<Vec<_>>()
        );
        assert!(data.get(Race::Orc as i32, true).is_some());
        assert!(data.get(Race::Sylph as i32, false).is_none());
    }

    /// The lists come out in `HashMap` order, and a colour keeps its prices.
    #[test]
    fn the_lists_follow_hash_order() {
        let mut data = BeautyShopData::default();
        data.parse(
            r#"<list><race type="HUMAN"><sex type="MALE">
                <hair id="20" adena="5"><color id="3" adena="7" /><color id="1" /></hair>
                <hair id="17" reset_adena="9" beauty_shop_ticket="2" />
                <face id="2" />
            </sex></race></list>"#,
        );
        let d = data.get(Race::Human as i32, false).unwrap();
        assert_eq!(d.hairs.iter().map(|h| h.id).collect::<Vec<_>>(), [17, 20]);
        let h = d.hair(20).unwrap();
        assert_eq!(h.colors.iter().map(|c| c.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(h.color(3).unwrap().adena, 7);
        assert_eq!(d.hair(17).unwrap().beauty_shop_ticket, 2);
        assert!(data.get(Race::Human as i32, true).is_none());
    }
}
