//! Port of `data/xml/AppearanceItemData` (`data/AppearanceStones.xml`) and
//! `model/item/appearance/*`: the appearance stones that change how an item
//! looks. The runtime is [`crate::game_loop::items::appearance`].

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::item_data::kinds::{ArmorType, CrystalType, WeaponType};
use crate::data::xml;
use crate::enums::Race;

const FILE: &str = "data/AppearanceStones.xml";

/// Java `AppearanceType`; the ordinal is what `ExChooseShapeShiftingItem`
/// writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppearanceType {
    #[default]
    None,
    Normal,
    Blessed,
    Fixed,
    Restore,
}

/// Java `AppearanceTargetType`, in ordinal order (an `EnumSet` iterates in
/// it, which decides `findFirst()`).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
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

/// Java `AppearanceHandType`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HandType {
    #[default]
    None,
    OneHanded,
    TwoHanded,
}

/// Java `AppearanceMagicType` (its `PHYISICAL` spelling is the XML value).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MagicType {
    #[default]
    None,
    Magical,
    Physical,
}

/// Java `AppearanceHolder` — one `<visual>` of a FIXED stone that picks the
/// look by the target's kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AppearanceHolder {
    pub visual_id: i32,
    pub weapon_type: WeaponType,
    pub armor_type: ArmorType,
    pub hand_type: HandType,
    pub magic_type: MagicType,
    /// The body part mask, `SLOT_NONE` for none.
    pub body_part: i64,
}

/// Java `AppearanceStone`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AppearanceStone {
    pub id: i32,
    pub visual_id: i32,
    pub cost: i64,
    /// `lifeTime`, in ms; 0 for a permanent modification.
    pub life_time_ms: i64,
    pub kind: AppearanceType,
    pub weapon_type: WeaponType,
    pub armor_type: ArmorType,
    pub hand_type: HandType,
    pub magic_type: MagicType,
    /// Sorted by grade level, as an `EnumSet` iterates.
    pub crystal_types: Vec<CrystalType>,
    /// Sorted by ordinal: the first is `findFirst()`.
    pub target_types: Vec<AppearanceTargetType>,
    pub body_parts: Vec<i64>,
    pub races: Vec<Race>,
    pub races_not: Vec<Race>,
    /// `<visual>`s in document order. Java files them in a `HashSet`, so its
    /// `findVisualChange` meets them in hash order; the port takes the first
    /// match in the file.
    pub visuals: Vec<AppearanceHolder>,
}

impl AppearanceStone {
    fn add_crystal(&mut self, t: CrystalType) {
        if !self.crystal_types.contains(&t) {
            self.crystal_types.push(t);
            self.crystal_types.sort_by_key(|c| c.level());
        }
    }

    fn add_target(&mut self, t: AppearanceTargetType) {
        if !self.target_types.contains(&t) {
            self.target_types.push(t);
            self.target_types.sort();
        }
    }

    fn add_body_part(&mut self, mask: i64) {
        if !self.body_parts.contains(&mask) {
            self.body_parts.push(mask);
        }
    }

    /// `AppearanceStone.findVisualChange` — a `<visual>` whose kind fits the
    /// target item.
    ///
    /// J, fixed (round 13): Java keeps the visuals in a `HashSet` of
    /// identity-hashed holders, so when two fit, which one wins changes from
    /// run to run. Ten FIXED stones list a plain one-handed blunt look before
    /// a one-handed blunt *magical* one (46268 Frozen: 46384 / 46386), and a
    /// magic blunt fits both. The port takes the one that names a magic type
    /// first, then the first in file order, so a magic weapon gets the magic
    /// look every time.
    pub fn find_visual_change(
        &self,
        items: &ItemData,
        target: &crate::data::item_data::template::ItemTemplate,
    ) -> Option<&AppearanceHolder> {
        use crate::data::item_data::kinds::ItemKind;
        let is_weapon = target.kind == ItemKind::Weapon;
        let is_armor = target.kind == ItemKind::Armor;
        let weapon_type = items.weapon_type(target.item_id);
        let armor_type = items.armor_type(target.item_id);
        let fits = |h: &&AppearanceHolder| {
            if is_armor
                && h.body_part != crate::data::item_data::SLOT_NONE
                && target.body_part != h.body_part
            {
                return false;
            }
            if h.weapon_type != WeaponType::None {
                if (!is_weapon || weapon_type != h.weapon_type)
                    && (h.weapon_type != WeaponType::Crossbow
                        || (weapon_type != WeaponType::Crossbow
                            && weapon_type != WeaponType::TwoHandCrossbow))
                {
                    return false;
                }
                if !hand_fits(h.hand_type, target.body_part)
                    || !magic_fits(h.magic_type, target.is_magic_weapon)
                {
                    return false;
                }
            }
            armor_fits(h.armor_type, is_armor, armor_type)
        };
        self.visuals
            .iter()
            .filter(|h| h.magic_type != MagicType::None)
            .find(fits)
            .or_else(|| self.visuals.iter().find(fits))
    }

    /// The `races` / `racesNot` test, by race ordinal.
    pub fn allows_race(&self, race: i32) -> bool {
        let has = |list: &[Race]| list.iter().any(|&r| r as i32 == race);
        (self.races.is_empty() || has(&self.races)) && !has(&self.races_not)
    }

    /// `getTargetTypes().stream().findFirst()`.
    pub fn first_target(&self) -> Option<AppearanceTargetType> {
        self.target_types.first().copied()
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AppearanceData {
    stones: HashMap<i32, AppearanceStone>,
}

impl AppearanceData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let mut data = Self::default();
        match std::fs::read_to_string(format!("{file_path}{FILE}")) {
            Ok(content) => data.parse(&content, items),
            Err(e) => tracing::warn!("AppearanceItemData: cannot read {FILE}: {e}"),
        }
        info!("AppearanceItemData: Loaded {} stones.", data.stones.len());
        data
    }

    /// `AppearanceItemData.getStone(id)`.
    pub fn stone(&self, id: i32) -> Option<&AppearanceStone> {
        self.stones.get(&id)
    }

    /// `Item.getVisualId()` for an item its owner (of race ordinal `race`)
    /// holds: the stored visual id, or 0 when the FIXED stone that set it
    /// excludes the race.
    pub fn visual_id(&self, a: &crate::model::inventory::ItemAppearance, race: i32) -> i32 {
        if a.visual_id > 0
            && a.stone_id > 0
            && let Some(stone) = self.stones.get(&a.stone_id)
            && !stone.allows_race(race)
        {
            return 0;
        }
        a.visual_id
    }

    pub fn len(&self) -> usize {
        self.stones.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stones.is_empty()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, stone: AppearanceStone) {
        self.stones.insert(stone.id, stone);
    }

    fn parse(&mut self, content: &str, items: &ItemData) {
        let mut cur: Option<AppearanceStone> = None;
        // The child element whose text is being read.
        let mut child: Option<String> = None;
        let finish = |stone: AppearanceStone, stones: &mut HashMap<i32, AppearanceStone>| {
            if items.get(stone.id).is_some() {
                stones.insert(stone.id, stone);
            } else {
                info!(
                    "AppearanceItemData: Could not find appearance stone item {}",
                    stone.id
                );
            }
        };
        for event in xml::events(content) {
            match event {
                Event::Start(ref e) | Event::Empty(ref e)
                    if e.name().as_ref() == "appearance_stone" =>
                {
                    let stone = new_stone(e);
                    if matches!(event, Event::Empty(_)) {
                        finish(stone, &mut self.stones);
                    } else {
                        cur = Some(stone);
                    }
                }
                Event::Start(ref e) | Event::Empty(ref e) if e.name().as_ref() == "visual" => {
                    if let Some(stone) = cur.as_mut() {
                        stone.visuals.push(new_holder(e));
                    }
                }
                Event::Start(ref e) => {
                    child = Some(e.name().as_ref().to_string());
                }
                Event::Text(t) => {
                    let (Some(stone), Some(name)) = (cur.as_mut(), child.as_deref()) else {
                        continue;
                    };
                    let text = t.into_inner().trim().to_string();
                    match name {
                        "grade" => stone.add_crystal(CrystalType::from_name(Some(&text))),
                        "targetType" => stone.add_target(target_type(&text)),
                        "bodyPart" => stone.add_body_part(crate::data::item_data::slot_mask(&text)),
                        "race" => {
                            if let Some(r) = Race::from_name(&text) {
                                stone.races.push(r);
                            }
                        }
                        "raceNot" => {
                            if let Some(r) = Race::from_name(&text) {
                                stone.races_not.push(r);
                            }
                        }
                        _ => {}
                    }
                }
                Event::End(ref e) => {
                    if e.name().as_ref() == "appearance_stone"
                        && let Some(stone) = cur.take()
                    {
                        finish(stone, &mut self.stones);
                    }
                    child = None;
                }
                _ => {}
            }
        }
    }
}

/// The `handType` check: one-handed wants `rhand`, two-handed `lrhand`.
pub(crate) fn hand_fits(hand: HandType, body_part: i64) -> bool {
    match hand {
        HandType::None => true,
        HandType::OneHanded => body_part == crate::data::item_data::SLOT_R_HAND,
        HandType::TwoHanded => body_part == crate::data::item_data::SLOT_LR_HAND,
    }
}

/// The `magicType` check against `isMagicWeapon()`.
pub(crate) fn magic_fits(magic: MagicType, is_magic_weapon: bool) -> bool {
    match magic {
        MagicType::None => true,
        MagicType::Magical => is_magic_weapon,
        MagicType::Physical => !is_magic_weapon,
    }
}

/// The `armorType` check: only SHIELD and SIGIL are tested; any other armor
/// type passes.
pub(crate) fn armor_fits(want: ArmorType, is_armor: bool, armor_type: ArmorType) -> bool {
    match want {
        ArmorType::Shield | ArmorType::Sigil => is_armor && armor_type == want,
        _ => true,
    }
}

fn target_type(s: &str) -> AppearanceTargetType {
    match s {
        "WEAPON" => AppearanceTargetType::Weapon,
        "ARMOR" => AppearanceTargetType::Armor,
        "ACCESSORY" => AppearanceTargetType::Accessory,
        "ALL" => AppearanceTargetType::All,
        _ => AppearanceTargetType::None,
    }
}

fn hand_type(s: Option<String>) -> HandType {
    match s.as_deref() {
        Some("ONE_HANDED") => HandType::OneHanded,
        Some("TWO_HANDED") => HandType::TwoHanded,
        _ => HandType::None,
    }
}

fn magic_type(s: Option<String>) -> MagicType {
    match s.as_deref() {
        Some("MAGICAL") => MagicType::Magical,
        Some("PHYISICAL") => MagicType::Physical,
        _ => MagicType::None,
    }
}

fn armor_type(s: Option<String>) -> ArmorType {
    s.map_or(ArmorType::None, |v| ArmorType::from_name(&v))
}

fn weapon_type(s: Option<String>) -> WeaponType {
    s.map_or(WeaponType::None, |v| WeaponType::from_name(&v))
}

/// `TimeUtil.parseDuration` in ms: digits then `sec(s)`, `min(s)`,
/// `hour(s)`, `day(s)`, `week(s)`, `month(s)` (30 days) or `year(s)` (365).
/// Java throws on anything else; this reads it as 0.
fn duration_ms(s: &str) -> i64 {
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (Ok(n), unit) = (s[..split].parse::<i64>(), s[split..].to_ascii_lowercase()) else {
        return 0;
    };
    let secs = match unit.as_str() {
        "sec" | "secs" => 1,
        "min" | "mins" => 60,
        "hour" | "hours" => 3_600,
        "day" | "days" => 86_400,
        "week" | "weeks" => 7 * 86_400,
        "month" | "months" => 30 * 86_400,
        "year" | "years" => 365 * 86_400,
        _ => return 0,
    };
    n * secs * 1000
}

/// `new AppearanceStone(StatSet)`, the attribute half.
fn new_stone(e: &quick_xml::events::BytesStart) -> AppearanceStone {
    let attr = |k: &str| xml::attr_str(e, k);
    let target = attr("targetType").map_or(AppearanceTargetType::None, |v| target_type(&v));
    let mut stone = AppearanceStone {
        id: xml::attr_i32(e, "id").unwrap_or(0),
        visual_id: xml::attr_i32(e, "visualId").unwrap_or(0),
        cost: xml::attr_i64(e, "cost").unwrap_or(0),
        life_time_ms: attr("lifeTime").map_or(0, |v| duration_ms(&v)),
        kind: match attr("type").as_deref() {
            Some("NORMAL") => AppearanceType::Normal,
            Some("BLESSED") => AppearanceType::Blessed,
            Some("FIXED") => AppearanceType::Fixed,
            Some("RESTORE") => AppearanceType::Restore,
            _ => AppearanceType::None,
        },
        weapon_type: weapon_type(attr("weaponType")),
        armor_type: armor_type(attr("armorType")),
        hand_type: hand_type(attr("handType")),
        magic_type: magic_type(attr("magicType")),
        ..Default::default()
    };
    if target != AppearanceTargetType::None {
        stone.add_target(target);
    }
    // No grade: every grade the target type allows — accessories and "all"
    // also take no-grade items; `EVENT` never.
    match attr("grade") {
        Some(g) => stone.add_crystal(CrystalType::from_name(Some(&g))),
        None => {
            if matches!(
                target,
                AppearanceTargetType::Accessory | AppearanceTargetType::All
            ) {
                stone.add_crystal(CrystalType::None);
            }
            if target != AppearanceTargetType::None {
                for c in [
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
                ] {
                    stone.add_crystal(c);
                }
            }
        }
    }
    let body =
        crate::data::item_data::slot_mask(&attr("bodyPart").unwrap_or_else(|| "none".into()));
    if body != crate::data::item_data::SLOT_NONE {
        stone.add_body_part(body);
    }
    if let Some(r) = attr("race").and_then(|v| Race::from_name(&v)) {
        stone.races.push(r);
    }
    if let Some(r) = attr("raceNot").and_then(|v| Race::from_name(&v)) {
        stone.races_not.push(r);
    }
    stone
}

/// `new AppearanceHolder(StatSet)`.
fn new_holder(e: &quick_xml::events::BytesStart) -> AppearanceHolder {
    let attr = |k: &str| xml::attr_str(e, k);
    AppearanceHolder {
        visual_id: xml::attr_i32(e, "id").unwrap_or(0),
        weapon_type: weapon_type(attr("weaponType")),
        armor_type: armor_type(attr("armorType")),
        hand_type: hand_type(attr("handType")),
        magic_type: magic_type(attr("magicType")),
        body_part: crate::data::item_data::slot_mask(
            &attr("bodyPart").unwrap_or_else(|| "none".into()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_stones() {
        let items = crate::data::dist::items();
        let data = AppearanceData::load_from(crate::data::DIST_GAME, items);
        assert!(data.len() > 1200, "{}", data.len());
        // Scroll: Modify Weapon (A-grade): NORMAL, weapons of grade A only.
        let a = data.stone(36576).unwrap();
        assert_eq!(a.kind, AppearanceType::Normal);
        assert_eq!(a.target_types, [AppearanceTargetType::Weapon]);
        assert_eq!(a.crystal_types, [CrystalType::A]);
        // Metal Pants Appearance Stone: FIXED, legs, look 23449.
        let pants = data.stone(23494).unwrap();
        assert_eq!(pants.kind, AppearanceType::Fixed);
        assert_eq!(pants.visual_id, 23449);
        assert_eq!(pants.body_parts, [crate::data::item_data::SLOT_LEGS]);
        assert!(data.stone(36574).unwrap().crystal_types.len() > 1);
        let timed = (0..100_000)
            .filter_map(|id| data.stone(id))
            .filter(|s| s.life_time_ms == 15 * 86_400_000)
            .count();
        assert!(timed > 0);
    }
}
