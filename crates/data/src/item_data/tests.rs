//! Item catalogue tests: how the loader reads an `<item>`, on made-up ones, and
//! the guard that keeps `ItemTemplate::for_test`'s reduced fixture honest.

use super::kinds::{ActionType, ArmorType, CrystalType, EtcItemType, ItemHandler, ItemKind};
use super::template::{ItemSkillType, ItemTemplate, TradeFlags};
use super::*;
use crate::enums::Race;
use crate::item_cond::{Cond, CondMessage, ItemCondition};

/// Load the `<item>`s of `xml` through [`ItemData::load_from`], from a
/// datapack folder of their own.
fn parse_items(xml: &str) -> ItemData {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "l2r_items_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let dir = root.join(ITEMS_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("items.xml"), format!("<list>{xml}</list>")).unwrap();
    let data = ItemData::load_from(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(root);
    data
}

/// The `Weapon.set` keys are read for weapons only, and `ADENA_ID` is money.
#[test]
fn a_weapon_and_an_etc_item_read_their_own_keys() {
    let data = parse_items(
        r#"<item id="1" name="Blade" type="Weapon">
            <set name="bodypart" val="rhand" />
            <set name="crystal_type" val="D" />
            <set name="weight" val=" 1600 " />
            <set name="weapon_type" val="SWORD" />
            <set name="damage_range" val="0;0;66;120" />
            <set name="mp_consume" val="3" />
            <set name="soulshots" val="2" />
            <set name="spiritshots" val="1" />
            <skills>
                <skill id="70" level="2" />
                <skill id="71" level="1" type="ON_ENCHANT" type_value="4" />
            </skills>
        </item>
        <item id="2" name="Stick" type="Weapon"><set name="damage_range" val="0;66;120" /></item>
        <item id="57" name="Adena" type="EtcItem">
            <set name="is_stackable" val="true" />
            <set name="damage_range" val="0;0;66;120" />
            <set name="mp_consume" val="3" />
            <set name="soulshots" val="2" />
            <set name="immediate_effect" val="true" />
            <set name="default_action" val="SKILL_REDUCE" />
            <set name="etcitem_type" val="ARROW" />
        </item>
        <item id="1" name="Copy" type="Armor"></item>"#,
    );
    let blade = data.get(1).unwrap();
    assert_eq!(blade.name, "Blade", "the first of two with one id stays");
    assert_eq!(blade.kind, ItemKind::Weapon);
    assert_eq!(blade.body_part, SLOT_R_HAND);
    assert!(blade.is_equipable());
    assert_eq!(blade.crystal_type, CrystalType::D);
    assert_eq!(blade.weight, 1600);
    assert_eq!(data.weapon_type(1), WeaponType::Sword);
    assert_eq!((blade.attack_radius, blade.attack_angle), (66, 120));
    assert_eq!(blade.mp_consume, 3);
    assert_eq!((data.soulshot_count(1), data.spiritshot_count(1)), (2, 1));
    // Only a `NORMAL` skill, the default type, is a plain item skill.
    assert_eq!(blade.item_skills, [(70, 2)]);
    assert_eq!(blade.typed_skills.len(), 1);
    assert_eq!(blade.typed_skills[0].kind, ItemSkillType::OnEnchant);
    assert_eq!(
        (blade.typed_skills[0].value, blade.typed_skills[0].chance),
        (4, 100)
    );

    // `damage_range` counts only with all four of its parts.
    let stick = data.get(2).unwrap();
    assert_eq!((stick.attack_radius, stick.attack_angle), (40, 0));
    assert_eq!(stick.crystal_type, CrystalType::None);

    let adena = data.get(ADENA_ID).unwrap();
    assert_eq!(adena.type2, TYPE2_MONEY);
    assert!(adena.is_stackable && !adena.is_equipable());
    assert_eq!((adena.attack_radius, adena.mp_consume), (40, 0));
    assert_eq!(data.soulshot_count(ADENA_ID), 0);
    assert!(adena.immediate_effect && !adena.ex_immediate_effect);
    assert_eq!(adena.default_action, ActionType::SkillReduce);
    assert_eq!(adena.etc_item_type, EtcItemType::Arrow);
}

/// Round 12: `handler` is an `EtcItem` field in Java (`EtcItem._handler`,
/// `ItemHandler.getHandler(EtcItem)`), so an armor that declares one has none.
#[test]
fn only_an_etc_item_takes_its_handler() {
    let data = parse_items(
        r#"<item id="1" type="Armor"><set name="handler" val="ItemSkills" /></item>
        <item id="2" type="EtcItem"><set name="handler" val="ItemSkills" /></item>
        <item id="3" type="EtcItem"><set name="handler" val="Unheard" /></item>"#,
    );
    let handler = |id| data.get(id).unwrap().handler;
    assert_eq!(handler(1), ItemHandler::None);
    assert_eq!(handler(2), ItemHandler::ItemSkills);
    assert_eq!(handler(3), ItemHandler::None);
}

/// A capsule line needs its four numbers; its chance is kept in thousandths
/// of a percent, and its enchant range is 0 by default.
#[test]
fn parses_extractable_pack_handler_and_capsules() {
    let data = parse_items(
        r#"<item id="1" type="EtcItem">
            <set name="handler" val="ExtractableItems" />
            <set name="extractableCountMin" val="1" />
            <set name="extractableCountMax" val="2" />
            <capsuled_items>
                <item id="10" min="1" max="3" chance="0.5" />
                <item id="11" min="1" max="1" chance="100" minEnchant="7" maxEnchant="9" />
                <item id="12" min="1" max="1" />
            </capsuled_items>
        </item>"#,
    );
    let pack = data.get(1).unwrap();
    assert_eq!(pack.handler, ItemHandler::ExtractableItems);
    assert_eq!(
        (pack.extractable_count_min, pack.extractable_count_max),
        (1, 2)
    );
    let capsules: Vec<_> = pack
        .capsuled_items
        .iter()
        .map(|c| (c.item_id, c.min, c.max, c.chance))
        .collect();
    assert_eq!(capsules, [(10, 1, 3, 500), (11, 1, 1, 100_000)]);
    let enchants: Vec<_> = pack
        .capsuled_items
        .iter()
        .map(|c| (c.min_enchant, c.max_enchant))
        .collect();
    assert_eq!(enchants, [(0, 0), (7, 9)]);
    assert!(data.get(10).is_none(), "a capsule is no item of its own");
}

/// The transfer flags are all on unless the item says otherwise.
#[test]
fn parses_bound_item_trade_flags() {
    let data = parse_items(
        r#"<item id="1" type="EtcItem">
            <set name="is_dropable" val="false" />
            <set name="is_tradable" val="false" />
            <set name="is_sellable" val="false" />
            <set name="time" val="60" />
        </item>
        <item id="2" type="EtcItem"></item>
        <item id="3" type="EtcItem">
            <set name="is_questitem" val="true" />
            <set name="is_depositable" val="true" />
        </item>"#,
    );
    let bound = data.get(1).unwrap();
    assert!(!bound.is_dropable() && !bound.is_tradable() && !bound.is_sellable);
    assert!(bound.is_time_limited());
    assert!(bound.is_depositable(true), "a private warehouse takes it");
    assert!(!bound.is_depositable(false), "the clan warehouse does not");
    assert!(bound.is_destroyable(), "it can still be deleted");

    let plain = data.get(2).unwrap();
    assert!(plain.is_dropable() && plain.is_tradable() && plain.is_sellable);
    assert!(plain.is_destroyable() && plain.is_depositable(false));
    assert!(!plain.is_time_limited());

    // Java keeps a quest item out of every warehouse, whatever its tag.
    let quest = data.get(3).unwrap();
    assert_eq!(quest.type2, TYPE2_QUEST);
    assert!(!quest.is_depositable(true));
}

#[test]
fn parses_item_icons_with_fallback() {
    let data = parse_items(
        r#"<item id="1" type="EtcItem"><set name="icon" val="icon.coin" /></item>
        <item id="2" type="EtcItem"></item>"#,
    );
    assert_eq!(data.icon(1), "icon.coin");
    // Java's default, for an item without one and for no item at all.
    assert_eq!(data.icon(2), "icon.etc_question_mark_i00");
    assert_eq!(data.icon(-1), "icon.etc_question_mark_i00");
}

/// The four `<stat>`s that are no [`Stat`] have fields of their own, an
/// element's goes to the template's attributes, and an unknown one is dropped.
#[test]
fn parses_weapon_and_armor_stats() {
    use crate::model::stats::Element;
    let data = parse_items(
        r#"<item id="1" type="Weapon"><stats>
            <stat type="pAtk">8</stat>
            <stat type="critRate"> 4.5 </stat>
            <stat type="pAtkRange">40</stat>
            <stat type="randomDamage">10</stat>
            <stat type="firePower">20</stat>
            <stat type="unheardOf">1</stat>
        </stats></item>
        <item id="2" type="Armor"><stats>
            <stat type="sDef">128</stat>
            <stat type="rShld">20</stat>
            <stat type="rEvas">-8</stat>
        </stats></item>
        <item id="3" type="EtcItem"></item>"#,
    );
    let sword = data.item_stats(1).unwrap();
    assert_eq!(
        sword.bonuses,
        [(Stat::PhysicalAttack, 8.0), (Stat::CriticalRate, 4.5)]
    );
    assert_eq!((sword.atk_range, sword.random_damage), (Some(40), Some(10)));
    let mut fire = crate::model::attributes::ItemAttributes::default();
    fire.set(Element::Fire, 20);
    assert_eq!(data.get(1).unwrap().attributes, fire);

    let shield = data.item_stats(2).unwrap();
    assert_eq!(
        (shield.shield_def, shield.shield_rate),
        (Some(128), Some(20))
    );
    assert_eq!(shield.bonuses, [(Stat::EvasionRate, -8.0)]);
    assert_eq!(shield.atk_range, None);
    assert!(data.item_stats(3).is_none(), "no <stats>, no entry");
}

/// `Armor.set`: a left-hand armor with no `armor_type` is a SHIELD, and
/// jewellery is TYPE2_ACCESSORY by the whole body-part value.
#[test]
fn shields_and_jewellery_take_java_armor_types() {
    let data = parse_items(
        r#"<item id="1" type="Armor"><set name="bodypart" val="lhand" /></item>
        <item id="2" type="Armor">
            <set name="bodypart" val="lhand" /><set name="armor_type" val="SIGIL" />
        </item>
        <item id="3" type="Armor"><set name="bodypart" val="rear;lear" /></item>
        <item id="4" type="Armor"><set name="bodypart" val="chest" /></item>
        <item id="5" type="Weapon"><set name="bodypart" val="lhand" /></item>"#,
    );
    for (id, armor_type, type1, type2) in [
        (1, ArmorType::Shield, TYPE1_SHIELD_ARMOR, TYPE2_SHIELD_ARMOR),
        (2, ArmorType::Sigil, TYPE1_SHIELD_ARMOR, TYPE2_SHIELD_ARMOR),
        (
            3,
            ArmorType::None,
            TYPE1_WEAPON_RING_EARRING_NECKLACE,
            TYPE2_ACCESSORY,
        ),
        (4, ArmorType::None, TYPE1_SHIELD_ARMOR, TYPE2_SHIELD_ARMOR),
        (
            5,
            ArmorType::None,
            TYPE1_WEAPON_RING_EARRING_NECKLACE,
            TYPE2_WEAPON,
        ),
    ] {
        let item = data.get(id).unwrap();
        assert_eq!(data.armor_type(id), armor_type, "item {id}");
        assert_eq!((item.type1, item.type2), (type1, type2), "item {id}");
    }
    assert_eq!(data.get(3).unwrap().body_part, SLOT_LR_EAR);
}

/// `Weapon.set`: `reduced_mp_consume` and `reduced_soulshot` are both
/// "chance,count"; a ranged weapon with no `reuse_delay` gets 1500 ms.
#[test]
fn weapon_pairs_and_ranged_reuse_follow_weapon_set() {
    let data = parse_items(
        r#"<item id="1" type="Weapon">
            <set name="weapon_type" val="BOW" />
            <set name="reduced_mp_consume" val="42,1" />
            <set name="reduced_soulshot" val="19,2" />
            <set name="reuse_delay" val="820" />
        </item>
        <item id="2" type="Weapon">
            <set name="weapon_type" val="CROSSBOW" />
            <set name="reduced_soulshot" val="19" />
        </item>
        <item id="3" type="Weapon"><set name="weapon_type" val="SWORD" /></item>"#,
    );
    let bow = data.get(1).unwrap();
    assert_eq!(
        (bow.reduced_mp_consume_chance, bow.reduced_mp_consume),
        (42, 1)
    );
    assert_eq!((bow.reduced_soulshot_chance, bow.reduced_soulshot), (19, 2));
    assert_eq!(bow.reuse_delay, 820, "a declared delay is kept");
    let crossbow = data.get(2).unwrap();
    assert_eq!(crossbow.reuse_delay, 1500, "undeclared ranged reuse");
    assert_eq!(
        (crossbow.reduced_soulshot_chance, crossbow.reduced_soulshot),
        (0, 0),
        "a lone number is no pair"
    );
    assert_eq!(data.get(3).unwrap().reuse_delay, 0, "melee stays 0");
}

/// `isAttackWeapon` (default true), `useWeaponSkillsOnly` and
/// `auto_destroy_time` (seconds × 1000).
#[test]
fn weapon_use_flags_and_auto_destroy_time() {
    let data = parse_items(
        r#"<item id="1" type="Weapon"></item>
        <item id="2" type="Weapon">
            <set name="isAttackWeapon" val="false" />
            <set name="useWeaponSkillsOnly" val="true" />
        </item>
        <item id="3" type="EtcItem">
            <set name="isAttackWeapon" val="false" />
            <set name="auto_destroy_time" val="10" />
        </item>"#,
    );
    assert!(data.is_attack_weapon(1) && !data.uses_weapon_skills_only(1));
    assert!(!data.is_attack_weapon(2) && data.uses_weapon_skills_only(2));
    assert!(data.is_attack_weapon(3), "a weapon's key");
    assert_eq!(data.auto_destroy_ms(3), Some(10_000));
    assert_eq!(data.auto_destroy_ms(1), None);
}

/// Each `<conditions>` is a block of its own with its own message; it and a
/// `<not>` hold one condition, `<and>` and `<or>` any number.
#[test]
fn nesting_and_messages_of_conditions_survive_the_parse() {
    let data = parse_items(
        r#"<item id="1" type="Armor">
            <conditions msgId="113" addName="1">
                <and>
                    <player races="HUMAN,ELF" />
                    <not><player clanHall="-1" /></not>
                    <or><player sex="1" /><player level="40" /></or>
                </and>
            </conditions>
            <conditions msg="Not you."><target levelRange="21;85" /></conditions>
        </item>
        <item id="2" type="Armor">
            <conditions><player sex="1" /><player level="40" /></conditions>
        </item>
        <item id="3" type="Armor">
            <conditions msgId="113"><player unheardOf="1" /></conditions>
        </item>"#,
    );
    assert_eq!(
        data.get(1).unwrap().pre_conditions,
        [
            ItemCondition {
                node: Cond::And(vec![
                    Cond::Race(vec![Race::Human, Race::Elf]),
                    Cond::Not(Box::new(Cond::HasClanHall(vec![-1]))),
                    Cond::Or(vec![Cond::Sex(1), Cond::Level(40)]),
                ]),
                message: CondMessage::Sm {
                    id: 113,
                    add_name: true
                },
            },
            ItemCondition {
                node: Cond::TargetLevelRange(21, 85),
                message: CondMessage::Text("Not you.".into()),
            },
        ]
    );
    // Java's `getFirstChild()`: a second child of the block is not read.
    assert_eq!(
        data.get(2).unwrap().pre_conditions,
        [ItemCondition {
            node: Cond::Sex(1),
            message: CondMessage::Silent,
        }]
    );
    assert!(data.get(3).unwrap().pre_conditions.is_empty());
}

mod for_test_is_faithful {
    use super::*;

    /// Every field the fixture reduction dropped, asserted against what
    /// `for_test()` actually produces. If this drifts, the reduced fixtures
    /// silently change meaning.
    #[test]
    fn dropped_fields_match_the_base() {
        let t = ItemTemplate::for_test();
        assert_eq!(t.trade_flags, TradeFlags::default());
        assert_eq!(t.time, -1);
        assert_eq!(t.duration, -1);
        assert!(!t.immediate_effect);
        assert!(!t.ex_immediate_effect);
        assert_eq!(t.default_action, ActionType::None);
        assert_eq!(t.weight, 0);
        assert!(!t.is_infinite);
        assert_eq!(t.type1, 0);
        assert_eq!(t.type2, 0);
        assert!(t.is_sellable);
        assert!(!t.is_freightable);
        assert_eq!(t.price, 0);
        assert_eq!(t.handler, ItemHandler::None);
        assert_eq!(t.crystal_type, CrystalType::None);
        assert_eq!(t.crystal_count, 0);
        assert_eq!(t.attack_radius, 40);
        assert_eq!(t.attack_angle, 0);
        assert_eq!(t.mp_consume, 0);
        assert_eq!(t.reduced_mp_consume, 0);
        assert_eq!(t.reduced_mp_consume_chance, 0);
        assert!(t.capsuled_items.is_empty());
        assert_eq!(t.extractable_count_min, 0);
        assert_eq!(t.extractable_count_max, 0);
        assert!(t.item_skills.is_empty());
        assert_eq!(t.etc_item_type, EtcItemType::Other);
        assert!(!t.enchant_enabled);
        assert_eq!(t.enchant_limit, 0);
        assert!(!t.is_magic_weapon);
    }
}
