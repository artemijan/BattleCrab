//! `data/AppearanceStones.xml`, as Java's `AppearanceItemData` reads it: the
//! appearance stones (`AppearanceStone`) and their `<visual>` changes
//! (`AppearanceHolder`). The world side is `game_loop::items::appearance`.
//!
//! As Java reads it:
//! - A stone with no `grade` attribute gets defaults by its `targetType`
//!   attribute: `WEAPON` and `ARMOR` get every grade but NONE and EVENT.
//!   `ACCESSORY` and `ALL` get NONE as well. A stone with no attribute gets
//!   none, so its `<grade>` children are all it has (the dist's restore
//!   scroll).
//! - A stone whose item template is unknown is left out.
//! - The target types are an `EnumSet`, so the first is the lowest ordinal.
//! - Java keeps the `<visual>` rows in a `HashSet` with identity hashes, so
//!   the first match is in no fixed order. This keeps them in file order.
//!   The dist's emerald stone lists one-handed blunts twice (94033, 94035)
//!   and two-handed blunts three times (94034, 94036, 94039), so the first
//!   in the file wins.
//!
//! SKIP(census): `lifeTime` is not read. No dist stone has one, so no
//! appearance ever expires (`ItemAppearanceTaskManager`).

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::kinds::{ArmorType, CrystalType, WeaponType};
use crate::data::item_data::{ItemData, slot_mask};
use crate::data::xml::{self, attr_i32, attr_str};
use crate::enums::Race;

pub const APPEARANCE_STONES_FILE: &str = "data/AppearanceStones.xml";

/// `AppearanceType`, in ordinal order (`ExChooseShapeShiftingItem` writes
/// the ordinal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum AppearanceType {
    #[default]
    None,
    Normal,
    Blessed,
    Fixed,
    Restore,
}

/// `AppearanceTargetType`, in ordinal order.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum AppearanceTargetType {
    #[default]
    None,
    Weapon,
    Armor,
    Accessory,
    All,
}

/// `AppearanceHandType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum HandType {
    #[default]
    None,
    OneHanded,
    TwoHanded,
}

/// `AppearanceMagicType` (`PHYISICAL` as Java spells it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum MagicType {
    #[default]
    None,
    Magical,
    Physical,
}

/// `AppearanceHolder`: one `<visual>` row of a stone.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct AppearanceHolder {
    pub visual_id: i32,
    pub weapon_type: WeaponType,
    pub armor_type: ArmorType,
    pub hand_type: HandType,
    pub magic_type: MagicType,
    /// `BodyPart` as a slot mask, `0` for none.
    pub body_part: i64,
}

/// `AppearanceStone`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AppearanceStone {
    pub id: i32,
    pub cost: i32,
    pub visual_id: i32,
    pub kind: AppearanceType,
    pub weapon_type: WeaponType,
    pub armor_type: ArmorType,
    pub hand_type: HandType,
    pub magic_type: MagicType,
    pub crystal_types: Vec<CrystalType>,
    /// Sorted and deduplicated, like the `EnumSet`.
    pub target_types: Vec<AppearanceTargetType>,
    pub body_parts: Vec<i64>,
    /// `Race` ordinals.
    pub races: Vec<i32>,
    pub races_not: Vec<i32>,
    pub visuals: Vec<AppearanceHolder>,
}

impl AppearanceStone {
    fn add_target_type(&mut self, t: AppearanceTargetType) {
        if let Err(at) = self.target_types.binary_search(&t) {
            self.target_types.insert(at, t);
        }
    }

    fn add_crystal_type(&mut self, t: CrystalType) {
        if !self.crystal_types.contains(&t) {
            self.crystal_types.push(t);
        }
    }

    /// The first target type (`getTargetTypes().stream().findFirst()`).
    pub fn first_target_type(&self) -> AppearanceTargetType {
        self.target_types.first().copied().unwrap_or_default()
    }
}

/// `AppearanceItemData._stoneMap`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AppearanceData {
    pub stones: HashMap<i32, AppearanceStone>,
}

fn appearance_type(name: Option<&str>) -> AppearanceType {
    match name {
        Some("NORMAL") => AppearanceType::Normal,
        Some("BLESSED") => AppearanceType::Blessed,
        Some("FIXED") => AppearanceType::Fixed,
        Some("RESTORE") => AppearanceType::Restore,
        _ => AppearanceType::None,
    }
}

fn target_type(name: Option<&str>) -> AppearanceTargetType {
    match name {
        Some("WEAPON") => AppearanceTargetType::Weapon,
        Some("ARMOR") => AppearanceTargetType::Armor,
        Some("ACCESSORY") => AppearanceTargetType::Accessory,
        Some("ALL") => AppearanceTargetType::All,
        _ => AppearanceTargetType::None,
    }
}

fn hand_type(name: Option<&str>) -> HandType {
    match name {
        Some("ONE_HANDED") => HandType::OneHanded,
        Some("TWO_HANDED") => HandType::TwoHanded,
        _ => HandType::None,
    }
}

fn magic_type(name: Option<&str>) -> MagicType {
    match name {
        Some("MAGICAL") => MagicType::Magical,
        Some("PHYISICAL") => MagicType::Physical,
        _ => MagicType::None,
    }
}

fn race(name: &str) -> Option<i32> {
    Race::from_name(name).map(|r| r as i32)
}

/// The grades a stone gets with no `grade` attribute.
fn default_crystal_types(target: AppearanceTargetType) -> Vec<CrystalType> {
    let graded = [
        CrystalType::D,
        CrystalType::C,
        CrystalType::B,
        CrystalType::A,
        CrystalType::S,
        CrystalType::S80,
        CrystalType::S84,
        CrystalType::R,
        CrystalType::R95,
        CrystalType::R99,
    ];
    match target {
        AppearanceTargetType::Accessory | AppearanceTargetType::All => {
            std::iter::once(CrystalType::None).chain(graded).collect()
        }
        AppearanceTargetType::Weapon | AppearanceTargetType::Armor => graded.to_vec(),
        AppearanceTargetType::None => Vec::new(),
    }
}

fn stone_from(e: &quick_xml::events::BytesStart) -> AppearanceStone {
    let s = |k: &str| attr_str(e, k);
    let target = target_type(s("targetType").as_deref());
    let mut stone = AppearanceStone {
        id: attr_i32(e, "id").unwrap_or(0),
        cost: attr_i32(e, "cost").unwrap_or(0),
        visual_id: attr_i32(e, "visualId").unwrap_or(0),
        kind: appearance_type(s("type").as_deref()),
        weapon_type: s("weaponType").map_or(WeaponType::None, |n| WeaponType::from_name(&n)),
        armor_type: s("armorType").map_or(ArmorType::None, |n| ArmorType::from_name(&n)),
        hand_type: hand_type(s("handType").as_deref()),
        magic_type: magic_type(s("magicType").as_deref()),
        ..Default::default()
    };
    if target != AppearanceTargetType::None {
        stone.add_target_type(target);
    }
    match s("grade") {
        Some(g) => stone.add_crystal_type(CrystalType::from_name(Some(&g))),
        None => stone.crystal_types = default_crystal_types(target),
    }
    let body_part = slot_mask(&s("bodyPart").unwrap_or_else(|| "none".into()));
    if body_part != 0 {
        stone.body_parts.push(body_part);
    }
    if let Some(r) = s("race").as_deref().and_then(race) {
        stone.races.push(r);
    }
    if let Some(r) = s("raceNot").as_deref().and_then(race) {
        stone.races_not.push(r);
    }
    stone
}

fn holder_from(e: &quick_xml::events::BytesStart) -> AppearanceHolder {
    let s = |k: &str| attr_str(e, k);
    AppearanceHolder {
        visual_id: attr_i32(e, "id").unwrap_or(0),
        weapon_type: s("weaponType").map_or(WeaponType::None, |n| WeaponType::from_name(&n)),
        armor_type: s("armorType").map_or(ArmorType::None, |n| ArmorType::from_name(&n)),
        hand_type: hand_type(s("handType").as_deref()),
        magic_type: magic_type(s("magicType").as_deref()),
        body_part: slot_mask(&s("bodyPart").unwrap_or_else(|| "none".into())),
    }
}

impl AppearanceData {
    pub fn load_from(root: &str, item_data: &ItemData) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{APPEARANCE_STONES_FILE}")) {
            data.parse(&content, item_data);
        }
        info!("AppearanceItemData: Loaded {} stones.", data.stones.len());
        data
    }

    fn parse(&mut self, content: &str, item_data: &ItemData) {
        let mut cur: Option<AppearanceStone> = None;
        let mut child = String::new();
        let finish = |stone: AppearanceStone, stones: &mut HashMap<i32, AppearanceStone>| {
            if item_data.get(stone.id).is_some() {
                stones.insert(stone.id, stone);
            } else {
                info!(
                    "AppearanceItemData: Could not find appearance stone item {}",
                    stone.id
                );
            }
        };
        for event in xml::events_trimmed(content) {
            match event {
                Event::Empty(e) if e.name().as_ref() == "appearance_stone" => {
                    finish(stone_from(&e), &mut self.stones);
                }
                Event::Start(e) if e.name().as_ref() == "appearance_stone" => {
                    cur = Some(stone_from(&e));
                }
                Event::Empty(e) if e.name().as_ref() == "visual" => {
                    if let Some(stone) = cur.as_mut() {
                        stone.visuals.push(holder_from(&e));
                    }
                }
                Event::Start(e) => {
                    child = e.name().as_ref().to_string();
                }
                Event::Text(t) => {
                    let Some(stone) = cur.as_mut() else {
                        continue;
                    };
                    let text = t.into_inner().trim().to_string();
                    match child.as_str() {
                        "grade" => stone.add_crystal_type(CrystalType::from_name(Some(&text))),
                        "targetType" => stone.add_target_type(target_type(Some(&text))),
                        "bodyPart" => stone.body_parts.push(slot_mask(&text)),
                        "race" => stone.races.extend(race(&text)),
                        "raceNot" => stone.races_not.extend(race(&text)),
                        _ => {}
                    }
                }
                Event::End(e) => {
                    if e.name().as_ref() == "appearance_stone"
                        && let Some(stone) = cur.take()
                    {
                        finish(stone, &mut self.stones);
                    }
                    child.clear();
                }
                _ => {}
            }
        }
    }

    /// `getStone`.
    pub fn get(&self, id: i32) -> Option<&AppearanceStone> {
        self.stones.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::item_data::template::ItemTemplate;

    fn items(ids: &[i32]) -> ItemData {
        ItemData::from_templates(
            ids.iter()
                .map(|&item_id| ItemTemplate {
                    item_id,
                    ..Default::default()
                })
                .collect(),
        )
    }

    /// The dist's two stones: the restore scroll with its child grades and
    /// target types, and the fixed weapon stone with the default grades and
    /// its rows in file order.
    #[test]
    fn the_dist_stones_load() {
        let data = AppearanceData::load_from(crate::data::DIST_GAME, &items(&[94041, 94042]));
        assert_eq!(data.stones.len(), 2);
        let restore = data.get(94041).unwrap();
        assert_eq!(restore.kind, AppearanceType::Restore);
        assert_eq!(
            restore.target_types,
            [AppearanceTargetType::Weapon, AppearanceTargetType::Armor]
        );
        assert_eq!(
            restore.crystal_types,
            [
                CrystalType::D,
                CrystalType::C,
                CrystalType::B,
                CrystalType::A,
                CrystalType::S
            ]
        );
        let fixed = data.get(94042).unwrap();
        assert_eq!(fixed.kind, AppearanceType::Fixed);
        assert_eq!(fixed.target_types, [AppearanceTargetType::Weapon]);
        assert_eq!(fixed.crystal_types.len(), 10);
        assert!(!fixed.crystal_types.contains(&CrystalType::None));
        assert_eq!(fixed.visual_id, 0);
        assert_eq!(fixed.visuals.len(), 15);
        let first = fixed.visuals[0];
        assert_eq!(
            (first.visual_id, first.weapon_type, first.hand_type),
            (94026, WeaponType::Sword, HandType::OneHanded)
        );
    }

    /// A stone whose item is unknown is left out; an `ACCESSORY` stone with
    /// no grade gets NONE too, and the target types sort by ordinal.
    #[test]
    fn unknown_items_are_left_out_and_defaults_follow_the_target() {
        let mut data = AppearanceData::default();
        data.parse(
            r#"<list>
                <appearance_stone id="1" type="NORMAL" targetType="ACCESSORY" cost="50" />
                <appearance_stone id="2" type="NORMAL" targetType="ARMOR">
                    <targetType>WEAPON</targetType>
                    <race>ORC</race>
                </appearance_stone>
                <appearance_stone id="3" type="NORMAL" />
            </list>"#,
            &items(&[1, 2]),
        );
        assert_eq!(data.stones.len(), 2);
        let accessory = data.get(1).unwrap();
        assert_eq!(accessory.cost, 50);
        assert_eq!(accessory.crystal_types.len(), 11);
        assert_eq!(accessory.crystal_types[0], CrystalType::None);
        let two = data.get(2).unwrap();
        assert_eq!(
            two.target_types,
            [AppearanceTargetType::Weapon, AppearanceTargetType::Armor]
        );
        assert_eq!(two.races, [Race::Orc as i32]);
    }
}
