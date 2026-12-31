//! Port of `data/xml/ItemData` + `util/DocumentItem`, scoped to what G5 needs:
//! identity, equip slot, weight, stackability, and the `type1`/`type2` pair the
//! client needs for `ItemList` sorting/icons, plus (for `UseItem`'s `EtcItem`
//! branch) the `handler`/`<capsuled_items>` pair `ExtractableItems` reads, plus
//! the combat-stat bonuses under `<stats>` (Java `ItemTemplate._funcTemplates`)
//! the stats engine folds in when the item is equipped ([`ItemStats`], applied
//! by `Player::recalculate_stats`), plus the `<conditions>` blocks
//! ([`crate::item_cond`]) that gate whether the item may be equipped or
//! used at all — Java `ItemTemplate._preConditions`, evaluated by
//! `game_loop::items::conditions`.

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

/// `Inventory.ADENA_ID` / `ANCIENT_ADENA_ID`.
pub const ADENA_ID: i32 = 57;
pub(super) const ANCIENT_ADENA_ID: i32 = 5575;

// `BodyPart.getMask()` (the bodypart bitmask). Salvation widened it to a
// `long` for `AGATHION`, the only part past bit 31.
pub const SLOT_NONE: i64 = 0x0000;
pub const SLOT_UNDERWEAR: i64 = 0x0001;
pub const SLOT_R_EAR: i64 = 0x0002;
pub const SLOT_L_EAR: i64 = 0x0004;
/// Combined `rear;lear` bodypart value (both bits set) — the dual-slot ear
/// items actually carry this, not the single `SLOT_*_EAR` bits.
pub const SLOT_LR_EAR: i64 = 0x0006;
pub const SLOT_NECK: i64 = 0x0008;
pub const SLOT_R_FINGER: i64 = 0x0010;
pub const SLOT_L_FINGER: i64 = 0x0020;
/// Combined `rfinger;lfinger` bodypart value, see `SLOT_LR_EAR`.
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

// `ItemTemplate.TYPE1_*` / `TYPE2_*`.
pub const TYPE1_WEAPON_RING_EARRING_NECKLACE: i32 = 0;
pub const TYPE1_SHIELD_ARMOR: i32 = 1;
pub const TYPE1_ITEM_QUESTITEM_ADENA: i32 = 4;
pub const TYPE2_WEAPON: i32 = 0;
pub const TYPE2_SHIELD_ARMOR: i32 = 1;
pub const TYPE2_ACCESSORY: i32 = 2;
pub const TYPE2_QUEST: i32 = 3;
pub const TYPE2_MONEY: i32 = 4;
pub const TYPE2_OTHER: i32 = 5;

/// `BodyPart.fromName` — the `bodypart` XML attribute string → slot bitmask.
/// Also serves callers outside this module (the enchant loader resolves
/// `<item slot=…>` strings the same way). An unknown name is Java's `null`
/// body part, which nothing can equip: `SLOT_NONE` here.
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
    /// Parsed `<stats>` blocks, keyed by item id. Sparse: only equipable
    /// items with a non-empty block have an entry.
    stat_bonuses: FxHashMap<i32, ItemStats>,
    /// `<set name="armor_type"/>` by item id, side-mapped (like `stat_bonuses`)
    /// so the `ItemTemplate` literals stay untouched. Sparse: only items that
    /// declared a non-`None` armor type have an entry — the armor-conditioned
    /// passive check (`ConditionUsingItemType`) reads it for the worn chest/legs.
    armor_types: FxHashMap<i32, ArmorType>,
    /// `<set name="weapon_type"/>` by item id, side-mapped like `armor_types`.
    /// Sparse: only weapons with a non-`None` type. Read for the equipped weapon
    /// by the weapon-conditioned passive check (skill effect `<weaponType>`).
    weapon_types: FxHashMap<i32, WeaponType>,
    /// `Weapon._soulShotCount` / `_spiritShotCount` (`<set name="soulshots"/>`
    /// / `<set name="spiritshots"/>`) by weapon item id — how many shots one
    /// charge consumes, and (non-zero ⇒) whether the weapon can use that shot
    /// kind at all. Sparse: only weapons that declared a non-zero count.
    weapon_shots: FxHashMap<i32, (i32, i32)>,
    /// `<set name="icon"/>` by item id, side-mapped like the others. Read by the
    /// community-board drop search's item-icon buttons (Java `ItemTemplate
    /// .getIcon()`); missing → the question-mark fallback (see [`ItemData::icon`]).
    icons: FxHashMap<i32, String>,
    /// Weapons declaring `<set name="isAttackWeapon" val="false"/>` (Java
    /// `Weapon._isAttackWeapon`, default **true**): the fishing rods, the
    /// combat flag and the territory flags. `Creature.doAttack` refuses a
    /// non-GM holding one. Sparse: only the weapons that opt out.
    #[serde(default)]
    non_attack_weapons: FxHashSet<i32>,
    /// Weapons declaring `<set name="useWeaponSkillsOnly" val="true"/>` (Java
    /// `Weapon._useWeaponSkillsOnly`): the combat and territory flags, whose
    /// holder (unless GM) may cast only the weapon's own `NORMAL` skills
    /// (`SkillCaster.checkUseConditions`).
    #[serde(default)]
    weapon_skills_only: FxHashSet<i32>,
    /// `<set name="auto_destroy_time"/>` in ms (Java reads seconds × 1000),
    /// kept only when positive: a dropped item's own ground lifetime, which
    /// `ItemsAutoDestroyTaskManager` prefers over the config delays.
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

    /// `ItemData.load()` with Java's `Config.CUSTOM_ITEMS_LOAD` branch.
    ///
    /// **This dist ships no `stats/items/custom/` directory**, so the flag is
    /// inert here — wired anyway, because an operator adding custom items is
    /// exactly who would set the key, and a silently-ignored directory is the
    /// hardest kind of missing feature to diagnose.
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

    /// `<set name="icon"/>` of an item, or the client question-mark fallback
    /// (Java `DropSearchBoard`'s `icon == null` default). Never fails.
    pub fn icon(&self, item_id: i32) -> &str {
        self.icons
            .get(&item_id)
            .map_or("icon.etc_question_mark_i00", String::as_str)
    }

    /// Every loaded template (Java `ItemData.getAllItems`), unordered.
    pub fn all(&self) -> impl Iterator<Item = &ItemTemplate> {
        self.by_id.values()
    }

    #[must_use]
    pub fn get(&self, item_id: i32) -> Option<&ItemTemplate> {
        self.by_id.get(&item_id)
    }

    /// The `<stats>` combat bonuses of an equipable item, if it declared any.
    #[must_use]
    pub fn item_stats(&self, item_id: i32) -> Option<&ItemStats> {
        self.stat_bonuses.get(&item_id)
    }

    /// The item's `<set name="armor_type"/>`, or `ArmorType::None` when
    /// undeclared/unknown (Java's `ArmorType.NONE` default). Weapons/etc items
    /// report `None` — the armor condition only inspects chest/legs armor.
    #[must_use]
    pub fn armor_type(&self, item_id: i32) -> ArmorType {
        self.armor_types.get(&item_id).copied().unwrap_or_default()
    }

    /// The item's `<set name="weapon_type"/>`, or `WeaponType::None` when
    /// undeclared/unknown (non-weapons report `None`). Read for the equipped
    /// weapon by the weapon-conditioned passive check.
    #[must_use]
    pub fn weapon_type(&self, item_id: i32) -> WeaponType {
        self.weapon_types.get(&item_id).copied().unwrap_or_default()
    }

    /// The soulshots and spiritshots one charge of the weapon consumes.
    fn shot_counts(&self, item_id: i32) -> (i32, i32) {
        self.weapon_shots.get(&item_id).copied().unwrap_or_default()
    }

    /// `Weapon.getSoulShotCount()` — shots consumed per soulshot charge; 0 when
    /// the weapon can't take soulshots (Java's default `_soulShotCount = 0`).
    #[must_use]
    pub fn soulshot_count(&self, weapon_item_id: i32) -> i32 {
        self.shot_counts(weapon_item_id).0
    }

    /// `Weapon.getSpiritShotCount()` — shots consumed per spiritshot charge.
    #[must_use]
    pub fn spiritshot_count(&self, weapon_item_id: i32) -> i32 {
        self.shot_counts(weapon_item_id).1
    }

    /// `Weapon.isAttackWeapon()`: false for the fishing rods and the flags,
    /// which cannot attack. True for every other item id.
    #[must_use]
    pub fn is_attack_weapon(&self, weapon_item_id: i32) -> bool {
        !self.non_attack_weapons.contains(&weapon_item_id)
    }

    /// `Weapon.useWeaponSkillsOnly()`: the holder may cast only the weapon's
    /// own skills.
    #[must_use]
    pub fn uses_weapon_skills_only(&self, weapon_item_id: i32) -> bool {
        self.weapon_skills_only.contains(&weapon_item_id)
    }

    /// `ItemTemplate.getAutoDestroyTime()` when positive: the item's own
    /// ground lifetime in ms, before the config delays.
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

    /// Attach a `<stats>` block to an already-registered template (tests that
    /// exercise gear stat contributions without reading `dist/game` XML).
    #[doc(hidden)]
    pub fn set_item_stats_for_test(&mut self, item_id: i32, stats: ItemStats) {
        self.stat_bonuses.insert(item_id, stats);
    }

    /// Attach an armor type to an already-registered template (tests exercising
    /// the armor-conditioned passive check without reading `dist/game` XML).
    #[doc(hidden)]
    pub fn set_armor_type_for_test(&mut self, item_id: i32, armor_type: ArmorType) {
        self.armor_types.insert(item_id, armor_type);
    }

    /// Attach a weapon type to an already-registered template (tests exercising
    /// the weapon-conditioned passive check without reading `dist/game` XML).
    #[doc(hidden)]
    pub fn set_weapon_type_for_test(&mut self, item_id: i32, weapon_type: WeaponType) {
        self.weapon_types.insert(item_id, weapon_type);
    }

    /// Attach weapon soulshot/spiritshot counts (tests exercising shot charging
    /// without reading `dist/game` XML).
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

    /// Synthetic catalog for unit tests that need specific templates without
    /// reading `dist/game` XML.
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

    /// [`from_templates`](Self::from_templates) with a plain item under each of
    /// `ids`.
    #[cfg(test)]
    pub(crate) fn with_plain_items(ids: impl IntoIterator<Item = i32>) -> Self {
        let plain = |item_id| ItemTemplate {
            item_id,
            ..ItemTemplate::for_test()
        };
        Self::from_templates(ids.into_iter().map(plain).collect())
    }

    /// Register one synthetic template (same hook as `NpcData`'s).
    #[doc(hidden)]
    /// A neutral template to build test fixtures from — a plain, weightless,
    /// non-stackable `EtcItem`. Only exists so tests can name the two or three
    /// fields they care about instead of spelling out all thirty.
    /// Attach `<stats>` bonuses to an item in a test fixture.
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

    /// Attach an item's `EnchantItemOptions.xml` table (see
    /// [`crate::enchant_item_options`]).
    pub fn set_enchant_options(
        &mut self,
        item_id: i32,
        options: std::collections::BTreeMap<i32, [i32; 3]>,
    ) {
        if let Some(t) = self.by_id.get_mut(&item_id) {
            t.enchant_options = options;
        }
    }

    /// J, fixed: five of the Scroll of Escape pack's scrolls (37035 Ketra Orc
    /// Outpost, 37036 Den of Evil, 37037 Sel Mahum Training Grounds, 37039
    /// Field of Silence, 37040 Field of Whispers) list their `Teleport` skill
    /// but no `handler` and no `default_action`. Java's `UseItem` finds no
    /// handler for them and does nothing at all, not even a message.
    ///
    /// J, fixed: 53 `ItemSkills` items with no `default_action` whose skill
    /// consumes the item itself — the rest of the escape pack and the town
    /// scrolls (37025–37032, 37034, 37112–37127, 39574–39587), and elixirs and
    /// buff items such as 37041, 37097–37102 and 36400. Java spends two per
    /// use when the skill is cast (not `triggerCast`): `SkillCaster.
    /// startCasting` takes one as a reagent (`defaultAction == NONE`) and
    /// `checkConsume` has the handler destroy another; with one left the
    /// handler's destroy fails with `INCORRECT_ITEM_COUNT_2`. Java's own
    /// comment there says non-reagent items are removed by the item handler.
    ///
    /// Such items, and the handler-less teleport scrolls above, are given
    /// `ItemSkills` and `SKILL_REDUCE` like every other destination scroll:
    /// `checkConsume` answers the same for both actions (the skill consumes),
    /// so the handler spends one and the cast no longer takes a second. Needs
    /// the skills, so it runs once both catalogues are loaded.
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

    /// `Player.findFistsWeaponItem(classId)`: the race/archetype fist template
    /// a bare-handed player's `getActiveWeaponItem()` returns.
    #[must_use]
    #[expect(
        clippy::match_same_arms,
        reason = "one row per class range, as in Java; the last is its fallback"
    )]
    pub fn fists_item_id(class_id: i32) -> i32 {
        match class_id {
            0x00..=0x09 => 246, // Human Fighter Fist
            0x0a..=0x11 => 251, // Human Mystic Fist
            0x12..=0x18 => 244, // Elven Fighter Fist
            0x19..=0x1e => 249, // Elven Mystic Fist
            0x1f..=0x25 => 245, // Dark Fighter Fist
            0x26..=0x2b => 250, // Dark Mystic Fist
            0x2c..=0x30 => 248, // Orc Fighter Fist
            0x31..=0x34 => 252, // Orc Shaman Fist
            0x35..=0x39 => 247, // Dwarven Fighter Fist
            _ => 246,           // "Default fist item to avoid NPEs."
        }
    }

    pub fn insert_for_test(&mut self, t: ItemTemplate) {
        self.by_id.insert(t.item_id, t);
    }

    /// Set the `<set>` flags kept in side maps — `isAttackWeapon="false"`,
    /// `useWeaponSkillsOnly="true"`, `auto_destroy_time` (ms) — on a fixture.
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
