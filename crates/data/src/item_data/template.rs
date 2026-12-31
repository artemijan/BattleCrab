use super::kinds::{ActionType, CrystalType, EtcItemType, ItemHandler, ItemKind};
use super::{SLOT_NONE, TYPE2_ACCESSORY, TYPE2_SHIELD_ARMOR, TYPE2_WEAPON};
use crate::item_cond::ItemCondition;
use crate::model::stats::Stat;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ItemSkillType {
    Normal,
    OnEnchant,
    OnEquip,
    OnUnequip,
    OnCriticalSkill,
    OnMagicSkill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ItemSkill {
    pub skill_id: i32,
    pub level: i32,
    #[serde(default)]
    pub sub_level: i32,
    pub kind: ItemSkillType,
    pub chance: i32,
    pub value: i32,
}

/// `chance` is pre-scaled by 1000, to compare directly against
/// `World::roll(100_000)`.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct CapsuledItem {
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    pub chance: i32,
    #[serde(default)]
    pub min_enchant: i32,
    #[serde(default)]
    pub max_enchant: i32,
}

/// While worn, the weapon's `pAtk`/`mAtk`/`pAtkSpd`/`critRate`/`mCritRate`
/// replace the class base; the other stats are summed across equipped pieces
/// and added on top.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ItemStats {
    pub bonuses: Vec<(Stat, f64)>,
    pub atk_range: Option<i32>,
    pub random_damage: Option<i32>,
    pub shield_def: Option<i32>,
    pub shield_rate: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per `is_*` flag of the item XML"
)]
pub struct TradeFlags {
    pub dropable: bool,
    pub tradable: bool,
    pub destroyable: bool,
    /// Quest items are never depositable. The clan warehouse and freight also
    /// require tradability; a private warehouse does not.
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
    pub crystal_type: CrystalType,
    #[serde(default)]
    pub blessed: bool,
    #[serde(default)]
    pub is_dragon_weapon: bool,
    pub crystal_count: i32,
    /// Without the tag: radius 40, angle 0; angle 0 makes the multi-target
    /// sweep hit nothing.
    pub attack_radius: i32,
    pub attack_angle: i32,
    pub mp_consume: i32,
    /// `Rnd.get(100) < chance` swaps in `count` MP.
    pub reduced_mp_consume: i32,
    pub reduced_mp_consume_chance: i32,
    pub reduced_soulshot: i32,
    pub reduced_soulshot_chance: i32,
    pub body_part: i64,
    pub weight: i32,
    pub is_stackable: bool,
    pub is_infinite: bool,
    pub type1: i32,
    pub type2: i32,
    pub is_quest_item: bool,
    pub is_sellable: bool,
    pub is_freightable: bool,
    pub trade_flags: TradeFlags,
    /// Minutes; -1 means permanent.
    pub time: i32,
    /// Minutes of wear; -1 means not a shadow item.
    pub duration: i32,
    pub price: i64,
    pub handler: ItemHandler,
    pub capsuled_items: Vec<CapsuledItem>,
    /// 0 means one pass; above 0, the whole list is re-rolled until at least
    /// this many entries hit.
    pub extractable_count_min: i32,
    /// 0 means no cap.
    pub extractable_count_max: i32,
    pub item_skills: Vec<(i32, i32)>,
    /// A `NORMAL` line with a `subLevel` is kept here too, beside its pair in
    /// [`Self::item_skills`].
    pub typed_skills: Vec<ItemSkill>,
    /// Milliseconds.
    pub equip_reuse_delay_ms: i32,
    /// Milliseconds. A weapon's attack reuse reads the same key.
    pub reuse_delay: i32,
    pub shared_reuse_group: i32,
    #[serde(default)]
    pub enchant_options: std::collections::BTreeMap<i32, [i32; 3]>,
    #[serde(default)]
    pub is_appearanceable: bool,
    pub etc_item_type: EtcItemType,
    pub enchant_enabled: bool,
    pub enchant_limit: i32,
    pub is_magic_weapon: bool,
    pub is_force_equip: bool,
    /// Either one fires the item's skills instantly; only `immediate_effect`
    /// also feeds `checkConsume`.
    pub immediate_effect: bool,
    pub ex_immediate_effect: bool,
    pub default_action: ActionType,
    pub pre_conditions: Vec<ItemCondition>,
    pub is_oly_restricted: bool,
    pub is_event_restricted: bool,
    #[serde(default)]
    pub commission_item_type: i32,
    pub for_npc: bool,
    pub change_weapon_id: i32,
    #[serde(default)]
    pub ensoul_normal_slots: i32,
    #[serde(default)]
    pub ensoul_special_slots: i32,
    #[serde(default)]
    pub elementable: bool,
    #[serde(default)]
    pub attributes: crate::model::attributes::ItemAttributes,
}

#[cfg(any(test, feature = "test-support"))]
impl ItemTemplate {
    /// Test fixtures: differs from `Default` in `time`/`duration` (-1),
    /// `attack_radius` (40) and `is_sellable` (true).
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
    #[must_use]
    pub fn normal_sub_level(&self, skill_id: i32, level: i32) -> i32 {
        self.typed_skills
            .iter()
            .find(|s| s.kind == ItemSkillType::Normal && s.skill_id == skill_id && s.level == level)
            .map_or(0, |s| s.sub_level)
    }

    #[must_use]
    pub fn is_crystallizable(&self) -> bool {
        self.crystal_type != CrystalType::None && self.crystal_count > 0
    }

    /// Past +3, armor adds its bonus x (3e - 6) and weapons x (2e - 3); from +1
    /// to +3 both add bonus x e.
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

    #[must_use]
    pub fn enchant_options_at(&self, enchant_level: i32) -> [i32; 3] {
        self.enchant_options
            .get(&enchant_level)
            .copied()
            .unwrap_or([0; 3])
    }

    #[must_use]
    pub fn is_weapon_or_armor(&self) -> bool {
        matches!(self.kind, ItemKind::Weapon | ItemKind::Armor)
    }

    #[must_use]
    pub fn is_equipable(&self) -> bool {
        self.kind != ItemKind::Etc && self.body_part != SLOT_NONE
    }

    #[must_use]
    pub fn is_worn_by_use(&self) -> bool {
        use super::kinds::EtcItemType;
        self.is_equipable()
            || (matches!(
                self.etc_item_type,
                EtcItemType::Lure | EtcItemType::Arrow | EtcItemType::Bolt
            ) && self.body_part != SLOT_NONE)
    }

    #[must_use]
    pub fn is_hero_item(&self) -> bool {
        (6611..=6621).contains(&self.item_id)
            || (9388..=9390).contains(&self.item_id)
            || self.item_id == 6842
    }

    #[must_use]
    pub fn is_common(&self) -> bool {
        (11605..=12361).contains(&self.item_id) || (20639..=20653).contains(&self.item_id)
    }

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

    /// Ignores the enchant blacklist; only the template flag.
    #[must_use]
    pub fn is_enchantable(&self) -> bool {
        self.enchant_enabled
    }

    #[must_use]
    pub fn is_dropable(&self) -> bool {
        self.trade_flags.dropable
    }

    #[must_use]
    pub fn is_tradable(&self) -> bool {
        self.trade_flags.tradable
    }

    #[must_use]
    pub fn is_destroyable(&self) -> bool {
        self.trade_flags.destroyable
    }

    /// Does not check whether the item is equipped; the caller owns that.
    #[must_use]
    pub fn is_depositable(&self, private_warehouse: bool) -> bool {
        self.trade_flags.depositable && (private_warehouse || self.is_tradable())
    }

    #[must_use]
    pub fn is_time_limited(&self) -> bool {
        self.time > 0
    }

    /// Per unit: a stack costs `sell_price() * count`, halving before the
    /// multiply.
    #[must_use]
    pub fn sell_price(&self) -> i64 {
        self.price / 2
    }
}
