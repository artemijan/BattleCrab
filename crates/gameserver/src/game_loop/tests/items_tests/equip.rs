use super::*;
use data::enums::InventorySlot;
use data::item_data::kinds::{CrystalType, ItemKind, WeaponType};
use data::item_data::template::{ItemStats, ItemTemplate};
use data::item_data::{
    SLOT_AGATHION, SLOT_CHEST, SLOT_L_EAR, SLOT_LR_HAND, SLOT_NECK, SLOT_R_EAR, SLOT_R_HAND,
};
use data::model::components::stats::StatModifiers;
use data::model::inventory::PaperdollSlot;
use data::model::stats::Stat;

const PLAYER: i32 = 3001;

fn caster_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    with_caster(cast_test_world().0, PLAYER)
}

fn carry(world: &mut World, object_id: i32, template: ItemTemplate, bonuses: &[(Stat, f64)]) {
    let item_id = template.item_id;
    world.data.item_data.insert_for_test(template);
    world.data.item_data.set_item_stats_for_test(
        item_id,
        ItemStats {
            bonuses: bonuses.to_vec(),
            ..Default::default()
        },
    );
    give_item(world, PLAYER, object_id, item_id, 1);
}

fn painted(packets: &[Vec<u8>], slot: InventorySlot) -> (i32, i32) {
    let pkt = packets
        .iter()
        .rev()
        .find(|p| is_ex(p, 0x156))
        .expect("ExUserInfoEquipSlot not sent");
    let int = |at: usize| i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
    let mut offset = 14usize;
    for each in InventorySlot::VALUES {
        if each == slot {
            return (int(offset + 2), int(offset + 6));
        }
        offset += u16::from_le_bytes([pkt[offset], pkt[offset + 1]]) as usize;
    }
    panic!("no block of that slot in ExUserInfoEquipSlot");
}

#[test]
fn equip_click_during_cast_is_deferred_to_cast_end() {
    use data::model::components::combat::PendingEquip;

    let (mut world, mut rx) = caster_world();
    carry(
        &mut world,
        9001,
        gear(2, ItemKind::Weapon, SLOT_R_HAND),
        &[],
    );

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(91, false));
    drain(&mut rx);
    use_item(&mut world, 9001);
    assert!(
        rx.try_recv().is_err(),
        "no packet at click time (Java sends none)"
    );
    assert_eq!(world.comp::<PendingEquip>(PLAYER).item_object_id, 9001);
    assert!(
        world.bag(PLAYER).paperdoll_slot_of(9001).is_none(),
        "not equipped mid-cast"
    );

    advance_ticks(&mut world, 101);
    assert!(
        !world.objects.has_component::<PendingEquip>(&PLAYER),
        "queue consumed"
    );
    assert!(
        world.bag(PLAYER).paperdoll_slot_of(9001).is_some(),
        "sword equipped at cast end"
    );
    assert!(
        !drain(&mut rx).is_empty(),
        "InventoryUpdate/UserInfo sent with the deferred equip"
    );
}

#[test]
fn equip_swap_resends_ex_user_info_equip_slot_with_correct_slots() {
    let (mut world, mut rx) = caster_world();
    for (object_id, item_id) in [(9001, 501), (9002, 502)] {
        let earring = gear(item_id, ItemKind::Armor, SLOT_L_EAR | SLOT_R_EAR);
        carry(&mut world, object_id, earring, &[]);
    }
    let mut click = |world: &mut World, object_id: i32| {
        use_item(world, object_id);
        let packets = drain(&mut rx);
        (
            painted(&packets, InventorySlot::REar),
            painted(&packets, InventorySlot::LEar),
        )
    };

    let (right, left) = click(&mut world, 9001);
    assert_eq!((right.0, left), (0, (9001, 501)), "the first lands in LEar");

    assert_eq!(
        click(&mut world, 9002),
        ((9002, 502), (9001, 501)),
        "second earring lands in REar, first stays put"
    );

    let (right, left) = click(&mut world, 9001);
    assert_eq!(
        (right, left.0),
        ((9002, 502), 0),
        "LEar cleared, REar untouched"
    );
    assert!(
        world.bag(PLAYER).paperdoll_slot_of(9001).is_none(),
        "first earring actually unequipped"
    );
}

#[test]
fn destroying_an_equipped_quest_item_repaints_the_paperdoll() {
    const SWORD: i32 = 3029;
    const SWORD_OID: i32 = 9101;

    let (mut world, mut rx) = caster_world();
    carry(
        &mut world,
        SWORD_OID,
        gear(SWORD, ItemKind::Weapon, SLOT_R_HAND),
        &[],
    );

    use_item(&mut world, SWORD_OID);
    let on = painted(&drain(&mut rx), InventorySlot::RHand);
    assert_eq!(on.0, SWORD_OID, "sword equipped in RHand");

    let taken = inventory::take_items(&mut world, 1, PLAYER, SWORD, -1);
    assert!(taken, "the sword was destroyed");

    let off = painted(&drain(&mut rx), InventorySlot::RHand);
    assert_eq!(
        off.0, 0,
        "destroying the worn sword must clear the client's RHand slot"
    );
    assert!(
        world.bag(PLAYER).paperdoll_slot_of(SWORD_OID).is_none(),
        "off the paperdoll"
    );
    assert_eq!(item_count(&world, PLAYER, SWORD), 0, "and out of the bag");
}

#[test]
fn worn_gear_moves_the_stats_it_adds_to() {
    const WEAPON: i32 = 9001;
    const CHEST: i32 = 9002;
    const NECKLACE: i32 = 9003;
    let (mut world, _rx) = caster_world();
    for (object_id, template, bonuses) in [
        (
            WEAPON,
            gear(500, ItemKind::Weapon, SLOT_R_HAND),
            vec![(Stat::PhysicalAttack, 500.0)],
        ),
        (
            CHEST,
            gear(510, ItemKind::Armor, SLOT_CHEST),
            vec![(Stat::PhysicalDefence, 30.0)],
        ),
        (
            NECKLACE,
            gear(520, ItemKind::Armor, SLOT_NECK),
            vec![(Stat::MaxMp, 100.0), (Stat::MaxHp, 70.0)],
        ),
    ] {
        carry(&mut world, object_id, template, &bonuses);
    }
    let naked = pcs(&world, PLAYER);
    let (max_hp, max_mana) = (world.vitals(PLAYER).max_hp, world.vitals(PLAYER).max_mp);

    use_item(&mut world, WEAPON);
    let armed = pcs(&world, PLAYER);
    assert!(armed.p_atk > naked.p_atk, "a weapon raises P.Atk");

    use_item(&mut world, CHEST);
    let clad = pcs(&world, PLAYER);
    assert!(clad.p_def > naked.p_def, "armour raises P.Def");
    assert_eq!(clad.p_atk, armed.p_atk, "and leaves P.Atk alone");

    use_item(&mut world, WEAPON);
    assert_eq!(
        pcs(&world, PLAYER).p_atk,
        naked.p_atk,
        "taking the weapon off restores the naked P.Atk"
    );

    use_item(&mut world, NECKLACE);
    let v = world.vitals_mut(PLAYER);
    assert_eq!(v.max_mp, max_mana + 100, "Max MP by exactly the flat bonus");
    assert_eq!(v.max_hp, max_hp + 70, "and Max HP");
    v.cur_mp = f64::from(v.max_mp);
    v.cur_hp = f64::from(v.max_hp);

    use_item(&mut world, NECKLACE);
    let v = world.vitals(PLAYER);
    assert_eq!((v.max_hp, v.max_mp), (max_hp, max_mana), "taken off");
    assert!(
        v.cur_mp <= f64::from(v.max_mp) && v.cur_hp <= f64::from(v.max_hp),
        "the current ones are held to the lowered maxima"
    );
}

#[test]
fn evasion_may_go_negative_but_never_past_the_ceiling() {
    let (mut world, _rx) = caster_world();

    let base_evasion = pcs(&world, PLAYER).evasion;
    let base_magic_evasion = pcs(&world, PLAYER).magic_evasion;
    assert!(base_evasion > 0, "the fixture starts with some evasion");

    let set_mods = |world: &mut World, evasion: f64, magic: f64| {
        let mut mods = world
            .objects
            .get_component::<StatModifiers>(&PLAYER)
            .cloned()
            .unwrap_or_default();
        mods.add.insert(Stat::EvasionRate, evasion);
        mods.add.insert(Stat::MagicEvasionRate, magic);
        world.objects.add_components(&PLAYER, mods);
        crate::game_loop::helpers::recalculate_player_stats(world, PLAYER);
    };

    // ±1 because the stored base is truncated to an integer while the finalizer
    // works in `f64`.
    set_mods(&mut world, -f64::from(base_evasion) - 40.0, 0.0);
    let sunk = pcs(&world, PLAYER).evasion;
    assert!(
        (-41..=-39).contains(&sunk),
        "no floor — Java's minValue is NEGATIVE_INFINITY, got {sunk}"
    );

    set_mods(&mut world, 10_000.0, 10_000.0);
    assert_eq!(
        pcs(&world, PLAYER).evasion,
        250,
        "the physical ceiling holds"
    );
    assert_eq!(
        pcs(&world, PLAYER).magic_evasion,
        250,
        "and the magic one runs through the same `validateValue`"
    );

    set_mods(&mut world, 0.0, 0.0);
    assert_eq!(pcs(&world, PLAYER).evasion, base_evasion);
    assert_eq!(pcs(&world, PLAYER).magic_evasion, base_magic_evasion);
}

/// S-grade two-handed sword: P.Atk gains 6n + 12·max(0, n − 3), P.Def n +
/// 3·max(0, n − 3); applied before STR and level mod, so assert ratios.
#[test]
fn enchanting_gear_raises_attack_and_defence() {
    const SWORD: i32 = 530;
    const ARMOUR: i32 = 531;
    const SWORD_OID: i32 = 9101;
    const ARMOUR_OID: i32 = 9102;
    const WEAPON_P_ATK: f64 = 500.0;
    const ARMOUR_P_DEF: f64 = 300.0;

    let (mut world, _rx) = caster_world();
    let s_grade = |item_id: i32, kind: ItemKind, body_part: i64| ItemTemplate {
        crystal_type: CrystalType::S,
        enchant_enabled: true,
        ..gear(item_id, kind, body_part)
    };
    carry(
        &mut world,
        SWORD_OID,
        s_grade(SWORD, ItemKind::Weapon, SLOT_LR_HAND),
        &[(Stat::PhysicalAttack, WEAPON_P_ATK)],
    );
    world
        .data
        .item_data
        .set_weapon_type_for_test(SWORD, WeaponType::Sword);
    carry(
        &mut world,
        ARMOUR_OID,
        s_grade(ARMOUR, ItemKind::Armor, SLOT_CHEST),
        &[(Stat::PhysicalDefence, ARMOUR_P_DEF)],
    );
    use_item(&mut world, SWORD_OID);
    use_item(&mut world, ARMOUR_OID);

    let plain_p_atk = pcs(&world, PLAYER).p_atk;
    let plain_p_def = pcs(&world, PLAYER).p_def;
    assert!(plain_p_atk > 0.0 && plain_p_def > 0.0, "the gear is on");

    let enchant_to = |world: &mut World, level: i32| {
        for oid in [SWORD_OID, ARMOUR_OID] {
            world.bag_mut(PLAYER).set_item_enchant(oid, level);
        }
        crate::game_loop::helpers::recalculate_player_stats(world, PLAYER);
    };

    enchant_to(&mut world, 3);
    let p_atk_3 = pcs(&world, PLAYER).p_atk;
    assert!(
        ((p_atk_3 / plain_p_atk) - (WEAPON_P_ATK + 18.0) / WEAPON_P_ATK).abs() < 1e-9,
        "+3 S-grade two-hander adds 6·3 = 18 P.Atk (ratio {})",
        p_atk_3 / plain_p_atk
    );
    assert!(
        ((pcs(&world, PLAYER).p_def / plain_p_def) - (ARMOUR_P_DEF + 3.0) / ARMOUR_P_DEF).abs()
            < 1e-9,
        "+3 armour adds a flat 3 P.Def"
    );

    enchant_to(&mut world, 6);
    assert!(
        ((pcs(&world, PLAYER).p_atk / plain_p_atk) - (WEAPON_P_ATK + 72.0) / WEAPON_P_ATK).abs()
            < 1e-9,
        "past +3 each level pays triple — 6·6 + 12·3 = 72"
    );
    assert!(
        ((pcs(&world, PLAYER).p_def / plain_p_def) - (ARMOUR_P_DEF + 15.0) / ARMOUR_P_DEF).abs()
            < 1e-9,
        "and the defence curve steps the same way — 6 + 3·3 = 15"
    );

    assert!(
        (pcs(&world, PLAYER).shots_bonus() - 1.042).abs() < 1e-12,
        "a +6 weapon lifts the shots bonus by 4.2 %, got {}",
        pcs(&world, PLAYER).shots_bonus()
    );

    enchant_to(&mut world, 0);
    assert!((pcs(&world, PLAYER).p_atk - plain_p_atk).abs() < 1e-9);
    assert!((pcs(&world, PLAYER).p_def - plain_p_def).abs() < 1e-9);
    assert_eq!(pcs(&world, PLAYER).shots_bonus(), 1.0);
}

/// The physical attack range is 40 even bare-handed, because the class's fists
/// count as a weapon.
#[test]
fn the_user_info_stats_block_reports_the_fist_range_bare_handed() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 8300, 0, 0, 0);

    let packet = |world: &World| -> Vec<u8> {
        let view = model::PlayerView::of(&world.objects, 8300).unwrap();
        network::user_info::user_info(&view, &world.data, &world.cfg.character, 0)
    };
    let has = |pkt: &[u8], range: u8| pkt.windows(4).any(|w| w == [56, 0, range, 0]);

    let unarmed = packet(&world);
    assert!(has(&unarmed, 40), "bare hands report the fists' 40");
    assert!(!has(&unarmed, 20), "never the 20 of a null weapon");

    let weapon = item_row(8_300_001, 1, 1, model::inventory::PaperdollSlot::RHand);
    world
        .objects
        .add_components(&8300, Inventory::from_rows(&[weapon]));
    assert!(
        has(&packet(&world), 40),
        "the armed attack range reaches the client"
    );
}

#[test]
fn enchanted_armour_adds_max_hp_and_jewellery_does_not() {
    const BONUSES: &str = r#"<list>
        <enchantHP grade="A">
            <bonus>1</bonus><bonus>2</bonus><bonus>3</bonus><bonus>21</bonus><bonus>50</bonus>
        </enchantHP>
        <enchantHP grade="B">
            <bonus>7</bonus><bonus>7</bonus><bonus>7</bonus><bonus>7</bonus><bonus>7</bonus>
        </enchantHP>
    </list>"#;
    let (mut world, _rx) = caster_world();
    world.data.enchant_hp_bonus = data::dist::with_datapack_files(
        &[("data/stats/enchantHPBonus.xml", BONUSES)],
        data::EnchantHpBonusData::load_from,
    )
    .into();

    for (object_id, body_part, at_4, at_5) in [(9001, SLOT_CHEST, 21, 50), (9002, SLOT_NECK, 0, 0)]
    {
        let piece = ItemTemplate {
            crystal_type: CrystalType::A,
            ..gear(object_id - 8000, ItemKind::Armor, body_part)
        };
        carry(&mut world, object_id, piece, &[]);
        use_item(&mut world, object_id);
        let mut max_hp_at = |enchant: i32| {
            world.bag_mut(PLAYER).set_item_enchant(object_id, enchant);
            crate::game_loop::helpers::recalculate_player_stats_and_vitals(&mut world, PLAYER);
            world.vitals(PLAYER).max_hp
        };
        let plain = max_hp_at(0);
        assert_eq!(max_hp_at(4) - plain, at_4, "slot {body_part:#x} at +4");
        assert_eq!(max_hp_at(5) - plain, at_5, "slot {body_part:#x} at +5");
        use_item(&mut world, object_id);
    }
}

fn carry_charm(world: &mut World, object_id: i32, item_id: i32) {
    let charm = ItemTemplate {
        type2: data::item_data::TYPE2_ACCESSORY,
        ..gear(item_id, ItemKind::Armor, SLOT_AGATHION)
    };
    carry(world, object_id, charm, &[]);
}

/// Opens the slots by hand, because the rebuild a charm's passives cause drops
/// the modifier again.
fn open_two_agathion_slots(world: &mut World) {
    world
        .comp_mut::<StatModifiers>(PLAYER)
        .add
        .insert(Stat::AgathionSlots, 2.0);
}

#[test]
fn agathions_need_an_open_slot_and_unequip_by_their_first() {
    const CHARMS: [i32; 2] = [9001, 9002];
    let (mut world, _rx) = caster_world();
    world.player_mut(PLAYER).entered_world = true;
    for oid in CHARMS {
        carry_charm(&mut world, oid, oid + 41_000);
    }
    let worn = |world: &World| {
        [PaperdollSlot::Agathion1, PaperdollSlot::Agathion2]
            .map(|slot| world.bag(PLAYER).paperdoll_object_id(slot))
    };

    items::use_equipable_item(&mut world, 1, PLAYER, CHARMS[0]);
    assert_eq!(worn(&world), [0, 0], "no slot is open");

    open_two_agathion_slots(&mut world);
    for oid in CHARMS {
        items::use_equipable_item(&mut world, 1, PLAYER, oid);
    }
    assert_eq!(worn(&world), CHARMS);

    let second = int_body(PaperdollSlot::Agathion2 as i32);
    items::handle_request_un_equip_item(&mut world, 1, &second);
    assert_eq!(worn(&world), [0, CHARMS[1]]);
}

#[test]
fn agathion_charms_grant_main_skills_from_the_first_slot_only() {
    use data::model::components::skills::OptionSkills;

    const FIRST: i32 = 50001;
    const SECOND: i32 = 50002;
    const CHARMS: &str = r#"<list>
        <agathion id="50001" enchant="0" mainSkill="701,1" subSkill="702,1" />
        <agathion id="50001" enchant="4" mainSkill="701,2" subSkill="702,5" />
        <agathion id="50002" enchant="0" mainSkill="703,1" subSkill="704,1" />
    </list>"#;
    let (mut world, _rx) = caster_world();
    let (first, second) = (9001, 9002);
    carry_charm(&mut world, first, FIRST);
    carry_charm(&mut world, second, SECOND);
    for (id, level) in [(701, 1), (701, 2), (702, 1), (702, 5), (703, 1), (704, 1)] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level,
            operate_type: OperateType::Active,
            ..Default::default()
        });
    }
    world.data.agathions =
        data::dist::with_datapack_files(&[("data/AgathionData.xml", CHARMS)], |root| {
            data::AgathionData::load_from(root, &world.data.item_data, &world.data.skill_data)
        })
        .into();
    world.player_mut(PLAYER).entered_world = true;
    let granted = |world: &World| {
        let mut v: Vec<(i32, i32)> = world
            .comp::<OptionSkills>(PLAYER)
            .0
            .iter()
            .map(|(&id, &level)| (id, level))
            .collect();
        v.sort_unstable();
        v
    };

    for oid in [first, second] {
        open_two_agathion_slots(&mut world);
        items::use_equipable_item(&mut world, 1, PLAYER, oid);
    }
    assert_eq!(granted(&world), vec![(701, 1), (702, 1), (704, 1)]);

    world.bag_mut(PLAYER).set_item_enchant(first, 4);
    crate::game_loop::items::agathion::on_enchant_change(&mut world, PLAYER, first, 0);
    assert_eq!(granted(&world), vec![(701, 2), (702, 5), (704, 1)]);

    items::use_equipable_item(&mut world, 1, PLAYER, first);
    assert_eq!(granted(&world), vec![(704, 1)], "the charm came off");
}

#[test]
fn a_non_hero_s_hero_item_is_unworn_at_login() {
    let (mut world, _rx) = caster_world();
    for item_id in [6611, 2] {
        world
            .data
            .item_data
            .insert_for_test(gear(item_id, ItemKind::Weapon, SLOT_R_HAND));
    }
    assert!(world.data.item_data.get(6611).unwrap().is_hero_item());
    let locations_after_restore = |world: &World| -> Vec<String> {
        let mut chr = dummy_char(PLAYER, "P");
        chr.items = vec![
            paperdoll_row(0x3000_0002, 6611, 5),
            paperdoll_row(0x3000_0003, 2, 7),
        ];
        crate::game_loop::items::unwear_hero_items_at_restore(world, &mut chr);
        chr.items.into_iter().map(|row| row.loc).collect()
    };
    assert_eq!(locations_after_restore(&world), ["INVENTORY", "PAPERDOLL"]);

    world.olympiad.heroes.push((PLAYER, 88));
    world.olympiad.claimed_heroes.insert(PLAYER);
    assert_eq!(locations_after_restore(&world), ["PAPERDOLL", "PAPERDOLL"]);
}

#[test]
fn etc_weapons_keep_their_type() {
    assert_eq!("ETC".parse(), Ok(WeaponType::Etc));
}
