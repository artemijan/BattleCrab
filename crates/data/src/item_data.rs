pub mod kinds;
pub mod parse;
pub mod template;

#[cfg(any(test, feature = "test-support"))]
use crate::model::stats::Stat;
use crate::xml;
use kinds::{ArmorType, WeaponType};
use parse::parse_file;
use rustc_hash::{FxHashMap, FxHashSet};
use template::{ItemStats, ItemTemplate};
use tracing::info;

pub const ITEMS_DIR: &str = "data/stats/items";

pub const ADENA_ID: i32 = 57;
pub(super) const ANCIENT_ADENA_ID: i32 = 5575;

pub const SLOT_NONE: i64 = 0x0000;
pub const SLOT_UNDERWEAR: i64 = 0x0001;
pub const SLOT_R_EAR: i64 = 0x0002;
pub const SLOT_L_EAR: i64 = 0x0004;
pub const SLOT_LR_EAR: i64 = 0x0006;
pub const SLOT_NECK: i64 = 0x0008;
pub const SLOT_R_FINGER: i64 = 0x0010;
pub const SLOT_L_FINGER: i64 = 0x0020;
pub const SLOT_LR_FINGER: i64 = 0x0030;
pub const SLOT_HEAD: i64 = 0x0040;
pub const SLOT_R_HAND: i64 = 0x0080;
pub const SLOT_L_HAND: i64 = 0x0100;
pub const SLOT_GLOVES: i64 = 0x0200;
pub const SLOT_CHEST: i64 = 0x0400;
pub const SLOT_LEGS: i64 = 0x0800;
pub const SLOT_FEET: i64 = 0x1000;
pub const SLOT_BACK: i64 = 0x2000;
pub const SLOT_LR_HAND: i64 = 0x4000;
pub const SLOT_FULL_ARMOR: i64 = 0x8000;
pub const SLOT_HAIR: i64 = 0x0001_0000;
pub const SLOT_ALLDRESS: i64 = 0x0002_0000;
pub const SLOT_HAIR2: i64 = 0x0004_0000;
pub const SLOT_HAIRALL: i64 = 0x0008_0000;
pub const SLOT_R_BRACELET: i64 = 0x0010_0000;
pub const SLOT_L_BRACELET: i64 = 0x0020_0000;
pub const SLOT_DECO: i64 = 0x0040_0000;
pub const SLOT_BELT: i64 = 0x1000_0000;
pub const SLOT_BROOCH: i64 = 0x2000_0000;
pub const SLOT_BROOCH_JEWEL: i64 = 0x4000_0000;
pub const SLOT_AGATHION: i64 = 0x30_0000_0000;
pub const SLOT_WOLF: i64 = -100;
pub const SLOT_HATCHLING: i64 = -101;
pub const SLOT_STRIDER: i64 = -102;
pub const SLOT_BABYPET: i64 = -103;
pub const SLOT_GREATWOLF: i64 = -104;

pub const TYPE1_WEAPON_RING_EARRING_NECKLACE: i32 = 0;
pub const TYPE1_SHIELD_ARMOR: i32 = 1;
pub const TYPE1_ITEM_QUESTITEM_ADENA: i32 = 4;
pub const TYPE2_WEAPON: i32 = 0;
pub const TYPE2_SHIELD_ARMOR: i32 = 1;
pub const TYPE2_ACCESSORY: i32 = 2;
pub const TYPE2_QUEST: i32 = 3;
pub const TYPE2_MONEY: i32 = 4;
pub const TYPE2_OTHER: i32 = 5;

#[must_use]
pub fn slot_mask(name: &str) -> i64 {
    match name {
        "shirt" | "underwear" => SLOT_UNDERWEAR,
        "rear" => SLOT_R_EAR,
        "lear" => SLOT_L_EAR,
        "rfinger" => SLOT_R_FINGER,
        "lfinger" => SLOT_L_FINGER,
        "lbracelet" => SLOT_L_BRACELET,
        "rbracelet" => SLOT_R_BRACELET,
        "talisman" | "deco1" => SLOT_DECO,
        "chest" => SLOT_CHEST,
        "fullarmor" | "onepiece" => SLOT_FULL_ARMOR,
        "head" => SLOT_HEAD,
        "hair" => SLOT_HAIR,
        "hairall" | "dhair" => SLOT_HAIRALL,
        "back" => SLOT_BACK,
        "neck" => SLOT_NECK,
        "legs" => SLOT_LEGS,
        "feet" => SLOT_FEET,
        "gloves" => SLOT_GLOVES,
        "belt" | "waist" => SLOT_BELT,
        "rhand" => SLOT_R_HAND,
        "lhand" => SLOT_L_HAND,
        "lrhand" => SLOT_LR_HAND,
        "rear;lear" => SLOT_R_EAR | SLOT_L_EAR,
        "rfinger;lfinger" => SLOT_R_FINGER | SLOT_L_FINGER,
        "wolf" => SLOT_WOLF,
        "greatwolf" => SLOT_GREATWOLF,
        "hatchling" => SLOT_HATCHLING,
        "strider" => SLOT_STRIDER,
        "babypet" => SLOT_BABYPET,
        "brooch" => SLOT_BROOCH,
        "brooch_jewel" => SLOT_BROOCH_JEWEL,
        "hair2" => SLOT_HAIR2,
        "alldress" => SLOT_ALLDRESS,
        "agathion" => SLOT_AGATHION,
        _ => SLOT_NONE,
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ItemData {
    by_id: FxHashMap<i32, ItemTemplate>,
    stat_bonuses: FxHashMap<i32, ItemStats>,
    armor_types: FxHashMap<i32, ArmorType>,
    weapon_types: FxHashMap<i32, WeaponType>,
    weapon_shots: FxHashMap<i32, (i32, i32)>,
    icons: FxHashMap<i32, String>,
    #[serde(default)]
    non_attack_weapons: FxHashSet<i32>,
    #[serde(default)]
    weapon_skills_only: FxHashSet<i32>,
    #[serde(default)]
    auto_destroy_ms: FxHashMap<i32, i32>,
}

impl ItemData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        Self::load_from_with(file_path, true)
    }

    pub fn load_from_with(file_path: &str, custom: bool) -> Self {
        let mut data = Self::empty();
        let dir = format!("{file_path}{ITEMS_DIR}");
        let mut paths = xml::xml_files_in(&dir);
        if custom {
            paths.extend(xml::xml_files_in(format!("{dir}/custom")));
        }
        for path in paths {
            parse_file(&path, &mut data);
        }
        info!("ItemData: Loaded {} item templates.", data.by_id.len());
        data
    }

    pub fn icon(&self, item_id: i32) -> &str {
        self.icons
            .get(&item_id)
            .map_or("icon.etc_question_mark_i00", String::as_str)
    }

    pub fn all(&self) -> impl Iterator<Item = &ItemTemplate> {
        self.by_id.values()
    }

    #[must_use]
    pub fn get(&self, item_id: i32) -> Option<&ItemTemplate> {
        self.by_id.get(&item_id)
    }

    #[must_use]
    pub fn item_stats(&self, item_id: i32) -> Option<&ItemStats> {
        self.stat_bonuses.get(&item_id)
    }

    #[must_use]
    pub fn armor_type(&self, item_id: i32) -> ArmorType {
        self.armor_types.get(&item_id).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn weapon_type(&self, item_id: i32) -> WeaponType {
        self.weapon_types.get(&item_id).copied().unwrap_or_default()
    }

    fn shot_counts(&self, item_id: i32) -> (i32, i32) {
        self.weapon_shots.get(&item_id).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn soulshot_count(&self, weapon_item_id: i32) -> i32 {
        self.shot_counts(weapon_item_id).0
    }

    #[must_use]
    pub fn spiritshot_count(&self, weapon_item_id: i32) -> i32 {
        self.shot_counts(weapon_item_id).1
    }

    #[must_use]
    pub fn is_attack_weapon(&self, weapon_item_id: i32) -> bool {
        !self.non_attack_weapons.contains(&weapon_item_id)
    }

    #[must_use]
    pub fn uses_weapon_skills_only(&self, weapon_item_id: i32) -> bool {
        self.weapon_skills_only.contains(&weapon_item_id)
    }

    #[must_use]
    pub fn auto_destroy_ms(&self, item_id: i32) -> Option<i32> {
        self.auto_destroy_ms.get(&item_id).copied()
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self {
            by_id: FxHashMap::default(),
            stat_bonuses: FxHashMap::default(),
            armor_types: FxHashMap::default(),
            weapon_types: FxHashMap::default(),
            weapon_shots: FxHashMap::default(),
            icons: FxHashMap::default(),
            non_attack_weapons: FxHashSet::default(),
            weapon_skills_only: FxHashSet::default(),
            auto_destroy_ms: FxHashMap::default(),
        }
    }

    #[doc(hidden)]
    pub fn set_item_stats_for_test(&mut self, item_id: i32, stats: ItemStats) {
        self.stat_bonuses.insert(item_id, stats);
    }

    #[doc(hidden)]
    pub fn set_armor_type_for_test(&mut self, item_id: i32, armor_type: ArmorType) {
        self.armor_types.insert(item_id, armor_type);
    }

    #[doc(hidden)]
    pub fn set_weapon_type_for_test(&mut self, item_id: i32, weapon_type: WeaponType) {
        self.weapon_types.insert(item_id, weapon_type);
    }

    #[doc(hidden)]
    pub fn set_weapon_shots_for_test(
        &mut self,
        weapon_item_id: i32,
        soulshots: i32,
        spiritshots: i32,
    ) {
        self.weapon_shots
            .insert(weapon_item_id, (soulshots, spiritshots));
    }

    #[doc(hidden)]
    #[must_use]
    pub fn from_templates(templates: Vec<ItemTemplate>) -> Self {
        Self {
            by_id: templates.into_iter().map(|t| (t.item_id, t)).collect(),
            stat_bonuses: FxHashMap::default(),
            armor_types: FxHashMap::default(),
            weapon_types: FxHashMap::default(),
            weapon_shots: FxHashMap::default(),
            icons: FxHashMap::default(),
            non_attack_weapons: FxHashSet::default(),
            weapon_skills_only: FxHashSet::default(),
            auto_destroy_ms: FxHashMap::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_plain_items(ids: impl IntoIterator<Item = i32>) -> Self {
        let plain = |item_id| ItemTemplate {
            item_id,
            ..ItemTemplate::for_test()
        };
        Self::from_templates(ids.into_iter().map(plain).collect())
    }

    #[doc(hidden)]
    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_stats_for_test(&mut self, item_id: i32, bonuses: Vec<(Stat, f64)>) {
        self.stat_bonuses.insert(
            item_id,
            ItemStats {
                bonuses,
                ..Default::default()
            },
        );
    }

    pub fn set_enchant_options(
        &mut self,
        item_id: i32,
        options: std::collections::BTreeMap<i32, [i32; 3]>,
    ) {
        if let Some(t) = self.by_id.get_mut(&item_id) {
            t.enchant_options = options;
        }
    }

    /// Some datapack items whose skill consumes them lack a handler or
    /// `default_action`: unfixed, they do nothing or one use takes two. Gives
    /// them `ItemSkills` and `SKILL_REDUCE`; needs both catalogues loaded.
    pub fn fix_item_skill_actions(&mut self, skills: &crate::SkillData) {
        use kinds::{ActionType, ItemHandler, ItemKind};
        for t in self.by_id.values_mut() {
            if t.kind != ItemKind::Etc
                || t.default_action != ActionType::None
                || t.item_skills.is_empty()
            {
                continue;
            }
            let fix = match t.handler {
                ItemHandler::None => t.item_skills.iter().all(|&(id, level)| {
                    skills
                        .get(id, level)
                        .is_some_and(super::model::skill::Skill::has_teleport_effect)
                }),
                ItemHandler::ItemSkills => t.item_skills.iter().any(|&(id, level)| {
                    skills
                        .get(id, level)
                        .is_some_and(|s| s.item_consume_id == t.item_id)
                }),
                _ => false,
            };
            if fix {
                t.handler = ItemHandler::ItemSkills;
                t.default_action = ActionType::SkillReduce;
            }
        }
    }

    #[must_use]
    #[expect(
        clippy::match_same_arms,
        reason = "one row per class range, as in Java; the last is its fallback"
    )]
    pub fn fists_item_id(class_id: i32) -> i32 {
        match class_id {
            0x00..=0x09 => 246,
            0x0a..=0x11 => 251,
            0x12..=0x18 => 244,
            0x19..=0x1e => 249,
            0x1f..=0x25 => 245,
            0x26..=0x2b => 250,
            0x2c..=0x30 => 248,
            0x31..=0x34 => 252,
            0x35..=0x39 => 247,
            _ => 246,
        }
    }

    pub fn insert_for_test(&mut self, t: ItemTemplate) {
        self.by_id.insert(t.item_id, t);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_side_flags_for_test(
        &mut self,
        item_id: i32,
        attack_weapon: bool,
        weapon_skills_only: bool,
        auto_destroy_ms: Option<i32>,
    ) {
        if !attack_weapon {
            self.non_attack_weapons.insert(item_id);
        }
        if weapon_skills_only {
            self.weapon_skills_only.insert(item_id);
        }
        if let Some(ms) = auto_destroy_ms {
            self.auto_destroy_ms.insert(item_id, ms);
        }
    }
}

#[cfg(test)]
mod tests;
