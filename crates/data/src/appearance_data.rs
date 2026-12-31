//! Port of `data/xml/AppearanceItemData` (`data/AppearanceStones.xml`) and
//! `model/item/appearance/*`: the appearance stones that change how an item
//! looks. The runtime is `game_loop::items::appearance`.

use commons::util::push_unique;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::enums::Race;
use crate::item_data::ItemData;
use crate::item_data::kinds::{ArmorType, CrystalType, WeaponType};
use crate::xml;

const FILE: &str = "data/AppearanceStones.xml";

/// Java `AppearanceType`; the ordinal is what `ExChooseShapeShiftingItem`
/// writes.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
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
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum AppearanceTargetType {
    #[default]
    None,
    Weapon,
    Armor,
    Accessory,
    All,
}

/// Java `AppearanceHandType`.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum HandType {
    #[default]
    None,
    OneHanded,
    TwoHanded,
}

/// Java `AppearanceMagicType` (its `PHYISICAL` spelling is the XML value).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum MagicType {
    #[default]
    None,
    Magical,
    #[strum(serialize = "PHYISICAL")]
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
    /// `<visual>`s in document order. Java files them in a `FxHashSet`, so its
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

    /// `AppearanceStone.findVisualChange` — a `<visual>` whose kind fits the
    /// target item.
    ///
    /// J, fixed (round 13): Java keeps the visuals in a `FxHashSet` of
    /// identity-hashed holders, so when two fit, which one wins changes from
    /// run to run. Ten FIXED stones list a plain one-handed blunt look before
    /// a one-handed blunt *magical* one (46268 Frozen: 46384 / 46386), and a
    /// magic blunt fits both. The port takes the one that names a magic type
    /// first, then the first in file order, so a magic weapon gets the magic
    /// look every time.
    #[must_use]
    pub fn find_visual_change(
        &self,
        items: &ItemData,
        target: &crate::item_data::template::ItemTemplate,
    ) -> Option<&AppearanceHolder> {
        use crate::item_data::kinds::ItemKind;
        let is_weapon = target.kind == ItemKind::Weapon;
        let is_armor = target.kind == ItemKind::Armor;
        let weapon_type = items.weapon_type(target.item_id);
        let armor_type = items.armor_type(target.item_id);
        let fits = |h: &&AppearanceHolder| {
            if is_armor
                && h.body_part != crate::item_data::SLOT_NONE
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
    #[must_use]
    pub fn allows_race(&self, race: i32) -> bool {
        let has = |list: &[Race]| list.iter().any(|&r| r as i32 == race);
        (self.races.is_empty() || has(&self.races)) && !has(&self.races_not)
    }

    /// `getTargetTypes().stream().findFirst()`.
    #[must_use]
    pub fn first_target(&self) -> Option<AppearanceTargetType> {
        self.target_types.first().copied()
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AppearanceData {
    stones: FxHashMap<i32, AppearanceStone>,
}

impl AppearanceData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let mut data = Self::default();
        data.parse(
            &xml::read_or_warn("AppearanceItemData", file_path, FILE),
            items,
        );
        info!("AppearanceItemData: Loaded {} stones.", data.stones.len());
        data
    }

    /// `AppearanceItemData.getStone(id)`.
    #[must_use]
    pub fn stone(&self, id: i32) -> Option<&AppearanceStone> {
        self.stones.get(&id)
    }

    /// `Item.getVisualId()` for an item its owner (of race ordinal `race`)
    /// holds: the stored visual id, or 0 when the FIXED stone that set it
    /// excludes the race.
    #[must_use]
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

    #[must_use]
    pub fn len(&self) -> usize {
        self.stones.len()
    }

    #[must_use]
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
        let finish = |stone: AppearanceStone, stones: &mut FxHashMap<i32, AppearanceStone>| {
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
                        "grade" => stone.add_crystal(text.parse().unwrap_or_default()),
                        "targetType" => stone.add_target(text.parse().unwrap_or_default()),
                        "bodyPart" => {
                            push_unique(&mut stone.body_parts, crate::item_data::slot_mask(&text));
                        }
                        "race" => {
                            if let Ok(r) = text.parse() {
                                stone.races.push(r);
                            }
                        }
                        "raceNot" => {
                            if let Ok(r) = text.parse() {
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
#[must_use]
pub fn hand_fits(hand: HandType, body_part: i64) -> bool {
    match hand {
        HandType::None => true,
        HandType::OneHanded => body_part == crate::item_data::SLOT_R_HAND,
        HandType::TwoHanded => body_part == crate::item_data::SLOT_LR_HAND,
    }
}

/// The `magicType` check against `isMagicWeapon()`.
#[must_use]
pub fn magic_fits(magic: MagicType, is_magic_weapon: bool) -> bool {
    match magic {
        MagicType::None => true,
        MagicType::Magical => is_magic_weapon,
        MagicType::Physical => !is_magic_weapon,
    }
}

/// The `armorType` check: only SHIELD and SIGIL are tested; any other armor
/// type passes.
#[must_use]
pub fn armor_fits(want: ArmorType, is_armor: bool, armor_type: ArmorType) -> bool {
    match want {
        ArmorType::Shield | ArmorType::Sigil => is_armor && armor_type == want,
        _ => true,
    }
}

/// `TimeUtil.parseDuration` in ms. Java throws on a malformed value; this
/// reads it as 0.
fn duration_ms(s: &str) -> i64 {
    commons::util::parse_duration_ms(s).unwrap_or(0)
}

/// `new AppearanceStone(StatSet)`, the attribute half.
fn new_stone(e: &quick_xml::events::BytesStart) -> AppearanceStone {
    let attr = |k: &str| xml::attr_str(e, k);
    let target = xml::attr_parse(e, "targetType").unwrap_or_default();
    let mut stone = AppearanceStone {
        id: xml::attr_i32(e, "id").unwrap_or(0),
        visual_id: xml::attr_i32(e, "visualId").unwrap_or(0),
        cost: xml::attr_i64(e, "cost").unwrap_or(0),
        life_time_ms: attr("lifeTime").map_or(0, |v| duration_ms(&v)),
        kind: xml::attr_parse(e, "type").unwrap_or_default(),
        weapon_type: xml::attr_parse(e, "weaponType").unwrap_or_default(),
        armor_type: xml::attr_parse(e, "armorType").unwrap_or_default(),
        hand_type: xml::attr_parse(e, "handType").unwrap_or_default(),
        magic_type: xml::attr_parse(e, "magicType").unwrap_or_default(),
        ..Default::default()
    };
    if target != AppearanceTargetType::None {
        stone.add_target(target);
    }
    // No grade: every grade the target type allows — accessories and "all"
    // also take no-grade items; `EVENT` never.
    if let Some(g) = attr("grade") {
        stone.add_crystal(g.parse().unwrap_or_default());
    } else {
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
    let body = crate::item_data::slot_mask(&attr("bodyPart").unwrap_or_else(|| "none".into()));
    if body != crate::item_data::SLOT_NONE {
        push_unique(&mut stone.body_parts, body);
    }
    if let Some(r) = xml::attr_parse(e, "race") {
        stone.races.push(r);
    }
    if let Some(r) = xml::attr_parse(e, "raceNot") {
        stone.races_not.push(r);
    }
    stone
}

/// `new AppearanceHolder(StatSet)`.
fn new_holder(e: &quick_xml::events::BytesStart) -> AppearanceHolder {
    let attr = |k: &str| xml::attr_str(e, k);
    AppearanceHolder {
        visual_id: xml::attr_i32(e, "id").unwrap_or(0),
        weapon_type: xml::attr_parse(e, "weaponType").unwrap_or_default(),
        armor_type: xml::attr_parse(e, "armorType").unwrap_or_default(),
        hand_type: xml::attr_parse(e, "handType").unwrap_or_default(),
        magic_type: xml::attr_parse(e, "magicType").unwrap_or_default(),
        body_part: crate::item_data::slot_mask(&attr("bodyPart").unwrap_or_else(|| "none".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::template::ItemTemplate;

    fn parse(content: &str) -> AppearanceData {
        let items = ItemData::from_templates(
            (1..=4)
                .map(|item_id| ItemTemplate {
                    item_id,
                    ..ItemTemplate::for_test()
                })
                .collect(),
        );
        let mut data = AppearanceData::default();
        data.parse(content, &items);
        data
    }

    #[test]
    fn a_stone_without_a_grade_takes_what_its_target_allows() {
        let data = parse(
            r#"<list>
            <appearance_stone id="1" type="NORMAL" targetType="WEAPON" />
            <appearance_stone id="2" type="NORMAL" targetType="ACCESSORY" />
            <appearance_stone id="3" type="NORMAL" targetType="WEAPON" grade="A" />
            <appearance_stone id="4" type="RESTORE" />
            <appearance_stone id="99" type="NORMAL" targetType="WEAPON" />
            </list>"#,
        );
        let grades = |id| &data.stone(id).unwrap().crystal_types;
        assert_eq!(grades(1).len(), 10);
        assert!(!grades(1).contains(&CrystalType::None));
        assert_eq!(grades(2).len(), 11, "accessories may have no grade");
        assert_eq!(grades(2)[0], CrystalType::None);
        assert!(!grades(2).contains(&CrystalType::Event));
        assert_eq!(*grades(3), [CrystalType::A]);
        assert!(grades(4).is_empty(), "no target, no grades");
        assert!(data.stone(99).is_none(), "no such item");
    }

    /// The child elements add to the attributes, and the lists keep the order
    /// of Java's `EnumSet`s whatever the file's.
    #[test]
    fn child_elements_add_grades_targets_parts_and_races() {
        let data = parse(
            r#"<list>
            <appearance_stone id="1" type="FIXED" visualId="70" lifeTime="15days" bodyPart="legs">
                <grade>S</grade><grade>D</grade><grade>S</grade>
                <targetType>ARMOR</targetType><targetType>WEAPON</targetType>
                <bodyPart>chest</bodyPart>
                <race>HUMAN</race><race>ELF</race>
                <raceNot>ELF</raceNot>
                <visual id="71" weaponType="SWORD" handType="ONE_HANDED" magicType="PHYISICAL" />
            </appearance_stone>
            </list>"#,
        );
        let stone = data.stone(1).unwrap();
        assert_eq!((stone.kind, stone.visual_id), (AppearanceType::Fixed, 70));
        assert_eq!(stone.life_time_ms, 15 * 86_400_000);
        assert_eq!(stone.crystal_types, [CrystalType::D, CrystalType::S]);
        assert_eq!(stone.first_target(), Some(AppearanceTargetType::Weapon));
        assert_eq!(
            stone.body_parts,
            [crate::item_data::SLOT_LEGS, crate::item_data::SLOT_CHEST]
        );
        assert!(stone.allows_race(Race::Human as i32));
        assert!(!stone.allows_race(Race::Elf as i32), "raceNot wins");
        assert!(!stone.allows_race(Race::Orc as i32), "not on the list");
        let look = stone.visuals[0];
        assert_eq!(look.visual_id, 71);
        assert_eq!(look.weapon_type, WeaponType::Sword);
        assert_eq!(look.hand_type, HandType::OneHanded);
        assert_eq!(look.magic_type, MagicType::Physical);
        assert_eq!(look.body_part, crate::item_data::SLOT_NONE);
    }
}
