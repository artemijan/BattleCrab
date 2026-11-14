//! Port of `EnchantItemGroupsData` + `EnchantItemData` (`data/EnchantItemGroups.xml`,
//! `data/EnchantItemData.xml`) — the enchant **chance engine**.
//!
//! Given the item being enchanted, a scroll's group id, and the item's current
//! enchant level, this resolves the success chance the way Java's
//! `EnchantScroll.getChance` / `EnchantItemGroupsData.getItemGroup` do:
//!
//! 1. Pick the scroll group (`<enchantScrollGroup id=…>`) — this dist ships a
//!    single group `0`, the default enchant route.
//! 2. Walk the group's `<enchantRate>` rate-items in document order; the first
//!    whose `slot` mask intersects the item's `bodypart`, whose `magicWeapon`
//!    flag matches, and (if given) whose `itemId` set contains the item wins
//!    (Java `EnchantRateItem.validate` + `EnchantScrollGroup.getRateGroup`).
//! 3. That rate-item names an `<enchantRateGroup>` (`ARMOR_GROUP`,
//!    `FULL_ARMOR_GROUP`, `FIGHTER_WEAPON_GROUP`, `MAGE_WEAPON_GROUP`); its
//!    `<current enchant="min-max" chance=…>` ranges give the chance for the
//!    current enchant level (Java `EnchantItemGroup.getChance`).
//! 4. A scroll with `safeEnchant > current` returns 100 (`EnchantScroll.getChance`).
//!
//! `EnchantItemData.xml` supplies the special/branded scrolls (their
//! `targetGrade`, `maxEnchant`, `safeEnchant`, `bonusRate`, and optional
//! `<item>` whitelist). The standard grade scrolls (Enchant Weapon/Armor D–S)
//! are **not** listed there — they fall back to scroll group `0` with no safe
//! level and no bonus, i.e. pure `group.getChance(current)`.
//!
//! Scope note: this is the pure data + chance core. The client enchant flow
//! (the `RequestExAddEnchantScrollItem` / `RequestExTryToPutEnchant*` /
//! `RequestEnchantItem` Ex-packet handshake, the `EnchantItemRequest` state,
//! and the success/fail item mutation) is a separate layer built on top of it.

use std::collections::{HashMap, HashSet};

use quick_xml::events::Event;
use tracing::info;

use super::item_data::kinds::CrystalType;
use super::item_data::slot_mask;
use super::item_data::template::ItemTemplate;
use crate::data::xml;
use crate::data::xml::attr_str as attr;

pub const GROUPS_FILE: &str = "data/EnchantItemGroups.xml";
pub const ITEMS_FILE: &str = "data/EnchantItemData.xml";

/// One `<current enchant="min-max" chance=…>` row (Java `RangeChanceHolder`).
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct RangeChance {
    min: i32,
    max: i32,
    chance: f64,
}

/// An `<enchantRateGroup>` — a named ladder of per-enchant-level chances
/// (Java `EnchantItemGroup`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct EnchantItemGroup {
    chances: Vec<RangeChance>,
}

impl EnchantItemGroup {
    /// `EnchantItemGroup.getChance(index)`: the first range containing `index`,
    /// else the last range's chance, else `-1` when the group is empty.
    fn chance(&self, index: i32) -> f64 {
        if self.chances.is_empty() {
            return -1.0;
        }
        for h in &self.chances {
            if h.min <= index && index <= h.max {
                return h.chance;
            }
        }
        self.chances.last().map(|h| h.chance).unwrap_or(-1.0)
    }

    /// `EnchantItemGroup.getMaximumEnchant`: the highest range end with a
    /// positive chance, plus one (`0` when none has one).
    fn maximum_enchant(&self) -> i32 {
        self.chances
            .iter()
            .filter(|h| h.chance > 0.0)
            .map(|h| h.max)
            .fold(-1, i32::max)
            + 1
    }
}

/// One `<enchantRate group=…>` binding inside a scroll group (Java
/// `EnchantRateItem`): matches items by slot mask, magic-weapon flag, and/or an
/// explicit item-id whitelist, and points at a named rate group.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct EnchantRateItem {
    group_name: String,
    /// OR of every `<item slot=…>` mask; `0` means "no slot restriction".
    slot: i64,
    /// `<item magicWeapon=…>`; `None` means "don't care".
    magic_weapon: Option<bool>,
    /// `<item itemId=…>` whitelist; empty means "any item".
    item_ids: HashSet<i32>,
}

impl EnchantRateItem {
    /// Java `EnchantRateItem.validate`.
    fn validate(&self, template: &ItemTemplate, is_magic_weapon: bool) -> bool {
        if !self.item_ids.is_empty() && !self.item_ids.contains(&template.item_id) {
            return false;
        }
        if self.slot != 0 && (template.body_part & self.slot) == 0 {
            return false;
        }
        self.magic_weapon.is_none_or(|m| m == is_magic_weapon)
    }
}

/// An `<enchantScrollGroup id=…>` — an ordered list of rate-item bindings
/// (Java `EnchantScrollGroup`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct EnchantScrollGroup {
    rate_groups: Vec<EnchantRateItem>,
}

/// A branded scroll from `EnchantItemData.xml` (Java `EnchantScroll`), narrowed
/// to the chance-relevant fields.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnchantScroll {
    pub id: i32,
    /// `targetGrade` (Java `getGrade()`), matched against the item's
    /// `crystalTypePlus` in `isValid`. `None` grade = "any / ungraded".
    pub target_grade: CrystalType,
    /// `minEnchant` (0 = no minimum).
    pub min_enchant: i32,
    /// `maxEnchant` (Java default 127).
    pub max_enchant: i32,
    /// `safeEnchant` — below this the chance is forced to 100.
    pub safe_enchant: i32,
    /// `bonusRate` — flat percentage added to the resolved group chance.
    pub bonus_rate: f64,
    /// `scrollGroupId` (default 0).
    pub scroll_group_id: i32,
    /// `randomEnchantMin`/`Max` — the success **step**, rolled inclusively.
    /// Java `AbstractEnchantItem`: min defaults to 1 and max defaults to *min*,
    /// so a scroll with neither attribute is a plain `+1` and the 20 rows that
    /// do carry them are the only ones that behave differently.
    pub random_min: i32,
    pub random_max: i32,
    /// `randomEnchantChance` (default 50) — the percent chance the step is
    /// rolled over the range at all; otherwise it is `randomEnchantMin`.
    pub random_chance: i32,
    /// `isBlessed` (Java `isActionBlessed`): a whitelist-free scroll then
    /// fits any weapon of exactly its grade. No row on this dist sets it.
    pub action_blessed: bool,
    /// `<item id=…>` whitelist; empty = the scroll works on any matching item.
    pub item_ids: HashSet<i32>,
}

/// A support item from `EnchantItemData.xml` `<support>` (Java
/// `EnchantSupportItem`): raises the success chance and can widen the success
/// step. Weapon/blessed/giant classification comes from the item's
/// `EtcItemType` at use time (like scrolls).
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct EnchantSupport {
    pub id: i32,
    pub target_grade: CrystalType,
    pub min_enchant: i32,
    pub max_enchant: i32,
    /// `bonusRate` — added to the scroll chance.
    pub bonus_rate: f64,
    /// `randomEnchantMin`/`Max` (default 1) — the success step this support
    /// grants instead of the scroll's.
    pub random_min: i32,
    pub random_max: i32,
    /// `randomEnchantChance` (default 50), as on the scroll.
    pub random_chance: i32,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnchantData {
    item_groups: HashMap<String, EnchantItemGroup>,
    scroll_groups: HashMap<i32, EnchantScrollGroup>,
    scrolls: HashMap<i32, EnchantScroll>,
    supports: HashMap<i32, EnchantSupport>,
    /// `EnchantItemGroupsData._maxWeaponEnchant` / `_maxArmorEnchant` /
    /// `_maxAccessoryEnchant` — the ceilings `OverEnchantProtection` measures
    /// against. Java does not read them from a field in the XML: it *infers*
    /// them from each `<enchantRateGroup>`'s **name**, taking the highest
    /// `enchant` range with a non-zero chance from every group whose name
    /// contains `WEAPON`, or one of `ACCESSORIES`/`RING`/`EARRING`/`NECK`,
    /// or neither (armour). After the load an accessory ceiling of 0 takes
    /// the armour one ("in case there is no accessories group set"), and all
    /// three are raised by 1, so an item *at* the highest listed level passes.
    pub max_weapon_enchant: i32,
    pub max_armor_enchant: i32,
    pub max_accessory_enchant: i32,
}

impl EnchantData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{GROUPS_FILE}")) {
            data.parse_groups(&content);
        }
        // "In case there is no accessories group set."
        if data.max_accessory_enchant == 0 {
            data.max_accessory_enchant = data.max_armor_enchant;
        }
        // "Max enchant values are set to current max enchant + 1."
        data.max_weapon_enchant += 1;
        data.max_armor_enchant += 1;
        data.max_accessory_enchant += 1;
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{ITEMS_FILE}")) {
            data.parse_scrolls(&content);
        }
        info!(
            "EnchantData: Loaded {} rate groups, {} scroll groups, {} scrolls, {} supports.",
            data.item_groups.len(),
            data.scroll_groups.len(),
            data.scrolls.len(),
            data.supports.len()
        );
        data
    }

    pub fn empty() -> Self {
        Self::default()
    }

    /// `getItemGroup(name).getMaximumEnchant()`, or `-2` for a missing
    /// group — the sentinel `MultisellData` tests against.
    pub fn group_maximum_enchant(&self, name: &str) -> i32 {
        self.item_groups
            .get(name)
            .map_or(-2, EnchantItemGroup::maximum_enchant)
    }

    /// A branded scroll's definition, if `item_id` is one.
    /// Every scroll id in the file — for censuses and range invariants.
    #[cfg(test)]
    pub fn scroll_ids(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.scrolls.keys().copied().collect();
        v.sort_unstable();
        v
    }

    pub fn scroll(&self, item_id: i32) -> Option<&EnchantScroll> {
        self.scrolls.get(&item_id)
    }

    /// A support item's definition, if `item_id` is one.
    pub fn support(&self, item_id: i32) -> Option<&EnchantSupport> {
        self.supports.get(&item_id)
    }

    /// Essence's EnchantItemData.xml ships no `<support>`; tests add one.
    #[cfg(test)]
    pub fn insert_support_for_test(&mut self, support: EnchantSupport) {
        self.supports.insert(support.id, support);
    }

    /// Resolve the named rate group for an item under a scroll group
    /// (Java `EnchantItemGroupsData.getItemGroup`), then read its chance for
    /// `current_enchant`. Returns `None` when the scroll group is unknown or no
    /// rate-item matches (Java's two `null`/`-1` warning paths).
    fn group_chance(
        &self,
        template: &ItemTemplate,
        is_magic_weapon: bool,
        scroll_group_id: i32,
        current_enchant: i32,
    ) -> Option<f64> {
        let group = self.scroll_groups.get(&scroll_group_id)?;
        let rate = group
            .rate_groups
            .iter()
            .find(|r| r.validate(template, is_magic_weapon))?;
        let item_group = self.item_groups.get(&rate.group_name)?;
        Some(item_group.chance(current_enchant))
    }

    /// The base success chance (before player `ENCHANT_RATE` stat and support
    /// items), following `EnchantScroll.getChance`: `safeEnchant` short-circuit
    /// to 100, else the resolved rate-group chance. `safe_enchant`/`bonus_rate`
    /// come from the branded scroll ([`EnchantScroll`]) or are 0 for a standard
    /// grade scroll. Returns `-1.0` when the item can't be resolved (Java's
    /// error sentinel).
    pub fn base_chance(
        &self,
        template: &ItemTemplate,
        is_magic_weapon: bool,
        scroll_group_id: i32,
        current_enchant: i32,
        safe_enchant: i32,
        bonus_rate: f64,
    ) -> f64 {
        let Some(chance) =
            self.group_chance(template, is_magic_weapon, scroll_group_id, current_enchant)
        else {
            return -1.0;
        };
        if chance < 0.0 {
            return -1.0;
        }
        if safe_enchant > 0 && current_enchant < safe_enchant {
            return 100.0;
        }
        (chance + bonus_rate).min(100.0)
    }

    /// The `OverEnchantProtection` test shared by Java's `EnterWorld` and
    /// `UseItem`: a weapon past the weapon ceiling, a `TYPE2_ACCESSORY` item
    /// past the accessory one, or any other armour past the armour one. The
    /// caller checks `isEquipable` first.
    pub fn is_over_enchanted(&self, template: &ItemTemplate, enchant_level: i32) -> bool {
        use crate::data::item_data::{TYPE2_ACCESSORY, kinds::ItemKind};
        (template.kind == ItemKind::Weapon && enchant_level > self.max_weapon_enchant)
            || (template.type2 == TYPE2_ACCESSORY && enchant_level > self.max_accessory_enchant)
            || (template.kind == ItemKind::Armor
                && template.type2 != TYPE2_ACCESSORY
                && enchant_level > self.max_armor_enchant)
    }

    /// Whether `scroll` may enchant `target` at its current level, mirroring
    /// `EnchantScroll.isValid` + `AbstractEnchantItem.isValid` for the
    /// no-support case:
    ///
    /// - if the scroll has an item whitelist, the target must be in it;
    /// - otherwise the target must not be whitelisted by some *other* scroll;
    /// - the target must be enchantable and not at its enchant limit;
    /// - a weapon scroll only fits weapons, an armor scroll only fits
    ///   armor/accessories (`isValidItemType` on `type2`);
    /// - the target's current level must be within `[minEnchant, maxEnchant)`;
    /// - the scroll's `targetGrade` must equal the target's `crystalTypePlus`.
    ///
    /// `scroll_is_weapon` is the scroll template's `EtcItemType::is_enchant_weapon`.
    pub fn is_target_valid(
        &self,
        scroll: &EnchantScroll,
        scroll_is_weapon: bool,
        target: &ItemTemplate,
        target_enchant: i32,
        gates: TargetGates,
    ) -> bool {
        if !scroll.item_ids.is_empty() {
            if !scroll.item_ids.contains(&target.item_id) {
                return false;
            }
        } else if scroll.action_blessed
            && target.type2 == super::item_data::TYPE2_WEAPON
            && target.crystal_type == scroll.target_grade
        {
            // Essence: an action-blessed scroll without a whitelist fits any
            // weapon of its own grade, skipping every other check.
            return true;
        } else if self.scrolls.values().any(|s| {
            s.id != scroll.id && !s.item_ids.is_empty() && s.item_ids.contains(&target.item_id)
        }) {
            // An item claimed by a branded scroll's whitelist can't be
            // enchanted by a generic scroll.
            return false;
        }

        accepts_target(
            target,
            target_enchant,
            scroll_is_weapon,
            scroll.min_enchant,
            scroll.max_enchant,
            scroll.target_grade,
            gates,
        )
    }

    /// Whether a support item is compatible with the scroll + target (Java
    /// `EnchantScroll.isValid`'s support branch + `AbstractEnchantItem.isValid`
    /// on the support). The `*_flags` tuples are `(is_weapon, is_blessed,
    /// is_giant)` from each item's `EtcItemType`; a standard scroll + a plain
    /// `INC_PROP` support reduces to matching weapon/armor and the grade/range.
    #[allow(clippy::too_many_arguments)]
    pub fn is_support_valid(
        &self,
        scroll_flags: (bool, bool, bool, bool), // (is_weapon, is_blessed, is_blessed_down, is_giant)
        support: &EnchantSupport,
        support_flags: (bool, bool, bool), // (is_weapon, is_blessed, is_giant)
        target: &ItemTemplate,
        target_enchant: i32,
        gates: TargetGates,
    ) -> bool {
        let (scroll_weapon, scroll_blessed, scroll_blessed_down, scroll_giant) = scroll_flags;
        let (support_weapon, support_blessed, support_giant) = support_flags;
        // Blessed/giant flags must agree between scroll and support.
        if scroll_blessed != support_blessed
            || scroll_blessed_down != support_blessed
            || scroll_giant != support_giant
        {
            return false;
        }
        // A weapon support only fits a weapon scroll and vice-versa.
        if support_weapon != scroll_weapon {
            return false;
        }
        // `AbstractEnchantItem.isValid(item)` for the support itself. It
        // re-runs the target checks, so it takes the same blacklist gate.
        accepts_target(
            target,
            target_enchant,
            support_weapon,
            support.min_enchant,
            support.max_enchant,
            support.target_grade,
            gates,
        )
    }

    // ---- parsing -------------------------------------------------------

    fn parse_groups(&mut self, content: &str) {
        // Which top-level block we're inside, plus the accumulator for it.
        let mut cur_group_name: Option<String> = None;
        let mut cur_group = EnchantItemGroup::default();
        let mut cur_scroll_id: Option<i32> = None;
        let mut cur_scroll = EnchantScrollGroup::default();
        let mut cur_rate: Option<EnchantRateItem> = None;

        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "enchantRateGroup" => {
                        cur_group_name = attr(&e, "name");
                        cur_group = EnchantItemGroup::default();
                    }
                    "current" => {
                        if let (Some(range), Some(chance)) = (
                            attr(&e, "enchant"),
                            attr(&e, "chance").and_then(|s| s.parse::<f64>().ok()),
                        ) && let Some((min, max)) = parse_range(&range)
                        {
                            cur_group.chances.push(RangeChance { min, max, chance });
                        }
                    }
                    "enchantScrollGroup" => {
                        cur_scroll_id = attr(&e, "id").and_then(|s| s.parse().ok());
                        cur_scroll = EnchantScrollGroup::default();
                    }
                    "enchantRate" => {
                        let mut r = EnchantRateItem::default();
                        r.group_name = attr(&e, "group").unwrap_or_default();
                        cur_rate = Some(r);
                    }
                    "item" => {
                        if let Some(r) = cur_rate.as_mut() {
                            if let Some(slot) = attr(&e, "slot") {
                                r.slot |= slot_mask(&slot);
                            }
                            if let Some(m) = attr(&e, "magicWeapon") {
                                r.magic_weapon = Some(m == "true");
                            }
                            if let Some(id) = attr(&e, "itemId").and_then(|s| s.parse().ok()) {
                                r.item_ids.insert(id);
                            }
                        }
                    }
                    _ => {}
                },
                Event::End(e) => match e.name().as_ref() {
                    "enchantRateGroup" => {
                        if let Some(name) = cur_group_name.take() {
                            // Java's "Try to get a generic max value" block,
                            // which runs per `<current>` row; folded to the
                            // group's own maximum here, which is the same
                            // number.
                            let group_max = cur_group
                                .chances
                                .iter()
                                .filter(|c| c.chance > 0.0)
                                .map(|c| c.max)
                                .max()
                                .unwrap_or(0);
                            let upper = name.to_ascii_uppercase();
                            let slot = if upper.contains("WEAPON") {
                                &mut self.max_weapon_enchant
                            } else if ["ACCESSORIES", "RING", "EARRING", "NECK"]
                                .iter()
                                .any(|k| upper.contains(k))
                            {
                                &mut self.max_accessory_enchant
                            } else {
                                &mut self.max_armor_enchant
                            };
                            *slot = (*slot).max(group_max);
                            self.item_groups
                                .insert(name, std::mem::take(&mut cur_group));
                        }
                    }
                    "enchantRate" => {
                        if let Some(r) = cur_rate.take() {
                            cur_scroll.rate_groups.push(r);
                        }
                    }
                    "enchantScrollGroup" => {
                        if let Some(id) = cur_scroll_id.take() {
                            self.scroll_groups
                                .insert(id, std::mem::take(&mut cur_scroll));
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn parse_scrolls(&mut self, content: &str) {
        let mut cur: Option<EnchantScroll> = None;

        for event in xml::events(content) {
            match event {
                // Self-closing `<enchant .../>` (no whitelist) — build and store
                // at once; the child-bearing form is the `Start`/`End` arms below.
                Event::Empty(e) if e.name().as_ref() == "enchant" => {
                    if let Some(s) = build_scroll(&e) {
                        self.scrolls.insert(s.id, s);
                    }
                }
                Event::Start(e) if e.name().as_ref() == "enchant" => {
                    cur = build_scroll(&e);
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "item" => {
                    if let (Some(c), Some(id)) =
                        (cur.as_mut(), attr(&e, "id").and_then(|s| s.parse().ok()))
                    {
                        c.item_ids.insert(id);
                    }
                }
                Event::End(e) if e.name().as_ref() == "enchant" => {
                    if let Some(c) = cur.take() {
                        self.scrolls.insert(c.id, c);
                    }
                }
                // `<support .../>` — always self-closing.
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "support" => {
                    if let Some(s) = build_support(&e) {
                        self.supports.insert(s.id, s);
                    }
                }
                _ => {}
            }
        }
    }
}

/// `AbstractEnchantItem.isValid(item)` plus the grade/range check — the tail
/// [`EnchantData::is_target_valid`] and [`EnchantData::is_support_valid`] run
/// identically, differing only in which item (the scroll or the support)
/// supplies `is_weapon` and the bounds: the target must be enchantable, below
/// its enchant limit, of the matching weapon/armor `type2`, inside
/// `[min_enchant, max_enchant)`, and of the enchant item's own grade.
/// The `Player.ini` gate the enchant target check needs but the data layer
/// cannot reach: the blacklist half of `ItemTemplate.isEnchantable()`. Passed
/// in rather than read here so `EnchantData` stays a pure view of the
/// datapack. (`DisableOverEnchanting` is `RequestEnchantItem`'s own clause,
/// checked there.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TargetGates {
    /// `binarySearch(ENCHANT_BLACKLIST, id) < 0` — already resolved for this
    /// item by the caller.
    pub blacklisted: bool,
}

fn accepts_target(
    target: &ItemTemplate,
    target_enchant: i32,
    is_weapon: bool,
    min_enchant: i32,
    max_enchant: i32,
    target_grade: CrystalType,
    gates: TargetGates,
) -> bool {
    // `ItemTemplate.isEnchantable()` is
    // `(binarySearch(ENCHANT_BLACKLIST, _itemId) < 0) && _enchantable` — the
    // blacklist is a veto *on top of* the template flag, not a substitute.
    if gates.blacklisted || !target.is_enchantable() {
        return false;
    }
    // `isValid`'s enchant-limit clause, ungated. (`RequestEnchantItem`
    // repeats it behind `DISABLE_OVER_ENCHANTING`, a no-op over this one.)
    if target.enchant_limit != 0 && target_enchant == target.enchant_limit {
        return false;
    }
    // isValidItemType(type2): a weapon item ↔ weapon; an armor item ↔
    // armor/accessory.
    let type_ok = match target.type2 {
        super::item_data::TYPE2_WEAPON => is_weapon,
        super::item_data::TYPE2_SHIELD_ARMOR | super::item_data::TYPE2_ACCESSORY => !is_weapon,
        _ => false,
    };
    if !type_ok {
        return false;
    }
    if (min_enchant != 0 && target_enchant < min_enchant)
        || (max_enchant != 0 && target_enchant >= max_enchant)
    {
        return false;
    }
    target_grade == target.crystal_type.plus()
}

/// Build an [`EnchantSupport`] from a `<support …>` element's attributes.
fn build_support(e: &quick_xml::events::BytesStart) -> Option<EnchantSupport> {
    let id = attr(e, "id").and_then(|s| s.parse().ok())?;
    let min = attr(e, "randomEnchantMin")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    Some(EnchantSupport {
        id,
        target_grade: CrystalType::from_name(attr(e, "targetGrade").as_deref()),
        min_enchant: attr(e, "minEnchant")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        max_enchant: attr(e, "maxEnchant")
            .and_then(|s| s.parse().ok())
            .unwrap_or(127),
        bonus_rate: attr(e, "bonusRate")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0),
        random_min: min,
        random_max: attr(e, "randomEnchantMax")
            .and_then(|s| s.parse().ok())
            .unwrap_or(min),
        random_chance: attr(e, "randomEnchantChance")
            .and_then(|s| s.parse().ok())
            .unwrap_or(50),
    })
}

/// Build an [`EnchantScroll`] from an `<enchant …>` element's attributes
/// (shared by the self-closing and child-bearing forms).
fn build_scroll(e: &quick_xml::events::BytesStart) -> Option<EnchantScroll> {
    let id = attr(e, "id").and_then(|s| s.parse().ok())?;
    let min = attr(e, "randomEnchantMin")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    Some(EnchantScroll {
        id,
        target_grade: CrystalType::from_name(attr(e, "targetGrade").as_deref()),
        min_enchant: attr(e, "minEnchant")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        max_enchant: attr(e, "maxEnchant")
            .and_then(|s| s.parse().ok())
            .unwrap_or(127),
        safe_enchant: attr(e, "safeEnchant")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        bonus_rate: attr(e, "bonusRate")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0),
        scroll_group_id: attr(e, "scrollGroupId")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        random_min: min,
        random_max: attr(e, "randomEnchantMax")
            .and_then(|s| s.parse().ok())
            .unwrap_or(min),
        random_chance: attr(e, "randomEnchantChance")
            .and_then(|s| s.parse().ok())
            .unwrap_or(50),
        action_blessed: attr(e, "isBlessed").is_some_and(|s| s.eq_ignore_ascii_case("true")),
        item_ids: HashSet::new(),
    })
}

/// `"0-2"` → `(0, 2)`, `"30-65535"` → `(30, 65535)`, `"5"` → `(5, 5)`.
fn parse_range(range: &str) -> Option<(i32, i32)> {
    if let Some((a, b)) = range.split_once('-') {
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    } else {
        let n = range.trim().parse().ok()?;
        Some((n, n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::item_data::kinds::ItemKind;
    use crate::data::item_data::{
        SLOT_FULL_ARMOR, SLOT_HEAD, SLOT_R_HAND, TYPE2_SHIELD_ARMOR, TYPE2_WEAPON,
    };

    const DIST: &str = crate::data::DIST_GAME;

    /// Minimal template carrying only the fields the enchant resolver reads
    /// (item id, body part, type2, grade).
    fn template(item_id: i32, body_part: i64, type2: i32) -> ItemTemplate {
        ItemTemplate {
            allow_self_resurrection: false,
            attributes: Default::default(),
            trade_flags: Default::default(),
            pre_conditions: Vec::new(),
            is_oly_restricted: false,
            is_event_restricted: false,
            for_npc: false,
            change_weapon_id: 0,
            ensoul_normal_slots: 0,
            ensoul_special_slots: 0,
            time: -1,
            duration: -1,
            immediate_effect: false,
            ex_immediate_effect: false,
            default_action: crate::data::item_data::kinds::ActionType::Other,
            item_id,
            name: String::new(),
            additional_name: String::new(),
            kind: if type2 == TYPE2_WEAPON {
                ItemKind::Weapon
            } else {
                ItemKind::Armor
            },
            crystal_type: CrystalType::D,
            blessed: false,
            immortality_weapon: false,
            crystal_count: 0,
            attack_radius: 40,
            attack_angle: 0,
            mp_consume: 0,
            reduced_mp_consume: 0,
            reduced_mp_consume_chance: 0,
            body_part,
            weight: 0,
            is_stackable: false,
            is_infinite: false,
            type1: 0,
            type2,
            is_quest_item: false,
            is_sellable: true,
            is_freightable: false,
            price: 0,
            handler: Default::default(),
            capsuled_items: Vec::new(),
            extractable_count_min: 0,
            extractable_count_max: 0,
            item_skills: Vec::new(),
            typed_skills: Vec::new(),
            equip_reuse_delay_ms: 0,
            reuse_delay: 0,
            shared_reuse_group: 0,
            etc_item_type: crate::data::item_data::kinds::EtcItemType::Other,
            enchant_enabled: false,
            enchant_limit: 0,
            gear_score: 0,
            is_magic_weapon: false,
            is_appearanceable: false,
        }
    }

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn armor_group_chance_ladder() {
        let d = EnchantData::load_from(DIST);
        let helm = template(100, SLOT_HEAD, TYPE2_SHIELD_ARMOR);
        // ARMOR_GROUP: 0-3 => 100, 4 => 70, 5 => 50, 6 => 40, 7 => 30,
        // 8-9 => 20; past +9 Java's getChance falls back to the last row (20).
        for (enchant, want) in [
            (0, 100.0),
            (3, 100.0),
            (4, 70.0),
            (5, 50.0),
            (6, 40.0),
            (7, 30.0),
            (8, 20.0),
            (9, 20.0),
            (30, 20.0),
        ] {
            let got = d.base_chance(&helm, false, 0, enchant, 0, 0.0);
            assert!(
                approx(got, want),
                "helm @+{enchant}: got {got}, want {want}"
            );
        }
    }

    #[test]
    fn full_armor_resolves_its_own_group() {
        let d = EnchantData::load_from(DIST);
        // Essence gives FULL_ARMOR_GROUP the same ladder as ARMOR_GROUP, so
        // the chance alone cannot tell them apart: check the resolved row.
        let full = template(101, SLOT_FULL_ARMOR, TYPE2_SHIELD_ARMOR);
        let chest = template(102, crate::data::item_data::SLOT_CHEST, TYPE2_SHIELD_ARMOR);
        let group = |t: &ItemTemplate| {
            d.scroll_groups[&0]
                .rate_groups
                .iter()
                .find(|r| r.validate(t, false))
                .map(|r| r.group_name.clone())
        };
        assert_eq!(group(&full).as_deref(), Some("FULL_ARMOR_GROUP"));
        assert_eq!(group(&chest).as_deref(), Some("ARMOR_GROUP"));
        assert!(approx(d.base_chance(&full, false, 0, 4, 0, 0.0), 70.0));
        assert!(approx(d.base_chance(&chest, false, 0, 5, 0, 0.0), 50.0));
    }

    #[test]
    fn weapon_group_chance() {
        let d = EnchantData::load_from(DIST);
        let sword = template(103, SLOT_R_HAND, TYPE2_WEAPON);
        // Fighter/mage weapon groups share the same ladder, so magic flag is moot.
        assert!(approx(d.base_chance(&sword, false, 0, 3, 0, 0.0), 100.0));
        assert!(approx(d.base_chance(&sword, true, 0, 3, 0, 0.0), 100.0));
        assert!(approx(d.base_chance(&sword, false, 0, 5, 0, 0.0), 60.0));
        assert!(approx(d.base_chance(&sword, true, 0, 8, 0, 0.0), 30.0));
        // Scroll group 1 routes the same weapon through ADEN_WEAPON_GROUP.
        assert!(approx(d.base_chance(&sword, false, 1, 5, 0, 0.0), 70.0));
        assert!(approx(d.base_chance(&sword, false, 1, 15, 0, 0.0), 5.0));
    }

    #[test]
    fn safe_enchant_forces_full_chance() {
        let d = EnchantData::load_from(DIST);
        let helm = template(104, SLOT_HEAD, TYPE2_SHIELD_ARMOR);
        // +6 would be 40%, but a safe level above the current forces 100.
        assert!(approx(d.base_chance(&helm, false, 0, 6, 7, 0.0), 100.0));
        // At/above the safe level the group chance applies again.
        assert!(approx(d.base_chance(&helm, false, 0, 7, 7, 0.0), 30.0));
    }

    #[test]
    fn bonus_rate_adds_and_caps_at_100() {
        let d = EnchantData::load_from(DIST);
        let helm = template(105, SLOT_HEAD, TYPE2_SHIELD_ARMOR);
        // +8 armor is 20%; a +15 bonus → 35, a +90 bonus caps at 100.
        assert!(approx(d.base_chance(&helm, false, 0, 8, 0, 15.0), 35.0));
        assert!(approx(d.base_chance(&helm, false, 0, 8, 0, 90.0), 100.0));
    }

    #[test]
    fn unknown_scroll_group_returns_error_sentinel() {
        let d = EnchantData::load_from(DIST);
        let helm = template(106, SLOT_HEAD, TYPE2_SHIELD_ARMOR);
        assert_eq!(d.base_chance(&helm, false, 999, 0, 0, 0.0), -1.0);
    }

    #[test]
    fn branded_scrolls_parsed_from_item_data() {
        let d = EnchantData::load_from(DIST);
        // Scroll: Enchant Aden Weapon — D grade, +16 cap, safe +4, routed
        // through scroll group 1 and whitelisted to the twelve Aden weapons.
        let s = d.scroll(93038).expect("scroll 93038");
        assert_eq!(s.target_grade, CrystalType::D);
        assert_eq!((s.max_enchant, s.safe_enchant), (16, 4));
        assert_eq!(s.scroll_group_id, 1);
        assert_eq!(s.item_ids.len(), 12);
        assert!(s.item_ids.contains(&93028));
        // A plain grade scroll: no whitelist, Java's default cap of 127.
        let plain = d.scroll(729).expect("scroll 729");
        assert_eq!(plain.target_grade, CrystalType::A);
        assert_eq!((plain.max_enchant, plain.safe_enchant), (127, 4));
        assert!(plain.item_ids.is_empty());
        // Incredible Enhancement Stone: +8..+10 window and a bonusRate of 1.
        let stone = d.scroll(98040).expect("scroll 98040");
        assert_eq!((stone.min_enchant, stone.max_enchant), (8, 10));
        assert!(approx(stone.bonus_rate, 1.0));
        assert_eq!(stone.scroll_group_id, 4);
    }
}

#[cfg(test)]
mod random_range_tests {
    use super::*;

    const DIST: &str = crate::data::DIST_GAME;

    /// The dist's own ranges, and the invariant every scroll must satisfy.
    ///
    /// Note what this canNOT show: `randomEnchantMax`'s default. Java's is
    /// `_randomEnchantMin`, but **every** row in this file that omits `max`
    /// also leaves `min` at its default of 1, so `unwrap_or(min)` and
    /// `unwrap_or(1)` are indistinguishable here — sabotaging the default to 1
    /// leaves this test green. [`max_defaults_to_min_not_to_one`] pins it
    /// against a synthetic element instead, which is the only way to see it.
    #[test]
    fn the_dist_random_ranges_are_sane() {
        let data = EnchantData::load_from(DIST);

        // No attributes at all — an ordinary Scroll: Enchant Weapon (D).
        let plain = data.scroll(955).expect("955 loaded");
        assert_eq!(
            (plain.random_min, plain.random_max),
            (1, 1),
            "a scroll with neither attribute is a flat +1"
        );

        // Both attributes — the Giant's Scroll a player can earn from Q375.
        let ranged = data.scroll(33808).expect("33808 loaded");
        assert_eq!((ranged.random_min, ranged.random_max), (1, 3));

        // A non-positive span would make the step roll's `max - min + 1` zero
        // or negative, which `World::roll` would clamp rather than reject.
        for id in data.scroll_ids() {
            let s = data.scroll(id).unwrap();
            assert!(
                s.random_min >= 1 && s.random_max >= s.random_min,
                "scroll {id} has range {}..{}",
                s.random_min,
                s.random_max
            );
        }
    }

    /// Java `AbstractEnchantItem`: `_randomEnchantMax = set.getInt(
    /// "randomEnchantMax", _randomEnchantMin)` — the fallback is **min**, not 1
    /// and not the 127 `maxEnchant` uses. No row on this dist can tell the two
    /// apart (see above), so this drives the builders directly: a scroll with
    /// `min=2` and no `max` must be a flat +2, and would silently become a
    /// 1..2 roll under the wrong default.
    #[test]
    fn max_defaults_to_min_not_to_one() {
        use quick_xml::events::BytesStart;

        let e = BytesStart::from_content(r#"enchant id="1" randomEnchantMin="2""#, "enchant".len());
        let s = build_scroll(&e).expect("builds");
        assert_eq!((s.random_min, s.random_max), (2, 2));

        // And the support side, which shares the rule.
        let e = BytesStart::from_content(r#"support id="2" randomEnchantMin="4""#, "support".len());
        let s = build_support(&e).expect("builds");
        assert_eq!((s.random_min, s.random_max), (4, 4));
    }
}
