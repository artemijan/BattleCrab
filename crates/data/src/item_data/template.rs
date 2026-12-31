//! `ItemTemplate` — one row of the item catalogue — and the sub-structs it
//! carries: the equipped stat bonuses, the trade/drop flags, and the
//! `<capsuled_items>` list an extractable rolls against.

use super::kinds::{ActionType, CrystalType, EtcItemType, ItemHandler, ItemKind};
use super::{SLOT_NONE, TYPE2_ACCESSORY, TYPE2_SHIELD_ARMOR, TYPE2_WEAPON};
use crate::item_cond::ItemCondition;
use crate::model::stats::Stat;

/// Java `ItemSkillType`: when an item's `<skill>` applies (`parseEnum(…,
/// "type", NORMAL)`: a missing or unknown name is `NORMAL`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ItemSkillType {
    /// Granted while worn (`ItemSkillsListener`), or used (`ItemSkillsTemplate`).
    Normal,
    /// Granted while worn at `value` enchant or more.
    OnEnchant,
    /// Fired on the wearer when the item goes on.
    OnEquip,
    /// Fired on the wearer when the item comes off.
    OnUnequip,
    /// A weapon's proc on a critical hit, at `chance` percent.
    OnCriticalSkill,
    /// A weapon's proc on a magic skill, at `chance` percent.
    OnMagicSkill,
}

/// Java `ItemSkillHolder` for every type but `NORMAL`, whose pairs stay in
/// [`ItemTemplate::item_skills`], plus every `NORMAL` line with a `subLevel`
/// (see [`ItemTemplate::typed_skills`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ItemSkill {
    pub skill_id: i32,
    pub level: i32,
    /// `subLevel`, default 0: the skill instance is `SkillData.getSkill(id,
    /// level, subLevel)`. Only 26 `NORMAL` lines on this dist set one, all
    /// Talisman - Abundance (21364) at 2001–9004, each its own variant.
    #[serde(default)]
    pub sub_level: i32,
    pub kind: ItemSkillType,
    /// `type_chance`, default 100.
    pub chance: i32,
    /// `type_value`, default 0: the enchant an `ON_ENCHANT` skill needs.
    pub value: i32,
}

/// One `<capsuled_items><item .../></capsuled_items>` entry (Java
/// `ExtractableProduct`). `chance` is pre-scaled the same way Java's
/// constructor does (`(int) (chance * 1000)`), so it compares directly
/// against a `World::roll(100_000)` draw.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct CapsuledItem {
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    pub chance: i32,
    /// `minEnchant`/`maxEnchant` (default 0): when `max_enchant > 0`,
    /// `ExtractableItems` gives the product `Rnd.get(min, max)` enchant. 203
    /// entries on this dist set them (the +7 shirts among them).
    #[serde(default)]
    pub min_enchant: i32,
    #[serde(default)]
    pub max_enchant: i32,
}

/// Parsed `<stats>` block of an equipable item (Java `ItemTemplate`'s
/// `_funcTemplates`, all `FuncAdd`). Kept in a side-map on [`super::ItemData`] rather
/// than on [`ItemTemplate`] so the (many) template literals stay untouched.
/// The stats engine distinguishes two application rules when the item is worn
/// (see `Player::recalculate_stats`), matching the Java stat finalizers:
///   * **weapon-replace** (`calcWeaponBaseValue`): the equipped weapon's
///     `pAtk`/`mAtk`/`pAtkSpd`/`critRate`/`mCritRate` value *replaces* the wearer's
///     naked class base before the STR/level multipliers apply;
///   * **sum-add** (`calcWeaponPlusBaseValue` / paperdoll loop): `pDef`/`mDef`/
///     `accCombat`/`accMagic`/`rEvas`/`mEvas`/`maxHp`/`maxMp` are summed across
///     every equipped piece and added on top of the computed base.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ItemStats {
    /// `<stat type="..">` entries mapped to an engine [`Stat`], in document
    /// order. Types the engine doesn't compute yet (elemental power/res,
    /// `sDef`, `rShld`, …) are dropped during parse.
    pub bonuses: Vec<(Stat, f64)>,
    /// `pAtkRange` — a weapon-only template constant (not a `Stat`); replaces
    /// `CombatStats.atk_range` while the weapon is equipped.
    pub atk_range: Option<i32>,
    /// `randomDamage` — weapon damage spread; replaces `CombatStats.random_dmg`
    /// (class templates all declare 10) while the weapon is equipped.
    pub random_damage: Option<i32>,
    /// `sDef` — a shield's block defence (added to the wearer's pDef on a
    /// successful shield block, Java `getShldDef`). Shield-only.
    pub shield_def: Option<i32>,
    /// `rShld` — a shield's base block *rate* (percent, before the CON bonus),
    /// Java `Stat.SHIELD_DEFENCE_RATE`. Shield-only.
    pub shield_rate: Option<i32>,
}

/// The datapack's per-item transfer restrictions (Java `ItemTemplate`'s
/// `_dropable` / `_tradeable` / `_destroyable` / `_depositable`). Every flag
/// defaults to **true** in Java — `set.getBoolean("is_dropable", true)` — so an
/// item is fully transferable unless its XML says otherwise; `Default` here
/// mirrors that, which also keeps `..Default::default()` test fixtures
/// permissive.
///
/// Time-limited reward boxes such as *Mage Class Equipment Set (10-day)*
/// (15195) declare all three of `is_tradable`/`is_dropable`/`is_sellable` as
/// `false`: they may only be used, warehoused or destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per `is_*` flag of the item XML"
)]
pub struct TradeFlags {
    /// `<set name="is_dropable">` — may be dropped on the ground
    /// (`RequestDropItem`) and scattered by `Player.onDieDropItem`.
    pub dropable: bool,
    /// `<set name="is_tradable">` — may change owner: player trade, private
    /// store (buy and sell), mail attachment.
    pub tradable: bool,
    /// `<set name="is_destroyable">` — may be destroyed (`RequestDestroyItem`).
    pub destroyable: bool,
    /// `<set name="is_depositable">` — may be put in a warehouse. Java forces
    /// this to `!is_questitem` for quest items; for everything else it reads
    /// the tag (default true). Note `Item.isDepositable(isPrivateWareHouse)`
    /// only additionally demands tradability for the *clan* warehouse and
    /// freight — a private warehouse takes untradable items, which is why a
    /// bound reward box can still be stored.
    pub depositable: bool,
}

impl Default for TradeFlags {
    fn default() -> Self {
        Self {
            dropable: true,
            tradable: true,
            destroyable: true,
            depositable: true,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per flag of the item XML"
)]
pub struct ItemTemplate {
    pub item_id: i32,
    pub name: String,
    pub kind: ItemKind,
    /// `<set name="crystal_type"/>` — the item's grade, `None` when undeclared.
    /// Drives the expertise/grade penalty (`refresh_expertise_penalty`).
    pub crystal_type: CrystalType,
    /// `<set name="blessed"/>` — Java `ItemTemplate.isBlessed()`
    /// (`set.getBoolean("blessed", false)`, so only `true` counts). A blessed
    /// R-grade piece pays its enchant bonuses at the blessed rates.
    #[serde(default)]
    pub blessed: bool,
    /// `<set name="is_dragon_weapon"/>` — Java `Weapon.isDragonWeapon()`. A
    /// `PvP` hit from one is scaled by the target's `DRAGON_WEAPON_DEFENCE`.
    #[serde(default)]
    pub is_dragon_weapon: bool,
    /// `<set name="crystal_count"/>` — crystals yielded on crystallization (0 =
    /// not crystallizable).
    pub crystal_count: i32,
    /// `<set name="damage_range" val="0;0;radius;angle"/>` — the weapon's
    /// melee sweep geometry (Java `Weapon.getBaseAttackRadius/Angle`). A
    /// polearm reaches 66 with a 120° arc; a sword 40/120. Java's fallback when
    /// the tag is absent or malformed is radius 40, angle **0** — an angle of 0
    /// makes the multi-target sweep hit nothing, which is the intended
    /// "single-target weapon" behaviour.
    pub attack_radius: i32,
    pub attack_angle: i32,
    /// `<set name="mp_consume"/>` — MP a **ranged** weapon spends per shot
    /// (Short Bow 13 → 1). 0 for everything else.
    pub mp_consume: i32,
    /// `<set name="reduced_mp_consume" val="chance,count"/>` — some bows roll a
    /// cheaper shot (26 on this dist, e.g. "42,1"): `Rnd.get(100) < chance`
    /// swaps in `count` MP.
    pub reduced_mp_consume: i32,
    pub reduced_mp_consume_chance: i32,
    /// `<set name="reduced_soulshot" val="chance,count"/>` — the percent
    /// chance that a soulshot charge spends `count` shots, not the weapon's
    /// usual number (`Weapon.getReducedSoulShot` / `getReducedSoulShotChance`).
    pub reduced_soulshot: i32,
    pub reduced_soulshot_chance: i32,
    pub body_part: i64,
    pub weight: i32,
    pub is_stackable: bool,
    /// `<set name="is_infinite">` (Java `EtcItem._infinite`) — ammunition that
    /// is never spent. `PlayerInventory.reduceArrowCount` returns before the
    /// decrement for these, so an infinite quiver lasts forever. This dist
    /// ships 14 of them: arrows 32249-32255 and bolts 32256-32262.
    pub is_infinite: bool,
    pub type1: i32,
    pub type2: i32,
    pub is_quest_item: bool,
    /// `<set name="is_sellable">` (Java `ItemTemplate._sellable`, default
    /// **true**) — whether a merchant buys the item; gates both the sell-tab
    /// listing and `RequestSellItem`. Note the derived `Default` yields
    /// `false` — test fixtures built with `..Default::default()` are
    /// non-sellable unless they say otherwise.
    pub is_sellable: bool,
    /// `<set name="is_freightable">` (Java `ItemTemplate._freightable`, default
    /// **false**) — whether the item may be sent to another character on the
    /// account through the freight (`RequestPackageSend`). 3457 items declare
    /// it on this dist; everything else is refused.
    pub is_freightable: bool,
    /// `is_dropable` / `is_tradable` / `is_destroyable` / `is_depositable` —
    /// see [`TradeFlags`]. Grouped into a sub-struct so the derived `Default`
    /// on `ItemTemplate` yields Java's permissive defaults (everything allowed)
    /// instead of `false` (everything forbidden).
    pub trade_flags: TradeFlags,
    /// `<set name="time">` — lifetime in minutes for a time-limited item
    /// (Java `ItemTemplate.getTime()`, `-1`/absent = permanent). An instance
    /// takes its expiry stamp from it when created; see
    /// `game_loop::items::life_time`.
    pub time: i32,
    /// `<set name="duration">` — a **shadow item**'s starting mana, in
    /// minutes of wear (Java `ItemTemplate.getDuration()`, `-1`/absent =
    /// not a shadow item). Every freshly created instance starts at this
    /// value (Java's `Item` constructors: `_mana = _itemTemplate
    /// .getDuration()`), and `Item.isShadowItem()` is simply `mana >= 0`.
    /// 1353 items declare it on this dist, the `Shadow Item: …` weapons (90
    /// or 300 minutes) and the talismans among them. See
    /// `game_loop::items::item_mana`.
    pub duration: i32,
    /// `<set name="price">` — the reference price (sell value = half of it;
    /// the `CorrectPrices` buylist floor uses it too). 0 when undeclared.
    pub price: i64,
    /// `<set name="handler">`, resolved to a typed dispatch target.
    pub handler: ItemHandler,
    /// `<capsuled_items>` children, in document order (`ExtractableItems`
    /// rolls each entry independently against its `chance`).
    pub capsuled_items: Vec<CapsuledItem>,
    /// `<set name="extractableCountMin">` — 0 (the common case) means "no
    /// minimum, one pass over the list is enough"; > 0 means keep re-rolling
    /// the whole list until at least this many distinct entries have hit
    /// (Java `ExtractableItems.useItem`'s `while` loop — used by "pick one of
    /// N" reward boxes).
    pub extractable_count_min: i32,
    /// `<set name="extractableCountMax">` — 0 (the common case) means "no
    /// cap, grant every entry that hits"; `ExtractableItems` stops rolling
    /// once this many entries have been granted.
    pub extractable_count_max: i32,
    /// `<skills><skill id=".." level=".." /></skills>` (Java
    /// `EtcItem._skills`, read by `ItemSkillsTemplate.useItem` via
    /// `getSkills(ItemSkillType.NORMAL)`) — `(skill_id, skill_level)` pairs,
    /// in document order.
    pub item_skills: Vec<(i32, i32)>,
    /// The `<skills>` lines of every other [`ItemSkillType`], in document
    /// order. Java's `getAllSkills()` is these plus [`Self::item_skills`].
    /// A `NORMAL` line with a `subLevel` is kept here too, whole, beside its
    /// pair in [`Self::item_skills`]: [`Self::normal_sub_level`] reads it, so
    /// the pair list (and every fixture that builds one) stays as it was.
    pub typed_skills: Vec<ItemSkill>,
    /// `<set name="equip_reuse_delay">` in ms (Java reads seconds and
    /// multiplies by 1000) — the lock an equipped item's active skills get.
    pub equip_reuse_delay_ms: i32,
    /// `<set name="reuse_delay">` in ms (Java `ItemTemplate._reuseDelay`): an
    /// etc item's own reuse, stamped by `UseItem` after a successful use. A
    /// weapon's attack reuse reads the same key; no use path stamps a weapon.
    pub reuse_delay: i32,
    /// `<set name="shared_reuse_group">`: items in one group share the stamp
    /// (`getReuseDelayOnGroup`), and the client greys them out together.
    pub shared_reuse_group: i32,
    /// `EnchantItemOptions.xml` for this item: enchant level → the three
    /// option ids it carries at that level (0 where none). Empty for the many
    /// items that have no entry; filled after load by
    /// [`crate::enchant_item_options`].
    #[serde(default)]
    pub enchant_options: std::collections::BTreeMap<i32, [i32; 3]>,
    /// `<set name="isAppearanceable">` (Java `isAppearanceable`) — an
    /// appearance stone may modify it, and it may lend its look.
    #[serde(default)]
    pub is_appearanceable: bool,
    /// `<set name="etcitem_type">`, narrowed to enchant classification.
    pub etc_item_type: EtcItemType,
    /// `<set name="enchant_enabled">` (Java `_enchantable`) — whether this item
    /// can be enchanted at all.
    pub enchant_enabled: bool,
    /// `<set name="enchant_limit">` (Java `_enchantLimit`, 0 = no limit) — the
    /// cap an enchant scroll may not push past.
    pub enchant_limit: i32,
    /// `<set name="is_magic_weapon">` (Java `Weapon._isMagicWeapon`; false for
    /// non-weapons) — splits the fighter/mage enchant rate groups.
    pub is_magic_weapon: bool,
    /// `<set name="isForceEquip">` (Java `Weapon._isForceEquip`; false for
    /// non-weapons): the combat flag and territory wards, which neither the
    /// player (unless GM) nor a disarm takes off.
    pub is_force_equip: bool,
    /// `<set name="immediate_effect">` / `<set name="ex_immediate_effect">`
    /// (Java `ItemTemplate.hasImmediateEffect`/`hasExImmediateEffect`, both
    /// default false). Either one makes `ItemSkillsTemplate` fire the item's
    /// skills instantly instead of casting them; `immediate_effect` alone
    /// also feeds `checkConsume`.
    pub immediate_effect: bool,
    pub ex_immediate_effect: bool,
    /// `<set name="default_action">` — only the values `checkConsume`
    /// distinguishes are kept (see [`ActionType`]).
    pub default_action: ActionType,
    /// `<cond>` blocks, in document order (Java `ItemTemplate._preConditions`).
    /// `ANDed` at evaluation, each with its own refusal message — see
    /// [`crate::item_cond`].
    pub pre_conditions: Vec<ItemCondition>,
    /// `<set name="is_oly_restricted">` (Java `_isOlyRestricted`) — barred from
    /// an Olympiad match. Java ORs this with `Config.LIST_OLY_RESTRICTED_ITEMS`
    /// at the call site, which is empty on this dist.
    pub is_oly_restricted: bool,
    /// `<set name="is_event_restricted">` (Java `_isEventRestricted`) — barred
    /// while the holder is on an event.
    pub is_event_restricted: bool,
    /// `<set name="commissionItemType"/>` as its client id (Java
    /// `ItemTemplate.getCommissionItemType()`, default `OTHER_ITEM`): the
    /// auction house category the item lists under.
    #[serde(default)]
    pub commission_item_type: i32,
    /// `<set name="for_npc">` (Java `_forNpc`, 508 items here) — the item may
    /// be handed to a pet at all. `RequestPetUseItem` refuses anything else
    /// before it reaches the conditions.
    pub for_npc: bool,
    /// `<set name="change_weaponId">` (Java `Weapon._changeWeaponId`) — the
    /// item this weapon turns into under a change-weapon skill; 0 for none.
    pub change_weapon_id: i32,
    /// `<set name="ensoulNormalSlots">` (Java `getEnsoulSlots`) — regular soul
    /// crystal slots, 0-2.
    #[serde(default)]
    pub ensoul_normal_slots: i32,
    /// `<set name="ensoulSpecialSlots">` (Java `getSpecialEnsoulSlots`) — the
    /// special (mystic) soul crystal slot, 0 or 1.
    #[serde(default)]
    pub ensoul_special_slots: i32,
    /// `<set name="element_enabled">` (Java `ItemTemplate.isElementable`):
    /// attribute stones and crystals can be used on it.
    #[serde(default)]
    pub elementable: bool,
    /// The template's own attributes, from its element `<stat>`s (Java
    /// `ItemTemplate.getAttributes`). An item that has them shows them in
    /// place of any it was given.
    #[serde(default)]
    pub attributes: crate::model::attributes::ItemAttributes,
}

#[cfg(any(test, feature = "test-support"))]
impl ItemTemplate {
    /// A blank template carrying **Java's** field defaults, for test fixtures.
    ///
    /// The derived `Default` is a zero-fill, which disagrees with Java in four
    /// places. Every hand-written fixture in the tree used to correct them by
    /// spelling out all ~35 fields; build on this instead and list only what
    /// the test is actually about.
    ///
    /// | field | derived `Default` | Java |
    /// |---|---|---|
    /// | `time` / `duration` | `0` | `-1` (permanent) |
    /// | `attack_radius` | `0` | `40` (single-target melee reach) |
    /// | `is_sellable` | `false` | `true` |
    #[must_use]
    pub fn for_test() -> Self {
        Self {
            time: -1,
            duration: -1,
            attack_radius: 40,
            is_sellable: true,
            ..Default::default()
        }
    }
}

impl ItemTemplate {
    /// The `subLevel` of this item's `NORMAL` line `(skill_id, level)` — 0
    /// for every line but the talismans' (see [`Self::typed_skills`]).
    #[must_use]
    pub fn normal_sub_level(&self, skill_id: i32, level: i32) -> i32 {
        self.typed_skills
            .iter()
            .find(|s| s.kind == ItemSkillType::Normal && s.skill_id == skill_id && s.level == level)
            .map_or(0, |s| s.sub_level)
    }

    /// Java `isCrystallizable`: a grade and a crystal count.
    #[must_use]
    pub fn is_crystallizable(&self) -> bool {
        self.crystal_type != CrystalType::None && self.crystal_count > 0
    }

    /// Java `getCrystalCount(enchantLevel)`: past +3, armor and accessories
    /// add the grade's armor bonus × (3e − 6), weapons its weapon bonus ×
    /// (2e − 3); from +1 to +3 both add their bonus × e.
    #[must_use]
    pub fn crystal_count_at(&self, enchant: i32) -> i32 {
        let (armor_steps, weapon_steps) = if enchant > 3 {
            (3 * enchant - 6, 2 * enchant - 3)
        } else if enchant > 0 {
            (enchant, enchant)
        } else {
            return self.crystal_count;
        };
        match self.type2 {
            TYPE2_SHIELD_ARMOR | TYPE2_ACCESSORY => {
                self.crystal_count + self.crystal_type.crystal_enchant_bonus(false) * armor_steps
            }
            TYPE2_WEAPON => {
                self.crystal_count + self.crystal_type.crystal_enchant_bonus(true) * weapon_steps
            }
            _ => self.crystal_count,
        }
    }

    /// Java `Item.getEnchantOptions()`: the three option ids at
    /// `enchant_level`, zeros when the level has none. What the item block
    /// and `EnchantResult` show.
    #[must_use]
    pub fn enchant_options_at(&self, enchant_level: i32) -> [i32; 3] {
        self.enchant_options
            .get(&enchant_level)
            .copied()
            .unwrap_or([0; 3])
    }

    /// A weapon or a piece of armor, as opposed to an `EtcItem`.
    #[must_use]
    pub fn is_weapon_or_armor(&self) -> bool {
        matches!(self.kind, ItemKind::Weapon | ItemKind::Armor)
    }

    /// `ItemTemplate.isEquipable`: has a body part and isn't an `EtcItem`.
    #[must_use]
    pub fn is_equipable(&self) -> bool {
        self.kind != ItemKind::Etc && self.body_part != SLOT_NONE
    }

    /// Whether using the item puts it on. Java's `UseItem` asks
    /// `Item.isEquipable()`, any item with a body part; of the `Etc` ones only
    /// bait is let through here, and not the coupons and pendants that name the
    /// part they are for. Arrows and bolts go on this way too (`equipItem`'s
    /// same-grade rule is in `may_equip`).
    #[must_use]
    pub fn is_worn_by_use(&self) -> bool {
        use super::kinds::EtcItemType;
        self.is_equipable()
            || (matches!(
                self.etc_item_type,
                EtcItemType::Lure | EtcItemType::Arrow | EtcItemType::Bolt
            ) && self.body_part != SLOT_NONE)
    }

    /// `ItemTemplate._heroItem` — an id range computed in the constructor, not a
    /// datapack flag: the hero weapons (6611-6621), the hero circlet
    /// (6842) and the three later hero accessories (9388-9390).
    #[must_use]
    pub fn is_hero_item(&self) -> bool {
        (6611..=6621).contains(&self.item_id)
            || (9388..=9390).contains(&self.item_id)
            || self.item_id == 6842
    }

    /// `ItemTemplate._common` — another constructor id range: 11605-12361 and
    /// 20639-20653.
    #[must_use]
    pub fn is_common(&self) -> bool {
        (11605..=12361).contains(&self.item_id) || (20639..=20653).contains(&self.item_id)
    }

    /// `ItemTemplate._pvpItem` — a constructor id range, like the two above.
    /// Only the augment packets read it (`AltAllowAugmentPvPItems`).
    #[must_use]
    pub fn is_pvp_item(&self) -> bool {
        let id = self.item_id;
        (10667..=10835).contains(&id)
            || (12852..=12977).contains(&id)
            || (14363..=14525).contains(&id)
            || matches!(id, 14528 | 14529 | 14558)
            || (15913..=16024).contains(&id)
            || (16134..=16147).contains(&id)
            || matches!(id, 16149 | 16151 | 16153 | 16155 | 16157 | 16159)
            || (16168..=16176).contains(&id)
            || (16179..=16220).contains(&id)
            || (21932..=21934).contains(&id)
            || id == 21938
            || (21952..=21954).contains(&id)
            || id == 21958
            || (21970..=21972).contains(&id)
    }

    /// `ItemTemplate.isEnchantable` — narrowed to the `enchant_enabled` flag
    /// (the `Config.ENCHANT_BLACKLIST` check isn't modelled).
    #[must_use]
    pub fn is_enchantable(&self) -> bool {
        self.enchant_enabled
    }

    /// `ItemTemplate.isDropable` — droppable on the ground and by a death
    /// drop. The instance's part of `Item.isDropable` (augmented, visual id)
    /// is `game_loop::items::item_lock::is_dropable`.
    #[must_use]
    pub fn is_dropable(&self) -> bool {
        self.trade_flags.dropable
    }

    /// `Item.isTradeable` — may change owner (trade, private store, mail).
    #[must_use]
    pub fn is_tradable(&self) -> bool {
        self.trade_flags.tradable
    }

    /// `Item.isDestroyable` — may be destroyed by the player.
    #[must_use]
    pub fn is_destroyable(&self) -> bool {
        self.trade_flags.destroyable
    }

    /// `Item.isDepositable(isPrivateWareHouse)` minus the equipped check (the
    /// caller owns that, since it needs the inventory). A private warehouse
    /// accepts any depositable item; the clan warehouse and freight also
    /// require tradability.
    #[must_use]
    pub fn is_depositable(&self, private_warehouse: bool) -> bool {
        self.trade_flags.depositable && (private_warehouse || self.is_tradable())
    }

    /// `Item.isTimeLimitedItem` — the template declares a `time` lifetime, so
    /// the item expires. Java refuses to scatter such items on death.
    #[must_use]
    pub fn is_time_limited(&self) -> bool {
        self.time > 0
    }

    /// What a merchant pays for one of these: half the reference price (Java
    /// `getReferencePrice() / 2`, spelled out at every use site there). Also
    /// the `Config.CORRECT_PRICES` floor a buy-list product may not undercut.
    ///
    /// Per **unit** — a stack costs `sell_price() * count`, halving before the
    /// multiply, which is what Java does and what the odd-priced items round
    /// against.
    #[must_use]
    pub fn sell_price(&self) -> i64 {
        self.price / 2
    }
}
