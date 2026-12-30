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

use rustc_hash::{FxHashMap, FxHashSet};

use quick_xml::events::Event;
use tracing::info;

use super::item_data::kinds::CrystalType;
use super::item_data::slot_mask;
use super::item_data::template::ItemTemplate;
use crate::xml;
use crate::xml::attr_str as attr;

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
    item_ids: FxHashSet<i32>,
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
    /// `<item id=… altScrollGroupId=…>` whitelist (Java `_items`): item id →
    /// the scroll group read for it, `scroll_group_id` when the row names
    /// none. Empty = the scroll works on any matching item.
    pub item_ids: FxHashMap<i32, i32>,
}

impl EnchantScroll {
    /// `_items.getOrDefault(itemId, _scrollGroupId)` — the group
    /// `getChance` reads. Round 17: the per-item `altScrollGroupId` was not
    /// parsed (no dist row uses it).
    pub fn scroll_group_for(&self, item_id: i32) -> i32 {
        self.item_ids
            .get(&item_id)
            .copied()
            .unwrap_or(self.scroll_group_id)
    }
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
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnchantData {
    item_groups: FxHashMap<String, EnchantItemGroup>,
    scroll_groups: FxHashMap<i32, EnchantScrollGroup>,
    scrolls: FxHashMap<i32, EnchantScroll>,
    supports: FxHashMap<i32, EnchantSupport>,
    /// `EnchantItemGroupsData._maxWeaponEnchant` / `_maxArmorEnchant` /
    /// `_maxAccessoryEnchant` — the ceilings `OverEnchantProtection` measures
    /// against. Java does not read them from a field in the XML: it *infers*
    /// them from each `<enchantRateGroup>`'s **name**, taking the highest
    /// `enchant` range with a non-zero chance from every group whose name
    /// contains `WEAPON`, or one of `ACCESSORIES`/`RING`/`EARRING`/`NECK`,
    /// or neither (armour).
    ///
    /// After the parse a missing accessory ceiling takes the armour one, and
    /// all three get +1 (Salvation `parseDocument`'s tail).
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

    /// No groups or scrolls, but the dist's derived ceilings (30 each), so a
    /// test world's enchanted gear is not read as over a ceiling of 0.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test() -> Self {
        Self {
            max_weapon_enchant: 30,
            max_armor_enchant: 30,
            max_accessory_enchant: 30,
            ..Self::default()
        }
    }

    /// A branded scroll's definition, if `item_id` is one.
    pub fn scroll(&self, item_id: i32) -> Option<&EnchantScroll> {
        self.scrolls.get(&item_id)
    }

    /// A support item's definition, if `item_id` is one.
    pub fn support(&self, item_id: i32) -> Option<&EnchantSupport> {
        self.supports.get(&item_id)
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
        // Java tests `safeEnchant` before reading the group's chance, so a
        // group with no rows still gives 100 under it (none on this dist).
        if safe_enchant > 0 && current_enchant < safe_enchant {
            return 100.0;
        }
        if chance < 0.0 {
            return -1.0;
        }
        (chance + bonus_rate).min(100.0)
    }

    /// The over-enchant ceiling for an item's `type2` (Java's `isWeapon()` /
    /// `TYPE2_ACCESSORY` / other-armour arms in `EnterWorld` and `UseItem`);
    /// `None` for anything else, which Java never checks.
    pub fn max_enchant_for_type2(&self, type2: i32) -> Option<i32> {
        match type2 {
            crate::item_data::TYPE2_WEAPON => Some(self.max_weapon_enchant),
            crate::item_data::TYPE2_ACCESSORY => Some(self.max_accessory_enchant),
            crate::item_data::TYPE2_SHIELD_ARMOR => Some(self.max_armor_enchant),
            _ => None,
        }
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
            if !scroll.item_ids.contains_key(&target.item_id) {
                return false;
            }
        } else if self.scrolls.values().any(|s| {
            s.id != scroll.id && !s.item_ids.is_empty() && s.item_ids.contains_key(&target.item_id)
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
        let (scroll_weapon, scroll_blessed, _scroll_blessed_down, scroll_giant) = scroll_flags;
        let (support_weapon, support_blessed, support_giant) = support_flags;
        // `EnchantScroll.isValid`: the blessed and giant flags must agree
        // between scroll and support. `isBlessedDown()` takes no part, so a
        // blessed scroll takes a blessed support and a blessed-down scroll a
        // plain one.
        if scroll_blessed != support_blessed || scroll_giant != support_giant {
            return false;
        }
        // A weapon support only fits a weapon scroll and vice-versa.
        if support_weapon != scroll_weapon {
            return false;
        }
        // `AbstractEnchantItem.isValid(item)` for the support itself. It
        // re-runs the target checks, so it takes the same gates — the
        // blacklist half is Java's here too.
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
                            // Java's `name.contains` is case-sensitive.
                            let slot = if name.contains("WEAPON") {
                                &mut self.max_weapon_enchant
                            } else if ["ACCESSORIES", "RING", "EARRING", "NECK"]
                                .iter()
                                .any(|k| name.contains(k))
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
        // "In case there is no accessories group set."
        if self.max_accessory_enchant == 0 {
            self.max_accessory_enchant = self.max_armor_enchant;
        }
        // "Max enchant values are set to current max enchant + 1."
        self.max_weapon_enchant += 1;
        self.max_armor_enchant += 1;
        self.max_accessory_enchant += 1;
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
                        // `addItem(id, alt)`: `alt > -1 ? alt : _scrollGroupId`.
                        let alt: i32 = attr(&e, "altScrollGroupId")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(-1);
                        let group = if alt > -1 { alt } else { c.scroll_group_id };
                        c.item_ids.insert(id, group);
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
/// datapack. (`DisableOverEnchanting` is not a target gate: Java applies it
/// in `RequestEnchantItem` only, on top of `isValid`.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
    // `AbstractEnchantItem.isValid`'s enchant-limit clause, unconditional.
    // Round 17: the port had gated it on `DisableOverEnchanting`, which Java
    // reads only in `RequestEnchantItem`'s extra clause (`enchant_over_limit`).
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
        item_ids: FxHashMap::default(),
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
    use crate::item_data::{SLOT_CHEST, SLOT_FEET, SLOT_FULL_ARMOR, SLOT_HEAD, SLOT_R_HAND};

    const GROUPS: &str = r#"<list>
        <enchantRateGroup name="ARMOR_GROUP">
            <current enchant="0-2" chance="100" />
            <current enchant="3-9" chance="60" />
            <current enchant="10" chance="20" />
        </enchantRateGroup>
        <enchantRateGroup name="FULL_ARMOR_GROUP">
            <current enchant="0-3" chance="100" />
            <current enchant="4-9" chance="60" />
        </enchantRateGroup>
        <enchantRateGroup name="FIGHTER_WEAPON_GROUP"><current enchant="0-9" chance="70" /></enchantRateGroup>
        <enchantRateGroup name="MAGE_WEAPON_GROUP"><current enchant="0-9" chance="40" /></enchantRateGroup>
        <enchantScrollGroup id="0">
            <enchantRate group="ARMOR_GROUP"><item slot="head" /><item slot="chest" /></enchantRate>
            <enchantRate group="FULL_ARMOR_GROUP"><item slot="fullarmor" /></enchantRate>
            <enchantRate group="FIGHTER_WEAPON_GROUP"><item slot="rhand" magicWeapon="false" /></enchantRate>
            <enchantRate group="MAGE_WEAPON_GROUP"><item slot="rhand" magicWeapon="true" /></enchantRate>
        </enchantScrollGroup>
        </list>"#;

    #[test]
    fn base_chance_follows_the_group_the_safe_level_and_the_bonus() {
        let mut d = EnchantData::default();
        d.parse_groups(GROUPS);
        // (what, body part, magic weapon, scroll group, enchant, safe, bonus, chance)
        for (what, body_part, magic, group, enchant, safe, bonus, want) in [
            ("first range", SLOT_HEAD, false, 0, 2, 0, 0.0, 100.0),
            ("next range", SLOT_HEAD, false, 0, 3, 0, 0.0, 60.0),
            ("single level", SLOT_HEAD, false, 0, 10, 0, 0.0, 20.0),
            ("past the ladder", SLOT_HEAD, false, 0, 30, 0, 0.0, 20.0),
            ("another slot of it", SLOT_CHEST, false, 0, 3, 0, 0.0, 60.0),
            ("full armour", SLOT_FULL_ARMOR, false, 0, 3, 0, 0.0, 100.0),
            ("fighter weapon", SLOT_R_HAND, false, 0, 5, 0, 0.0, 70.0),
            ("mage weapon", SLOT_R_HAND, true, 0, 5, 0, 0.0, 40.0),
            (
                "below the safe level",
                SLOT_HEAD,
                false,
                0,
                11,
                12,
                0.0,
                100.0,
            ),
            ("at the safe level", SLOT_HEAD, false, 0, 12, 12, 0.0, 20.0),
            ("bonus", SLOT_HEAD, false, 0, 10, 0, 15.0, 35.0),
            ("bonus past 100", SLOT_HEAD, false, 0, 10, 0, 90.0, 100.0),
            ("unknown scroll group", SLOT_HEAD, false, 9, 0, 0, 0.0, -1.0),
            ("a slot no rate names", SLOT_FEET, false, 0, 0, 0, 0.0, -1.0),
        ] {
            let item = ItemTemplate {
                body_part,
                ..ItemTemplate::for_test()
            };
            let got = d.base_chance(&item, magic, group, enchant, safe, bonus);
            assert_eq!(got, want, "{what}");
        }
    }

    #[test]
    fn a_scroll_keeps_its_attributes_and_whitelist() {
        let mut d = EnchantData::default();
        d.parse_scrolls(
            r#"<list>
            <enchant id="1" targetGrade="R" minEnchant="2" maxEnchant="12" safeEnchant="3"
                bonusRate="7.5" randomEnchantMin="1" randomEnchantMax="3" />
            <enchant id="2" scrollGroupId="4">
                <item id="50" /><item id="51" altScrollGroupId="0" />
            </enchant>
            </list>"#,
        );
        let s = d.scroll(1).unwrap();
        assert_eq!(s.target_grade, CrystalType::R);
        assert_eq!((s.min_enchant, s.max_enchant, s.safe_enchant), (2, 12, 3));
        assert_eq!(s.bonus_rate, 7.5);
        assert_eq!((s.random_min, s.random_max), (1, 3));
        assert!(s.item_ids.is_empty());

        let s = d.scroll(2).unwrap();
        assert_eq!((s.min_enchant, s.max_enchant, s.safe_enchant), (0, 127, 0));
        assert_eq!((s.random_min, s.random_max), (1, 1), "a flat +1");
        assert_eq!(s.item_ids.len(), 2);
        assert_eq!(s.scroll_group_for(50), 4, "the scroll's own group");
        assert_eq!(s.scroll_group_for(51), 0, "the item's");
    }

    /// Java `AbstractEnchantItem`: `_randomEnchantMax = set.getInt(
    /// "randomEnchantMax", _randomEnchantMin)` — the fallback is **min**, not 1
    /// and not the 127 `maxEnchant` uses. No row on this dist can tell the two
    /// apart: a scroll with `min=2` and no `max` must be a flat +2, and would
    /// silently become a 1..2 roll under the wrong default.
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
