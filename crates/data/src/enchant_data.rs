use rustc_hash::{FxHashMap, FxHashSet};

use quick_xml::events::Event;
use tracing::info;

use super::item_data::kinds::{CrystalType, EtcItemType};
use super::item_data::slot_mask;
use super::item_data::template::ItemTemplate;
use crate::xml;
use crate::xml::attr_str as attr;

pub const GROUPS_FILE: &str = "data/EnchantItemGroups.xml";
pub const ITEMS_FILE: &str = "data/EnchantItemData.xml";

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct RangeChance {
    min: i32,
    max: i32,
    chance: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct EnchantItemGroup {
    chances: Vec<RangeChance>,
}

impl EnchantItemGroup {
    /// The first range containing `index`, else the last range's chance, else
    /// -1 when the group is empty.
    fn chance(&self, index: i32) -> f64 {
        if self.chances.is_empty() {
            return -1.0;
        }
        for h in &self.chances {
            if h.min <= index && index <= h.max {
                return h.chance;
            }
        }
        self.chances.last().map_or(-1.0, |h| h.chance)
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct EnchantRateItem {
    group_name: String,
    /// 0 means no slot restriction.
    slot: i64,
    magic_weapon: Option<bool>,
    /// Empty means any item.
    item_ids: FxHashSet<i32>,
}

impl EnchantRateItem {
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

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct EnchantScrollGroup {
    rate_groups: Vec<EnchantRateItem>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnchantScroll {
    pub id: i32,
    pub target_grade: CrystalType,
    /// 0 means no minimum.
    pub min_enchant: i32,
    pub max_enchant: i32,
    pub safe_enchant: i32,
    pub bonus_rate: f64,
    pub scroll_group_id: i32,
    /// Success step, rolled inclusively; min defaults to 1 and max defaults to
    /// min.
    pub random_min: i32,
    pub random_max: i32,
    /// Item id to the scroll group read for it. An empty map lets the scroll
    /// work on any matching item.
    pub item_ids: FxHashMap<i32, i32>,
}

impl EnchantScroll {
    #[must_use]
    pub fn scroll_group_for(&self, item_id: i32) -> i32 {
        self.item_ids
            .get(&item_id)
            .copied()
            .unwrap_or(self.scroll_group_id)
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct EnchantSupport {
    pub id: i32,
    pub target_grade: CrystalType,
    pub min_enchant: i32,
    pub max_enchant: i32,
    pub bonus_rate: f64,
    pub random_min: i32,
    pub random_max: i32,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnchantData {
    item_groups: FxHashMap<String, EnchantItemGroup>,
    scroll_groups: FxHashMap<i32, EnchantScrollGroup>,
    scrolls: FxHashMap<i32, EnchantScroll>,
    supports: FxHashMap<i32, EnchantSupport>,
    /// Inferred from each `<enchantRateGroup>`'s name (case-sensitive);
    /// afterwards a missing accessory ceiling takes the armour one and all
    /// three get +1.
    pub max_weapon_enchant: i32,
    pub max_armor_enchant: i32,
    pub max_accessory_enchant: i32,
}

impl EnchantData {
    #[must_use]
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

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_test() -> Self {
        Self {
            max_weapon_enchant: 30,
            max_armor_enchant: 30,
            max_accessory_enchant: 30,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn scroll(&self, item_id: i32) -> Option<&EnchantScroll> {
        self.scrolls.get(&item_id)
    }

    #[must_use]
    pub fn support(&self, item_id: i32) -> Option<&EnchantSupport> {
        self.supports.get(&item_id)
    }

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

    /// Returns -1.0 when the item can't be resolved.
    #[must_use]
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
        if safe_enchant > 0 && current_enchant < safe_enchant {
            return 100.0;
        }
        if chance < 0.0 {
            return -1.0;
        }
        (chance + bonus_rate).min(100.0)
    }

    #[must_use]
    pub fn max_enchant_for_type2(&self, type2: i32) -> Option<i32> {
        match type2 {
            crate::item_data::TYPE2_WEAPON => Some(self.max_weapon_enchant),
            crate::item_data::TYPE2_ACCESSORY => Some(self.max_accessory_enchant),
            crate::item_data::TYPE2_SHIELD_ARMOR => Some(self.max_armor_enchant),
            _ => None,
        }
    }

    #[must_use]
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

    #[must_use]
    pub fn is_support_valid(
        &self,
        scroll_type: EtcItemType,
        support: &EnchantSupport,
        support_type: EtcItemType,
        target: &ItemTemplate,
        target_enchant: i32,
        gates: TargetGates,
    ) -> bool {
        let scroll = scroll_type.enchant_traits();
        let extra = support_type.enchant_traits();
        // Blessed and giant flags must agree between scroll and support;
        // blessed-down takes no part.
        if scroll.blessed != extra.blessed || scroll.giant != extra.giant {
            return false;
        }
        if extra.weapon != scroll.weapon {
            return false;
        }
        accepts_target(
            target,
            target_enchant,
            extra.weapon,
            support.min_enchant,
            support.max_enchant,
            support.target_grade,
            gates,
        )
    }

    fn parse_groups(&mut self, content: &str) {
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
                            // `DisableOverEnchanting` is not a target gate; it
                            // is checked only when the enchant is requested.
                            let group_max = cur_group
                                .chances
                                .iter()
                                .filter(|c| c.chance > 0.0)
                                .map(|c| c.max)
                                .max()
                                .unwrap_or(0);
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
        if self.max_accessory_enchant == 0 {
            self.max_accessory_enchant = self.max_armor_enchant;
        }
        self.max_weapon_enchant += 1;
        self.max_armor_enchant += 1;
        self.max_accessory_enchant += 1;
    }

    fn parse_scrolls(&mut self, content: &str) {
        let mut cur: Option<EnchantScroll> = None;

        for event in xml::events(content) {
            match event {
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetGates {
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
    // The blacklist vetoes on top of the template's enchantable flag, it does
    // not replace it.
    if gates.blacklisted || !target.is_enchantable() {
        return false;
    }
    if target.enchant_limit != 0 && target_enchant == target.enchant_limit {
        return false;
    }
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

fn build_support(e: &quick_xml::events::BytesStart) -> Option<EnchantSupport> {
    let id = attr(e, "id").and_then(|s| s.parse().ok())?;
    let min = attr(e, "randomEnchantMin")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    Some(EnchantSupport {
        id,
        target_grade: xml::attr_parse(e, "targetGrade").unwrap_or_default(),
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

fn build_scroll(e: &quick_xml::events::BytesStart) -> Option<EnchantScroll> {
    let id = attr(e, "id").and_then(|s| s.parse().ok())?;
    let min = attr(e, "randomEnchantMin")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    Some(EnchantScroll {
        id,
        target_grade: xml::attr_parse(e, "targetGrade").unwrap_or_default(),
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

    /// The max defaults to min, not to 1.
    #[test]
    fn max_defaults_to_min_not_to_one() {
        use quick_xml::events::BytesStart;

        let e = BytesStart::from_content(r#"enchant id="1" randomEnchantMin="2""#, "enchant".len());
        let s = build_scroll(&e).expect("builds");
        assert_eq!((s.random_min, s.random_max), (2, 2));

        let e = BytesStart::from_content(r#"support id="2" randomEnchantMin="4""#, "support".len());
        let s = build_support(&e).expect("builds");
        assert_eq!((s.random_min, s.random_max), (4, 4));
    }
}
