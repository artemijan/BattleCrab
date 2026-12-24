//! Reading `data/stats/items/*.xml` into [`super::ItemTemplate`]s — the port
//! of Java's `DocumentItem`.

use super::kinds::{
    ActionType, ArmorType, CrystalType, EtcItemType, ItemHandler, ItemKind, WeaponType,
};
use super::template::{
    CapsuledItem, ItemSkill, ItemSkillType, ItemStats, ItemTemplate, TradeFlags,
};
use super::{
    ADENA_ID, ANCIENT_ADENA_ID, ItemData, SLOT_L_BRACELET, SLOT_L_EAR, SLOT_L_FINGER, SLOT_L_HAND,
    SLOT_LR_EAR, SLOT_LR_FINGER, SLOT_NECK, SLOT_R_BRACELET, SLOT_R_EAR, SLOT_R_FINGER,
    TYPE1_ITEM_QUESTITEM_ADENA, TYPE1_SHIELD_ARMOR, TYPE1_WEAPON_RING_EARRING_NECKLACE,
    TYPE2_ACCESSORY, TYPE2_MONEY, TYPE2_OTHER, TYPE2_QUEST, TYPE2_SHIELD_ARMOR, TYPE2_WEAPON,
    slot_mask,
};
use crate::data::item_cond::{self, CondBuilder, ItemCondition};
use crate::data::xml;
use crate::data::xml::{attr_f64, attr_i32, attr_i64, attr_pairs, attr_str};
use crate::model::stats::Stat;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;

/// `damage_range` is `a;b;radius;angle`; Java only reads it when all four parts
/// parse, otherwise falling back to 40/0.
fn damage_range_part(raw: Option<&String>, index: usize, fallback: i32) -> i32 {
    let Some(raw) = raw else { return fallback };
    let parts: Vec<&str> = raw.split(';').collect();
    if parts.len() < 4 {
        return fallback;
    }
    parts
        .get(index)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(fallback)
}

/// `StatSet.getBoolean(key, default)`: `Boolean.parseBoolean` once the key is
/// present, so only a case-insensitive "true" counts.
fn flag(attrs: &FxHashMap<String, String>, key: &str, default: bool) -> bool {
    attrs
        .get(key)
        .map_or(default, |v| v.eq_ignore_ascii_case("true"))
}

/// `StatSet.getInt`/`getLong(key, default)`. Java throws on a value that is
/// not a number, losing the item; every value on this dist parses, and the
/// port takes the default instead.
fn number<T: std::str::FromStr>(attrs: &FxHashMap<String, String>, key: &str, default: T) -> T {
    attrs
        .get(key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// `Weapon`'s `reduced_soulshot` / `reduced_mp_consume`, both "chance,count":
/// `String.split(",")` (trailing empty parts dropped) read only when it gives
/// exactly two parts, `(0, 0)` otherwise.
fn chance_count(attrs: &FxHashMap<String, String>, key: &str) -> (i32, i32) {
    let Some(raw) = attrs.get(key) else {
        return (0, 0);
    };
    let mut parts: Vec<&str> = raw.split(',').collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    match parts.as_slice() {
        [chance, count] => (chance.parse().unwrap_or(0), count.parse().unwrap_or(0)),
        _ => (0, 0),
    }
}

pub(super) fn parse_file(path: &std::path::Path, data: &mut ItemData) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };

    let mut cur_id: Option<i32> = None;
    let mut cur_name = String::new();
    let mut cur_kind = ItemKind::Etc;
    let mut attrs: FxHashMap<String, String> = FxHashMap::default();
    let mut in_capsules = false;
    let mut cur_capsules: Vec<CapsuledItem> = Vec::new();
    let mut in_skills = false;
    let mut cur_item_skills: Vec<ItemSkill> = Vec::new();
    let mut in_stats = false;
    let mut cur_stat_type: Option<String> = None;
    let mut cur_stats = ItemStats::default();
    let mut cur_attributes = crate::model::attributes::ItemAttributes::default();
    let mut cur_conditions: Vec<ItemCondition> = Vec::new();
    let mut conds = CondBuilder::default();

    for event in xml::events(&content) {
        match event {
            Event::Start(e) if e.name().as_ref() == "item" => {
                cur_id = attr_i32(&e, "id");
                cur_name = attr_str(&e, "name").unwrap_or_default();
                cur_kind = match attr_str(&e, "type").as_deref() {
                    Some("Weapon") => ItemKind::Weapon,
                    Some("Armor") => ItemKind::Armor,
                    _ => ItemKind::Etc,
                };
                attrs.clear();
                cur_capsules.clear();
                cur_item_skills.clear();
                cur_conditions.clear();
                cur_stats = ItemStats::default();
                cur_attributes = Default::default();
            }
            Event::Start(e) if e.name().as_ref() == "stats" => {
                in_stats = true;
            }
            Event::End(e) if e.name().as_ref() == "stats" => {
                in_stats = false;
            }
            Event::Start(e) if in_stats && e.name().as_ref() == "stat" => {
                cur_stat_type = attr_str(&e, "type");
            }
            Event::End(e) if in_stats && e.name().as_ref() == "stat" => {
                cur_stat_type = None;
            }
            Event::Text(t) if in_stats && cur_stat_type.is_some() => {
                let ty = cur_stat_type.as_deref().unwrap();
                if let Ok(val) = t.trim().parse::<f64>() {
                    match ty {
                        "pAtkRange" => cur_stats.atk_range = Some(val as i32),
                        "randomDamage" => cur_stats.random_damage = Some(val as i32),
                        "sDef" => cur_stats.shield_def = Some(val as i32),
                        "rShld" => cur_stats.shield_rate = Some(val as i32),
                        _ if attribute_from_xml(ty).is_some() => {
                            if let Some(element) = attribute_from_xml(ty) {
                                cur_attributes.set(element, val as i32);
                            }
                        }
                        _ => {
                            if let Some(stat) = stat_from_xml(ty) {
                                cur_stats.bonuses.push((stat, val));
                            }
                        }
                    }
                }
            }
            Event::Empty(e) if e.name().as_ref() == "set" => {
                if cur_id.is_none() {
                    continue;
                }
                // `parseBeanSet` trims both the name and the value.
                if let (Some(name), Some(val)) = (attr_str(&e, "name"), attr_str(&e, "val")) {
                    attrs.insert(name.trim().to_string(), val.trim().to_string());
                }
            }
            Event::Start(e) if e.name().as_ref() == "capsuled_items" => {
                in_capsules = true;
            }
            Event::End(e) if e.name().as_ref() == "capsuled_items" => {
                in_capsules = false;
            }
            Event::Empty(e) if in_capsules && e.name().as_ref() == "item" => {
                if let (Some(item_id), Some(min), Some(max), Some(chance)) = (
                    attr_i32(&e, "id"),
                    attr_i64(&e, "min"),
                    attr_i64(&e, "max"),
                    attr_f64(&e, "chance"),
                ) {
                    cur_capsules.push(CapsuledItem {
                        item_id,
                        min,
                        max,
                        chance: (chance * 1000.0) as i32,
                        min_enchant: attr_i32(&e, "minEnchant").unwrap_or(0),
                        max_enchant: attr_i32(&e, "maxEnchant").unwrap_or(0),
                    });
                }
            }
            Event::Start(e) if e.name().as_ref() == "skills" => {
                in_skills = true;
            }
            Event::End(e) if e.name().as_ref() == "skills" => {
                in_skills = false;
            }
            Event::Empty(e) if in_skills && e.name().as_ref() == "skill" => {
                if let (Some(id), Some(level)) = (attr_i32(&e, "id"), attr_i32(&e, "level")) {
                    cur_item_skills.push(ItemSkill {
                        skill_id: id,
                        level,
                        sub_level: attr_i32(&e, "subLevel").unwrap_or(0),
                        kind: ItemSkillType::from_name(attr_str(&e, "type").as_deref()),
                        chance: attr_i32(&e, "type_chance").unwrap_or(100),
                        value: attr_i32(&e, "type_value").unwrap_or(0),
                    });
                }
            }
            // `<conditions msgId="113" addName="1"><and><player …/></and>
            // </conditions>` — Java `DocumentItem`'s `conditions` arm
            // (Interlude's `<cond>`). The block's message lives on the
            // `<conditions>` element; the tree is assembled by [`CondBuilder`].
            Event::Start(e) if e.name().as_ref() == "conditions" => {
                conds.begin(item_cond::message_from(
                    attr_str(&e, "msg"),
                    attr_str(&e, "msgId").as_deref(),
                    attr_str(&e, "addName").as_deref(),
                ));
            }
            Event::End(e) if e.name().as_ref() == "conditions" => {
                if let Some(condition) = conds.finish() {
                    cur_conditions.push(condition);
                }
            }
            Event::Start(e) if conds.is_open() => {
                match e.name().as_ref() {
                    // A `<player>`/`<target>` written with an explicit end tag
                    // rather than self-closed. None on this dist, but the two
                    // spellings are the same element.
                    "player" => conds.push_leaf(item_cond::player_condition(&attr_pairs(&e))),
                    "target" => conds.push_leaf(item_cond::target_condition(&attr_pairs(&e))),
                    name => conds.open_group(name),
                }
            }
            Event::Empty(e) if conds.is_open() => match e.name().as_ref() {
                "player" => conds.push_leaf(item_cond::player_condition(&attr_pairs(&e))),
                "target" => conds.push_leaf(item_cond::target_condition(&attr_pairs(&e))),
                _ => {}
            },
            Event::End(e) if conds.is_open() => {
                if !matches!(e.name().as_ref(), "player" | "target") {
                    conds.close_group(e.name().as_ref());
                }
            }
            Event::End(e) if e.name().as_ref() == "item" => {
                // An id a file earlier in name order already defined is
                // skipped whole. Java adds both templates to an identity
                // set and keeps whichever it meets last, an order that
                // changes run to run; the only such id on the dist, 48133,
                // is then the agathion of `48100-48199.xml`, as its
                // neighbours there are, not the bracelet copy of the
                // one-item `48100-48999.xml`. A rule picked on purpose.
                if let Some(item_id) = cur_id.take()
                    && !data.by_id.contains_key(&item_id)
                {
                    let mut template = make_template(
                        item_id,
                        std::mem::take(&mut cur_name),
                        cur_kind,
                        &attrs,
                        std::mem::take(&mut cur_capsules),
                        std::mem::take(&mut cur_item_skills),
                        std::mem::take(&mut cur_conditions),
                    );
                    template.attributes = std::mem::take(&mut cur_attributes);
                    // `Armor.set`: a non-accessory left-hand armor with no
                    // `armor_type` is a SHIELD. No item on this dist declares
                    // SHIELD, so this is where every shield gets its type.
                    let declared = attrs.get("armor_type").map(|s| ArmorType::from_name(s));
                    let armor_type = match declared {
                        None | Some(ArmorType::None)
                            if cur_kind == ItemKind::Armor
                                && template.type2 == TYPE2_SHIELD_ARMOR
                                && template.body_part == SLOT_L_HAND =>
                        {
                            ArmorType::Shield
                        }
                        other => other.unwrap_or(ArmorType::None),
                    };
                    if armor_type != ArmorType::None {
                        data.armor_types.insert(item_id, armor_type);
                    }
                    data.by_id.insert(item_id, template);
                    let stats = std::mem::take(&mut cur_stats);
                    if !stats.bonuses.is_empty()
                        || stats.atk_range.is_some()
                        || stats.random_damage.is_some()
                        || stats.shield_def.is_some()
                        || stats.shield_rate.is_some()
                    {
                        data.stat_bonuses.insert(item_id, stats);
                    }
                    if let Some(wt) = attrs.get("weapon_type").map(|s| WeaponType::from_name(s))
                        && wt != WeaponType::None
                    {
                        data.weapon_types.insert(item_id, wt);
                    }
                    // `Weapon._soulShotCount`/`_spiritShotCount` — only weapons
                    // declaring a non-zero count can charge that shot kind.
                    if cur_kind == ItemKind::Weapon {
                        let ss = number(&attrs, "soulshots", 0);
                        let sps = number(&attrs, "spiritshots", 0);
                        if ss != 0 || sps != 0 {
                            data.weapon_shots.insert(item_id, (ss, sps));
                        }
                        if !flag(&attrs, "isAttackWeapon", true) {
                            data.non_attack_weapons.insert(item_id);
                        }
                        if flag(&attrs, "useWeaponSkillsOnly", false) {
                            data.weapon_skills_only.insert(item_id);
                        }
                    }
                    let auto_destroy_ms =
                        number(&attrs, "auto_destroy_time", -1i32).saturating_mul(1000);
                    if auto_destroy_ms > 0 {
                        data.auto_destroy_ms.insert(item_id, auto_destroy_ms);
                    }
                    if let Some(icon) = attrs.get("icon") {
                        data.icons.insert(item_id, icon.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

fn make_template(
    item_id: i32,
    name: String,
    kind: ItemKind,
    attrs: &FxHashMap<String, String>,
    capsuled_items: Vec<CapsuledItem>,
    skills: Vec<ItemSkill>,
    pre_conditions: Vec<ItemCondition>,
) -> ItemTemplate {
    let is_quest_item = flag(attrs, "is_questitem", false);
    let part = slot_mask(attrs.get("bodypart").map(|s| s.as_str()).unwrap_or("none"));

    let (type1, type2) = match kind {
        ItemKind::Weapon => (TYPE1_WEAPON_RING_EARRING_NECKLACE, TYPE2_WEAPON),
        // `Armor.set`: the nine jewellery body parts, compared whole.
        ItemKind::Armor => match part {
            SLOT_NECK | SLOT_L_EAR | SLOT_R_EAR | SLOT_LR_EAR | SLOT_L_FINGER | SLOT_R_FINGER
            | SLOT_LR_FINGER | SLOT_R_BRACELET | SLOT_L_BRACELET => {
                (TYPE1_WEAPON_RING_EARRING_NECKLACE, TYPE2_ACCESSORY)
            }
            _ => (TYPE1_SHIELD_ARMOR, TYPE2_SHIELD_ARMOR),
        },
        ItemKind::Etc => {
            let type2 = if is_quest_item {
                TYPE2_QUEST
            } else if item_id == ADENA_ID || item_id == ANCIENT_ADENA_ID {
                TYPE2_MONEY
            } else {
                TYPE2_OTHER
            };
            (TYPE1_ITEM_QUESTITEM_ADENA, type2)
        }
    };

    // `EtcItem` alone reads `handler` (`ItemHandler.getHandler(EtcItem)`), so
    // the 33 hair accessories that also declare `ItemSkills` have none.
    let handler = match attrs
        .get("handler")
        .filter(|_| kind == ItemKind::Etc)
        .map(|s| s.as_str())
    {
        Some("ExtractableItems") => ItemHandler::ExtractableItems,
        Some("ItemSkills") => ItemHandler::ItemSkills,
        Some("ItemSkillsTemplate") => ItemHandler::ItemSkillsTemplate,
        Some("Seed") => ItemHandler::Seed,
        Some("SoulShots") => ItemHandler::SoulShots,
        Some("SpiritShot") => ItemHandler::SpiritShot,
        Some("BlessedSpiritShot") => ItemHandler::BlessedSpiritShot,
        Some("EnchantScrolls") => ItemHandler::EnchantScrolls,
        Some("Appearance") => ItemHandler::Appearance,
        Some("EnchantAttribute") => ItemHandler::EnchantAttribute,
        Some("ChangeAttributeCrystal") => ItemHandler::ChangeAttributeCrystal,
        Some("Recipes") => ItemHandler::Recipes,
        Some("BeastSoulShot") => ItemHandler::BeastSoulShot,
        Some("BeastSpiritShot") => ItemHandler::BeastSpiritShot,
        Some("FishShots") => ItemHandler::FishShots,
        Some("SummonItems") => ItemHandler::SummonItems,
        Some("Book") => ItemHandler::Book,
        Some("RollingDice") => ItemHandler::RollingDice,
        Some("PetFood") => ItemHandler::PetFood,
        Some("NicknameColor") => ItemHandler::NicknameColor,
        Some("Bypass") => ItemHandler::Bypass,
        Some("MercTicket") => ItemHandler::MercTicket,
        Some("Elixir") => ItemHandler::Elixir,
        Some("CharmOfCourage") => ItemHandler::CharmOfCourage,
        Some("FatedSupportBox") => ItemHandler::FatedSupportBox,
        Some("PaulinasSupportBox") => ItemHandler::PaulinasSupportBox,
        Some("Harvester") => ItemHandler::Harvester,
        Some("Maps") => ItemHandler::Maps,
        Some("Calculator") => ItemHandler::Calculator,
        Some("SpecialXMas") => ItemHandler::SpecialXMas,
        _ => ItemHandler::None,
    };

    // The `Weapon.set` keys below are read for weapons only, as in Java.
    let is_weapon = kind == ItemKind::Weapon;
    let (reduced_soulshot, reduced_mp_consume) = if is_weapon {
        (
            chance_count(attrs, "reduced_soulshot"),
            chance_count(attrs, "reduced_mp_consume"),
        )
    } else {
        ((0, 0), (0, 0))
    };
    let damage_range = attrs.get("damage_range").filter(|_| is_weapon);
    // `Weapon.set`: a ranged weapon with no `reuse_delay` gets 1500 ms.
    let reuse_delay = match number(attrs, "reuse_delay", 0i32) {
        0 if is_weapon
            && matches!(
                attrs.get("weapon_type").map(|s| WeaponType::from_name(s)),
                Some(WeaponType::Bow | WeaponType::Crossbow | WeaponType::TwoHandCrossbow)
            ) =>
        {
            1500
        }
        delay => delay,
    };
    ItemTemplate {
        item_id,
        name,
        kind,
        crystal_type: CrystalType::from_name(attrs.get("crystal_type").map(|s| s.as_str())),
        blessed: flag(attrs, "blessed", false),
        is_dragon_weapon: is_weapon && flag(attrs, "is_dragon_weapon", false),
        attack_radius: damage_range_part(damage_range, 2, 40),
        attack_angle: damage_range_part(damage_range, 3, 0),
        mp_consume: if is_weapon {
            number(attrs, "mp_consume", 0)
        } else {
            0
        },
        reduced_mp_consume_chance: reduced_mp_consume.0,
        reduced_mp_consume: reduced_mp_consume.1,
        reduced_soulshot_chance: reduced_soulshot.0,
        reduced_soulshot: reduced_soulshot.1,
        crystal_count: number(attrs, "crystal_count", 0),
        body_part: part,
        weight: number(attrs, "weight", 0),
        is_stackable: flag(attrs, "is_stackable", false),
        is_infinite: kind == ItemKind::Etc && flag(attrs, "is_infinite", false),
        type1,
        type2,
        is_quest_item,
        is_sellable: flag(attrs, "is_sellable", true),
        is_freightable: flag(attrs, "is_freightable", false),
        trade_flags: TradeFlags {
            dropable: flag(attrs, "is_dropable", true),
            tradable: flag(attrs, "is_tradable", true),
            destroyable: flag(attrs, "is_destroyable", true),
            // Java reads the tag (default true) with `CustomDepositableEnabled`
            // off, as on this dist; a quest item is kept out of every deposit
            // list anyway by `Item.isAvailable` (TYPE2_QUEST). The port folds
            // that exclusion in here.
            depositable: !is_quest_item && flag(attrs, "is_depositable", true),
        },
        time: number(attrs, "time", -1),
        duration: number(attrs, "duration", -1),
        price: number(attrs, "price", 0),
        handler,
        capsuled_items,
        extractable_count_min: number(attrs, "extractableCountMin", 0),
        extractable_count_max: number(attrs, "extractableCountMax", 0),
        item_skills: skills
            .iter()
            .filter(|s| s.kind == ItemSkillType::Normal)
            .map(|s| (s.skill_id, s.level))
            .collect(),
        typed_skills: skills
            .into_iter()
            .filter(|s| s.kind != ItemSkillType::Normal || s.sub_level != 0)
            .collect(),
        equip_reuse_delay_ms: number(attrs, "equip_reuse_delay", 0i32).saturating_mul(1000),
        reuse_delay,
        shared_reuse_group: number(attrs, "shared_reuse_group", 0),
        enchant_options: Default::default(),
        is_appearanceable: flag(attrs, "isAppearanceable", false),
        etc_item_type: EtcItemType::from_name(attrs.get("etcitem_type").map(|s| s.as_str())),
        enchant_enabled: flag(attrs, "enchant_enabled", false),
        enchant_limit: number(attrs, "enchant_limit", 0),
        is_magic_weapon: is_weapon && flag(attrs, "is_magic_weapon", false),
        is_force_equip: is_weapon && flag(attrs, "isForceEquip", false),
        immediate_effect: flag(attrs, "immediate_effect", false),
        ex_immediate_effect: flag(attrs, "ex_immediate_effect", false),
        default_action: ActionType::from_name(attrs.get("default_action").map(|s| s.as_str())),
        pre_conditions,
        is_oly_restricted: flag(attrs, "is_oly_restricted", false),
        is_event_restricted: flag(attrs, "is_event_restricted", false),
        // `set.getEnum("commissionItemType", …, OTHER_ITEM)`.
        commission_item_type: attrs
            .get("commissionItemType")
            .and_then(|v| super::kinds::commission_item_type_id(v))
            .unwrap_or(super::kinds::COMMISSION_OTHER_ITEM),
        for_npc: flag(attrs, "for_npc", false),
        change_weapon_id: if is_weapon {
            number(attrs, "change_weaponId", 0)
        } else {
            0
        },
        ensoul_normal_slots: number(attrs, "ensoulNormalSlots", 0),
        ensoul_special_slots: number(attrs, "ensoulSpecialSlots", 0),
        elementable: flag(attrs, "element_enabled", false),
        attributes: Default::default(),
    }
}

/// `ItemTemplate.addFunctionTemplate`: a `<stat>` of an element's power or
/// resistance also sets the template's attribute of that element.
fn attribute_from_xml(name: &str) -> Option<crate::model::stats::Element> {
    use crate::model::stats::Element;
    Some(match name {
        "firePower" | "fireRes" => Element::Fire,
        "waterPower" | "waterRes" => Element::Water,
        "windPower" | "windRes" => Element::Wind,
        "earthPower" | "earthRes" => Element::Earth,
        "holyPower" | "holyRes" => Element::Holy,
        "darkPower" | "darkRes" => Element::Dark,
        _ => return None,
    })
}

/// Map an item `<stat type="..">` name to the engine [`Stat`] it feeds.
/// Returns `None` for stat kinds the finalizers don't compute yet (elemental
/// power/resistance, shield defence, `sDef`, `moveSpeed`, …); those are dropped
/// rather than silently miscredited to a related stat. `pAtkRange`/
/// `randomDamage` are handled by the caller (they aren't `Stat`s).
fn stat_from_xml(name: &str) -> Option<Stat> {
    Some(match name {
        "pAtk" => Stat::PhysicalAttack,
        "mAtk" => Stat::MagicalAttack,
        "pDef" => Stat::PhysicalDefence,
        "mDef" => Stat::MagicalDefence,
        "pAtkSpd" => Stat::PhysicalAttackSpeed,
        "mAtkSpd" => Stat::MagicAttackSpeed,
        "critRate" => Stat::CriticalRate,
        "mCritRate" => Stat::MagicCriticalRate,
        "accCombat" => Stat::AccuracyCombat,
        "accMagic" => Stat::AccuracyMagic,
        "rEvas" => Stat::EvasionRate,
        "mEvas" => Stat::MagicEvasionRate,
        "maxHp" => Stat::MaxHp,
        "maxMp" => Stat::MaxMp,
        _ => return None,
    })
}
