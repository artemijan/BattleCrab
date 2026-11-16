//! Equipping: swapping gear and repainting the paperdoll, and what a piece
//! and its enchant do to combat stats, max HP/MP and attack range.

use super::*;

/// Equipping gear during a cast is deferred to cast end (Java `UseItem`'s
/// `setNextAction(NextAction(EVT_FINISH_CASTING, …))`), silently — no packet
/// at click time, the equip lands when the cast stops.
#[test]
fn equip_click_during_cast_is_deferred_to_cast_end() {
    use crate::model::components::combat::QueuedAction;
    use crate::model::inventory::Inventory;

    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            allow_self_resurrection: false,
            attributes: Default::default(),
            additional_name: String::new(),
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
            item_id: 2,
            name: "Test Sword".into(),
            kind: crate::data::item_data::kinds::ItemKind::Weapon,
            body_part: crate::data::item_data::SLOT_R_HAND,
            weight: 0,
            is_stackable: false,
            is_infinite: false,
            type1: 0,
            type2: 0,
            is_quest_item: false,
            is_sellable: true,
            is_freightable: false,
            price: 0,
            handler: crate::data::item_data::kinds::ItemHandler::None,
            crystal_type: crate::data::item_data::kinds::CrystalType::None,
            blessed: false,
            immortality_weapon: false,
            crystal_count: 0,
            attack_radius: 40,
            attack_angle: 0,
            mp_consume: 0,
            reduced_mp_consume: 0,
            reduced_mp_consume_chance: 0,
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
        });
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, 9001, 2, 1);
    }

    // Slow self-cast, then the equip click mid-cast: swallowed silently.
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(91, false));
    drain(&mut a_rx);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert!(
        a_rx.try_recv().is_err(),
        "no packet at click time (Java sends none)"
    );
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&3001),
        Some(QueuedAction::UseItem {
            item_object_id: 9001
        })
    ));
    {
        let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
        assert!(
            inv.paperdoll_slot_of(9001).is_none(),
            "not equipped mid-cast"
        );
    }

    // Cast ends (hit 9500 + finish 500 ms): the equip fires.
    advance_ticks(&mut world, 101);
    assert!(
        !world.objects.has_component::<QueuedAction>(&3001),
        "queue consumed"
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert!(
        inv.paperdoll_slot_of(9001).is_some(),
        "sword equipped at cast end"
    );
    let packets = drain(&mut a_rx);
    assert!(
        !packets.is_empty(),
        "InventoryUpdate/UserInfo sent with the deferred equip"
    );
}

/// End-to-end guard for the ring/earring paperdoll bug: equipping, then
/// swapping, a dual-slot item (earring) must resend `ExUserInfoEquipSlot`
/// (Ex 0x159) — the packet that actually paints the client's own paperdoll —
/// with the correct REar/LEar object ids on *every* click, not just at
/// enter-world.
#[test]
fn equip_swap_resends_ex_user_info_equip_slot_with_correct_slots() {
    use crate::enums::InventorySlot;
    use crate::model::inventory::Inventory;

    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    for id in [501, 502] {
        world
            .data
            .item_data
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                allow_self_resurrection: false,
                attributes: Default::default(),
                additional_name: String::new(),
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
                item_id: id,
                name: format!("earring{id}"),
                kind: crate::data::item_data::kinds::ItemKind::Armor,
                body_part: crate::data::item_data::SLOT_L_EAR | crate::data::item_data::SLOT_R_EAR,
                weight: 0,
                is_stackable: false,
                is_infinite: false,
                type1: 0,
                type2: 0,
                is_quest_item: false,
                is_sellable: true,
                is_freightable: false,
                price: 0,
                handler: crate::data::item_data::kinds::ItemHandler::None,
                crystal_type: crate::data::item_data::kinds::CrystalType::None,
                blessed: false,
                immortality_weapon: false,
                crystal_count: 0,
                attack_radius: 40,
                attack_angle: 0,
                mp_consume: 0,
                reduced_mp_consume: 0,
                reduced_mp_consume_chance: 0,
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
            });
    }
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, 9001, 501, 1);
        inv.add_item(&data.item_data, 9002, 502, 1);
    }

    // Extract (object_id, item_id) for a given InventorySlot from the most
    // recent ExUserInfoEquipSlot packet in `packets`, panicking if absent.
    fn ear_slots(packets: &[Vec<u8>]) -> (i32, i32, i32, i32) {
        let pkt = packets
            .iter()
            .rev()
            .find(|p| is_ex(p, 0x159))
            .expect("ExUserInfoEquipSlot not sent");
        let mut offset = 17usize;
        let (mut rear, mut lear) = ((0, 0), (0, 0));
        for slot in InventorySlot::VALUES {
            let block_len = u16::from_le_bytes([pkt[offset], pkt[offset + 1]]) as usize;
            let obj_id = i32::from_le_bytes(pkt[offset + 2..offset + 6].try_into().unwrap());
            let item_id = i32::from_le_bytes(pkt[offset + 6..offset + 10].try_into().unwrap());
            match slot {
                InventorySlot::REar => rear = (obj_id, item_id),
                InventorySlot::LEar => lear = (obj_id, item_id),
                _ => {}
            }
            offset += block_len;
        }
        (rear.0, rear.1, lear.0, lear.1)
    }

    // First earring: fills LEar (equip_item fills left-then-right).
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    let packets = drain(&mut a_rx);
    let (rear_oid, _rear_iid, lear_oid, lear_iid) = ear_slots(&packets);
    assert_eq!(
        (rear_oid, lear_oid, lear_iid),
        (0, 9001, 501),
        "first earring lands in LEar"
    );

    // Second earring: fills the free REar slot, LEar untouched.
    items::handle_use_item(&mut world, 1, &use_item_body(9002));
    let packets = drain(&mut a_rx);
    let (rear_oid, rear_iid, lear_oid, lear_iid) = ear_slots(&packets);
    assert_eq!(
        (rear_oid, rear_iid, lear_oid, lear_iid),
        (9002, 502, 9001, 501),
        "second earring lands in REar, first stays put"
    );

    // Clicking an *already-equipped* earring toggles it back off. Java
    // resolves this via `getSlotFromItem` (the single-bit slot the item
    // currently occupies), not the item's raw (combined, for ears/fingers)
    // template body part — passing the latter used to silently no-op.
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    let packets = drain(&mut a_rx);
    assert!(
        !packets.is_empty(),
        "unequip-via-click must send packets, not silently no-op"
    );
    let (rear_oid, rear_iid, lear_oid, _lear_iid) = ear_slots(&packets);
    assert_eq!(
        (rear_oid, rear_iid, lear_oid),
        (9002, 502, 0),
        "LEar cleared, REar untouched"
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert!(
        inv.paperdoll_slot_of(9001).is_none(),
        "first earring actually unequipped"
    );
}

/// Destroying a *worn* item must repaint the client's paperdoll, not just the
/// inventory list. Java gets this for free — `Inventory.removeItem` unequips
/// whatever it takes out of the bag, and `setPaperdollItem` pushes
/// `ExUserInfoEquipSlot` — but here the paperdoll lives in a data component
/// that cannot reach the client, so `quests::take_items` has to drive it.
///
/// Reported against Q229 `Test of Witchcraft`: the Sword of Seal (3029) is a
/// registered quest item *and* a weapon, so the hand-in's `exitQuest` sweep
/// destroys it straight out of the player's hand. Without the unequip the
/// client kept rendering the sword — `UserInfo` carries only the right-hand
/// *enchant level*, never the paperdoll item ids — while the inventory window
/// correctly showed nothing equipped.
#[test]
fn destroying_an_equipped_quest_item_repaints_the_paperdoll() {
    use crate::data::item_data::SLOT_R_HAND;
    use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind};
    use crate::data::item_data::template::ItemTemplate;
    use crate::enums::InventorySlot;
    use crate::model::inventory::Inventory;

    const SWORD: i32 = 3029;
    const SWORD_OID: i32 = 9101;

    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.data.item_data.insert_for_test(ItemTemplate {
        allow_self_resurrection: false,
        attributes: Default::default(),
        additional_name: String::new(),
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
        immediate_effect: true,
        ex_immediate_effect: false,
        default_action: crate::data::item_data::kinds::ActionType::None,
        item_id: SWORD,
        name: "Sword of Seal".to_string(),
        kind: ItemKind::Weapon,
        body_part: SLOT_R_HAND,
        weight: 1200,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        // Registered as a quest item by Q229 — and still equippable.
        is_quest_item: true,
        is_sellable: false,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        crystal_type: CrystalType::None,
        blessed: false,
        immortality_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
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
    });
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, SWORD_OID, SWORD, 1);
    }

    // The object id the latest ExUserInfoEquipSlot reports for the right hand.
    fn rhand_oid(packets: &[Vec<u8>]) -> i32 {
        let pkt = packets
            .iter()
            .rev()
            .find(|p| is_ex(p, 0x159))
            .expect("ExUserInfoEquipSlot not sent");
        let mut offset = 17usize;
        for slot in InventorySlot::VALUES {
            let block_len = u16::from_le_bytes([pkt[offset], pkt[offset + 1]]) as usize;
            if slot == InventorySlot::RHand {
                return i32::from_le_bytes(pkt[offset + 2..offset + 6].try_into().unwrap());
            }
            offset += block_len;
        }
        panic!("no RHand block in ExUserInfoEquipSlot");
    }

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD_OID));
    let packets = drain(&mut a_rx);
    assert_eq!(rhand_oid(&packets), SWORD_OID, "sword equipped in RHand");

    // `exitQuest`'s registered-quest-item sweep: destroy every one of them.
    let taken = inventory::take_items(&mut world, 1, 3001, SWORD, -1);
    assert!(taken, "the sword was destroyed");

    let packets = drain(&mut a_rx);
    assert_eq!(
        rhand_oid(&packets),
        0,
        "destroying the worn sword must clear the client's RHand slot"
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert!(
        inv.paperdoll_slot_of(SWORD_OID).is_none() && inv.count_of(SWORD) == 0,
        "sword gone from both the paperdoll and the bag"
    );
}

/// The bug this guards: equipping gear moved the paperdoll but never recomputed
/// combat stats, so a freshly-equipped weapon's P.Atk / armor's P.Def never
/// reached the client's stat panel. `finish_equip_change` now reruns
/// `recalculate_stats`, and the weapon's stat *replaces* the naked base while
/// armor's *sums* on top (matching the Java finalizers).
#[test]
fn equipping_gear_updates_combat_stats() {
    use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind};
    use crate::data::item_data::template::{ItemStats, ItemTemplate};
    use crate::data::item_data::{SLOT_CHEST, SLOT_R_HAND};
    use crate::model::inventory::Inventory;
    use crate::model::stats::Stat;

    let (mut world, ..) = cast_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    let template = |item_id: i32, kind: ItemKind, body_part: i64| ItemTemplate {
        allow_self_resurrection: false,
        attributes: Default::default(),
        additional_name: String::new(),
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
        name: format!("gear{item_id}"),
        kind,
        body_part,
        weight: 0,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        crystal_type: CrystalType::None,
        blessed: false,
        immortality_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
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
    };
    // Weapon P.Atk 500 (well above the class base of 100, so equip must raise
    // P.Atk); chest armor P.Def 30 (class base P.Def is 0, so it must appear).
    world
        .data
        .item_data
        .insert_for_test(template(500, ItemKind::Weapon, SLOT_R_HAND));
    world.data.item_data.set_item_stats_for_test(
        500,
        ItemStats {
            bonuses: vec![(Stat::PhysicalAttack, 500.0)],
            ..Default::default()
        },
    );
    world
        .data
        .item_data
        .insert_for_test(template(510, ItemKind::Armor, SLOT_CHEST));
    world.data.item_data.set_item_stats_for_test(
        510,
        ItemStats {
            bonuses: vec![(Stat::PhysicalDefence, 30.0)],
            ..Default::default()
        },
    );
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, 9001, 500, 1);
        inv.add_item(&data.item_data, 9002, 510, 1);
    }

    let base_p_atk = pcs(&world, 3001).p_atk;
    let base_p_def = pcs(&world, 3001).p_def;

    // Equip the weapon → P.Atk jumps (weapon base 500 replaces the naked 100).
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert!(
        pcs(&world, 3001).p_atk > base_p_atk,
        "equipping a weapon must raise P.Atk (was {base_p_atk}, now {})",
        pcs(&world, 3001).p_atk
    );

    // Equip the armor → P.Def rises by its contribution, P.Atk unchanged.
    let after_weapon_p_atk = pcs(&world, 3001).p_atk;
    items::handle_use_item(&mut world, 1, &use_item_body(9002));
    assert!(
        pcs(&world, 3001).p_def > base_p_def,
        "equipping armor must raise P.Def (was {base_p_def}, now {})",
        pcs(&world, 3001).p_def
    );
    assert_eq!(
        pcs(&world, 3001).p_atk,
        after_weapon_p_atk,
        "armor doesn't touch P.Atk"
    );

    // Unequip the weapon → P.Atk falls back to the naked value.
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert_eq!(
        pcs(&world, 3001).p_atk,
        base_p_atk,
        "unequipping the weapon restores naked P.Atk"
    );
}

/// `P/MEvasionRateFinalizer` end on
/// `validateValue(creature, …, Double.NEGATIVE_INFINITY, Config.MAX_EVASION)` —
/// a **ceiling with no floor**.
///
/// Both halves matter here. Evasion may go **negative**: 309 skills on this dist
/// carry a `PhysicalEvasion` effect and the largest is −60, more than a
/// low-level character's entire base, so a 0 floor would hand them evasion the
/// debuff was supposed to take. And **magic** evasion runs through the same
/// ceiling as the physical one, which a buffed level-80 caster can reach.
#[test]
fn evasion_may_go_negative_but_never_past_the_ceiling() {
    use crate::model::components::stats::StatModifiers;
    use crate::model::stats::Stat;

    let (mut world, ..) = cast_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    let base_evasion = pcs(&world, 3001).evasion;
    let base_magic_evasion = pcs(&world, 3001).magic_evasion;
    // Essence's finalizers have no DEX or level term: a naked character
    // starts from nothing.
    assert_eq!(base_evasion, 0, "no gear, no evasion");

    let set_mods = |world: &mut World, evasion: f64, magic: f64| {
        let mut mods = world
            .objects
            .get_component::<StatModifiers>(&3001)
            .cloned()
            .unwrap_or_default();
        mods.add.insert(Stat::EvasionRate, evasion);
        mods.add.insert(Stat::MagicEvasionRate, magic);
        world.objects.add_components(&3001, mods);
        crate::game_loop::helpers::recalculate_player_stats(world, 3001);
    };

    // A debuff drives it under zero rather than to it.
    set_mods(&mut world, -40.0, 0.0);
    assert_eq!(
        pcs(&world, 3001).evasion,
        -40,
        "no floor — Java's minValue is NEGATIVE_INFINITY"
    );

    // And both stats stop at `MaxEvasion` (250 on this dist).
    set_mods(&mut world, 10_000.0, 10_000.0);
    assert_eq!(pcs(&world, 3001).evasion, 250, "the physical ceiling holds");
    assert_eq!(
        pcs(&world, 3001).magic_evasion,
        250,
        "and the magic one runs through the same `validateValue`"
    );

    set_mods(&mut world, 0.0, 0.0);
    assert_eq!(pcs(&world, 3001).evasion, base_evasion);
    assert_eq!(pcs(&world, 3001).magic_evasion, base_magic_evasion);
}

/// `IStatFunction.calcEnchantedItemBonus` — **enchanting gear raises its stats**,
/// on a curve that pays triple past +3:
///
/// ```java
/// // calcEnchantedPAtkBonus, S-grade, two-handed non-polearm melee
/// return (19 * enchant) + (38 * Math.max(0, enchant - 3));
/// // calcEnchantDefBonus, S-grade
/// return ((7 * enchant) + (14 * Math.max(0, enchant - 3)));
/// ```
///
/// Java folds it into the weapon base *before* STR and the level mod, so this
/// asserts the **ratio** against the un-enchanted swing rather than an absolute
/// number — the multipliers cancel and the table is what is left.
#[test]
fn enchanting_gear_raises_attack_and_defence() {
    use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind, WeaponType};
    use crate::data::item_data::template::{ItemStats, ItemTemplate};
    use crate::data::item_data::{SLOT_CHEST, SLOT_LR_HAND};
    use crate::model::inventory::Inventory;
    use crate::model::stats::Stat;

    const SWORD: i32 = 530;
    const ARMOUR: i32 = 531;
    const SWORD_OID: i32 = 9101;
    const ARMOUR_OID: i32 = 9102;
    const WEAPON_P_ATK: f64 = 500.0;
    const ARMOUR_P_DEF: f64 = 300.0;

    let (mut world, ..) = cast_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    let template = |item_id: i32, kind: ItemKind, body_part: i64| ItemTemplate {
        allow_self_resurrection: false,
        attributes: Default::default(),
        additional_name: String::new(),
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
        name: format!("enchant{item_id}"),
        kind,
        body_part,
        weight: 0,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        // S-grade: the top arm of the Essence tables.
        crystal_type: CrystalType::S,
        blessed: false,
        immortality_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        etc_item_type: crate::data::item_data::kinds::EtcItemType::Other,
        enchant_enabled: true,
        enchant_limit: 0,
        gear_score: 0,
        is_magic_weapon: false,
        is_appearanceable: false,
    };

    world
        .data
        .item_data
        .insert_for_test(template(SWORD, ItemKind::Weapon, SLOT_LR_HAND));
    // A two-handed **sword**: `SLOT_LR_HAND && itemType != POLE` is the arm that
    // pays 19/38 rather than the one-handed 15/30.
    world
        .data
        .item_data
        .set_weapon_type_for_test(SWORD, WeaponType::Sword);
    world.data.item_data.set_item_stats_for_test(
        SWORD,
        ItemStats {
            bonuses: vec![(Stat::PhysicalAttack, WEAPON_P_ATK)],
            ..Default::default()
        },
    );
    world
        .data
        .item_data
        .insert_for_test(template(ARMOUR, ItemKind::Armor, SLOT_CHEST));
    world.data.item_data.set_item_stats_for_test(
        ARMOUR,
        ItemStats {
            bonuses: vec![(Stat::PhysicalDefence, ARMOUR_P_DEF)],
            ..Default::default()
        },
    );
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, SWORD_OID, SWORD, 1);
        inv.add_item(&data.item_data, ARMOUR_OID, ARMOUR, 1);
    }
    items::handle_use_item(&mut world, 1, &use_item_body(SWORD_OID));
    items::handle_use_item(&mut world, 1, &use_item_body(ARMOUR_OID));

    let plain_p_atk = pcs(&world, 3001).p_atk;
    let plain_p_def = pcs(&world, 3001).p_def;
    assert!(plain_p_atk > 0.0 && plain_p_def > 0.0, "the gear is on");

    let enchant_to = |world: &mut World, level: i32| {
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&3001) {
            inv.set_item_enchant(SWORD_OID, level);
            inv.set_item_enchant(ARMOUR_OID, level);
        }
        crate::game_loop::helpers::recalculate_player_stats(world, 3001);
    };

    // +3 is still on the cheap half of both curves: 19·3 = 57 P.Atk, 7·3 = 21
    // P.Def.
    enchant_to(&mut world, 3);
    let p_atk_3 = pcs(&world, 3001).p_atk;
    // `getPAtk()` is an `int`, so the ratio holds only to the truncation.
    assert!(
        ((p_atk_3 / plain_p_atk) - (WEAPON_P_ATK + 57.0) / WEAPON_P_ATK).abs() < 0.02,
        "+3 S-grade two-hander adds 19·3 = 57 P.Atk (ratio {})",
        p_atk_3 / plain_p_atk
    );
    assert!(
        ((pcs(&world, 3001).p_def / plain_p_def) - (ARMOUR_P_DEF + 21.0) / ARMOUR_P_DEF).abs()
            < 0.02,
        "+3 S-grade armour adds 7·3 = 21 P.Def"
    );

    // +6 crosses the +3 wall: 19·6 + 38·3 = 228 P.Atk, 7·6 + 14·3 = 84 P.Def.
    enchant_to(&mut world, 6);
    assert!(
        ((pcs(&world, 3001).p_atk / plain_p_atk) - (WEAPON_P_ATK + 228.0) / WEAPON_P_ATK).abs()
            < 0.02,
        "past +3 each level pays triple — 19·6 + 38·3 = 228"
    );
    assert!(
        ((pcs(&world, 3001).p_def / plain_p_def) - (ARMOUR_P_DEF + 84.0) / ARMOUR_P_DEF).abs()
            < 0.02,
        "and the defence curve steps the same way — 7·6 + 14·3 = 84"
    );

    // `ShotsBonusFinalizer` rides the same enchant: S-grade `1 + level·0.016`.
    assert!(
        (pcs(&world, 3001).shots_bonus() - 1.096).abs() < 1e-12,
        "a +6 S-grade weapon lifts the shots bonus by 9.6 %, got {}",
        pcs(&world, 3001).shots_bonus()
    );

    // Unenchanted again → both fall back exactly.
    enchant_to(&mut world, 0);
    assert!((pcs(&world, 3001).p_atk - plain_p_atk).abs() < 1e-9);
    assert!((pcs(&world, 3001).p_def - plain_p_def).abs() < 1e-9);
    assert_eq!(pcs(&world, 3001).shots_bonus(), 1.0);
}

/// Companion to the combat-stat test: `maxMp` (and `maxHp`) item bonuses live
/// in `Vitals`, computed on a separate path from `recalculate_stats`. Equipping
/// +MP jewelry must raise Max MP; unequipping restores it and clamps current MP.
#[test]
fn equipping_gear_updates_max_hp_mp() {
    use crate::data::item_data::SLOT_NECK;
    use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind};
    use crate::data::item_data::template::{ItemStats, ItemTemplate};
    use crate::model::components::stats::Vitals;
    use crate::model::inventory::Inventory;
    use crate::model::stats::Stat;

    let (mut world, ..) = cast_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // A necklace granting +100 Max MP.
    world.data.item_data.insert_for_test(ItemTemplate {
        allow_self_resurrection: false,
        attributes: Default::default(),
        additional_name: String::new(),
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
        item_id: 520,
        name: "MP Necklace".into(),
        kind: ItemKind::Armor,
        body_part: SLOT_NECK,
        weight: 0,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        crystal_type: CrystalType::None,
        blessed: false,
        immortality_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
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
    });
    world.data.item_data.set_item_stats_for_test(
        520,
        ItemStats {
            bonuses: vec![(Stat::MaxMp, 100.0)],
            ..Default::default()
        },
    );
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, 9003, 520, 1);
    }

    let base_max_mp = world.objects.get_component::<Vitals>(&3001).unwrap().max_mp;

    // Equip → Max MP rises by exactly the item's flat bonus.
    items::handle_use_item(&mut world, 1, &use_item_body(9003));
    assert_eq!(
        world.objects.get_component::<Vitals>(&3001).unwrap().max_mp,
        base_max_mp + 100,
        "equipping +100 MP jewelry raises Max MP by 100"
    );

    // Unequip → Max MP falls back, and current MP is clamped to the new max.
    items::handle_use_item(&mut world, 1, &use_item_body(9003));
    let v = world.objects.get_component::<Vitals>(&3001).unwrap();
    assert_eq!(v.max_mp, base_max_mp, "unequipping restores base Max MP");
    assert!(
        v.cur_mp <= v.max_mp as f64,
        "current MP clamped to the lowered max"
    );
}

/// `UserInfo`'s STATS block leads with the character's physical attack range —
/// Java's `getActiveWeaponItem() != null ? 40 : 20`. The client walks to that
/// distance before swinging, so an armed player reporting the unarmed 20 closes
/// further than they need to.
///
/// It was hard-coded to 20. The branch is weapon *presence*, not type.
///
/// Asserted by **diffing** the armed and unarmed packets rather than seeking a
/// byte offset: a first draft searched for the STATS block length (56) and
/// matched a coincidental `[56, 0]` in an earlier field, reading 51.
#[test]
fn the_user_info_stats_block_reports_weapon_attack_range() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 8300, 0, 0, 0);

    let packet = |world: &World| -> Vec<u8> {
        let view = model::PlayerView::of(&world.objects, 8300).unwrap();
        crate::network::user_info::user_info(&view, &world.data, &world.cfg.character, 0)
    };

    let unarmed = packet(&world);

    // item 1 is a Short Sword; any right-hand item takes the branch.
    let weapon = item_row(8_300_001, 1, 1, model::inventory::PaperdollSlot::RHand);
    world
        .objects
        .add_components(&8300, Inventory::from_rows(&[weapon]));
    let armed = packet(&world);

    assert_eq!(unarmed.len(), armed.len(), "same layout either way");
    let diffs: Vec<usize> = (0..unarmed.len())
        .filter(|&i| unarmed[i] != armed[i])
        .collect();
    // Equipping also fills the paperdoll and enchant blocks, so isolate the
    // one i16 that flips 20 -> 40.
    let range_at = diffs
        .iter()
        .copied()
        .find(|&i| {
            i + 1 < unarmed.len()
                && i16::from_le_bytes([unarmed[i], unarmed[i + 1]]) == 20
                && i16::from_le_bytes([armed[i], armed[i + 1]]) == 40
        })
        .expect("an i16 that reads 20 unarmed and 40 armed");
    assert_eq!(
        i16::from_le_bytes([armed[range_at], armed[range_at + 1]]),
        40,
        "the armed attack range reaches the client"
    );
}

/// **`enchantHPBonus.xml` was read by nothing**, so an enchanted set was worth
/// exactly its unenchanted stats. `MaxHpFinalizer` adds a flat per-piece figure
/// on top, keyed on the piece's grade and enchant level.
#[test]
fn enchanted_armour_adds_its_max_hp_bonus() {
    use crate::data::item_data::kinds::CrystalType;
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant_hp_bonus =
        crate::data::EnchantHpBonusData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4700_0000..0x4700_0200;
    let _rx = ingame_player(&mut world, 1, 8901, 0, 0, 0);

    // Dark Crystal Leather Armor — an A-grade chest piece: neither jewellery
    // nor a one-piece suit, so it takes the plain arm of the bonus. The grade
    // is read rather than assumed; the point of the test is that the piece's
    // *own* grade row is what gets paid.
    const CHEST: i32 = 2385;
    let (grade, body_part) = {
        let t = world.data.item_data.get(CHEST).expect("a chest piece");
        (t.crystal_type, t.body_part)
    };
    assert_ne!(
        grade,
        CrystalType::None,
        "a graded piece, or there is no row"
    );
    assert_eq!(
        body_part,
        crate::data::item_data::SLOT_CHEST,
        "the plain arm, not the full-armour one"
    );

    inventory::add_inventory_item(&mut world, 8901, CHEST, 1).unwrap();
    let obj = item_oid(&world, 8901, CHEST);
    items::use_equipable_item(&mut world, 1, 8901, obj);

    let max_hp_at = |world: &mut World, enchant: i32| -> f64 {
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&8901) {
            inv.set_enchant_level(obj, enchant);
        }
        crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, 8901);
        world.objects.get_component::<Vitals>(&8901).unwrap().max_hp as f64
    };

    let plain = max_hp_at(&mut world, 0);
    let plus4 = max_hp_at(&mut world, 4);
    let plus12 = max_hp_at(&mut world, 12);

    let expected4 = world.data.enchant_hp_bonus.bonus(grade, 4, body_part);
    assert!(expected4 > 0.0, "the shipped table has a +4 B-grade figure");
    assert_eq!(
        plus4 - plain,
        expected4,
        "a +4 piece is worth exactly its table row"
    );
    assert!(plus12 > plus4, "and +12 more than +4");
}

/// Java excludes necklace, earrings and rings by **body part** — `ItemKind`
/// calls them armour too, so testing the kind alone would pay a bonus on a
/// +12 ring.
#[test]
fn enchanted_jewellery_pays_no_hp_bonus() {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant_hp_bonus =
        crate::data::EnchantHpBonusData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4800_0000..0x4800_0200;
    let _rx = ingame_player(&mut world, 1, 8902, 0, 0, 0);

    // Necklace of Mermaid — B-grade, `SLOT_NECK`.
    const NECKLACE: i32 = 916;
    let neck_slot = world
        .data
        .item_data
        .get(NECKLACE)
        .expect("a B-grade neck")
        .body_part;
    assert_eq!(
        neck_slot,
        crate::data::item_data::SLOT_NECK,
        "slot assumption"
    );

    inventory::add_inventory_item(&mut world, 8902, NECKLACE, 1).unwrap();
    let obj = item_oid(&world, 8902, NECKLACE);
    items::use_equipable_item(&mut world, 1, 8902, obj);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(&mut world, 8902);
    let plain = world.objects.get_component::<Vitals>(&8902).unwrap().max_hp;

    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&8902) {
        inv.set_enchant_level(obj, 12);
    }
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(&mut world, 8902);
    let enchanted = world.objects.get_component::<Vitals>(&8902).unwrap().max_hp;

    assert_eq!(plain, enchanted, "a +12 necklace grants no HP");
}

/// In the world, an agathion goes on only once `AGATHION_SLOTS` opens a slot,
/// and dragging any agathion slot off answers the first one (Java
/// `fromPaperdollSlot` folds the run onto `AGATHION`, whose slot is the first).
#[test]
fn agathions_need_an_open_slot_and_unequip_by_their_first() {
    use crate::model::components::stats::StatModifiers;
    use crate::model::inventory::PaperdollSlot;
    use crate::model::stats::Stat;

    // Agathion Virgo and Agathion Capricorn.
    const CHARMS: [i32; 2] = [48048, 48049];
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4800_0000..0x4800_0200;
    let _rx = ingame_player(&mut world, 1, 8903, 0, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&8903)
        .unwrap()
        .entered_world = true;
    let oids = CHARMS.map(|id| {
        inventory::add_inventory_item(&mut world, 8903, id, 1).unwrap();
        item_oid(&world, 8903, id)
    });
    let worn = |world: &World, slot| {
        world
            .objects
            .get_component::<Inventory>(&8903)
            .unwrap()
            .paperdoll_object_id(slot)
    };

    items::use_equipable_item(&mut world, 1, 8903, oids[0]);
    assert_eq!(worn(&world, PaperdollSlot::Agathion1), 0, "no slot is open");

    world
        .objects
        .get_component_mut::<StatModifiers>(&8903)
        .unwrap()
        .add
        .insert(Stat::AgathionSlots, 2.0);
    for oid in oids {
        items::use_equipable_item(&mut world, 1, 8903, oid);
    }
    assert_eq!(worn(&world, PaperdollSlot::Agathion1), oids[0]);
    assert_eq!(worn(&world, PaperdollSlot::Agathion2), oids[1]);

    let body = (PaperdollSlot::Agathion2 as i32).to_le_bytes();
    items::handle_request_un_equip_item(&mut world, 1, &body);
    assert_eq!(worn(&world, PaperdollSlot::Agathion1), 0);
    assert_eq!(worn(&world, PaperdollSlot::Agathion2), oids[1]);
}

/// `RequestUnEquipItem` leaves ammunition in the left hand ("Arrows and
/// bolts."), which only an older save can put there, and an index past the
/// paperdoll is ignored.
#[test]
fn unequip_by_index_spares_arrows_and_ignores_a_bad_index() {
    use crate::model::inventory::PaperdollSlot;

    const WOODEN_ARROW: i32 = 17;
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4800_0000..0x4800_0200;
    let _rx = ingame_player(&mut world, 1, 8904, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 8904, WOODEN_ARROW, 10).unwrap();
    let arrows = item_oid(&world, 8904, WOODEN_ARROW);
    world
        .objects
        .get_component_mut::<Inventory>(&8904)
        .unwrap()
        .seat_for_test(PaperdollSlot::LHand, arrows);

    for index in [PaperdollSlot::LHand as i32, 37, -1] {
        items::handle_request_un_equip_item(&mut world, 1, &index.to_le_bytes());
    }
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&8904)
            .unwrap()
            .paperdoll_object_id(PaperdollSlot::LHand),
        arrows
    );
}

/// Essence's finalizer terms that ride on stats alone: the static speeds win
/// outright (uncapped), M.Atk gains `(mul − 1) × P.Atk`, the magic crit rate
/// `(mul − 1) × crit rate`, and the physical skill crit rate is ×10 with its
/// cap raised by `ADD_MAX_PHYSICAL_SKILL_CRITICAL_RATE`.
#[test]
fn essence_stat_terms_reach_the_finalizers() {
    use crate::model::components::stats::StatModifiers;
    use crate::model::stats::Stat;

    let (mut world, ..) = cast_test_world();
    let _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let set_mods = |world: &mut World, edit: &dyn Fn(&mut StatModifiers)| {
        let mut mods = StatModifiers::default();
        edit(&mut mods);
        world.objects.add_components(&3001, mods);
        crate::game_loop::helpers::recalculate_player_stats(world, 3001);
    };
    set_mods(&mut world, &|_| {});
    let base = pcs(&world, 3001);

    set_mods(&mut world, &|m| {
        m.add.insert(Stat::StaticSpeed, 500.0);
        m.add.insert(Stat::StaticPhysicalAttackSpeed, 5000.0);
        m.add.insert(Stat::StaticMagicalAttackSpeed, 777.0);
    });
    let speeds = world
        .objects
        .get_component::<crate::model::components::stats::Speeds>(&3001)
        .cloned()
        .unwrap();
    assert_eq!((speeds.run_spd, speeds.walk_spd), (500.0, 500.0));
    assert_eq!(pcs(&world, 3001).p_atk_spd, 5000, "past MaxPAtkSpeed");
    assert_eq!(pcs(&world, 3001).m_atk_spd, 777);

    set_mods(&mut world, &|m| {
        m.mul.insert(Stat::MagicAttackByPhysicalAttack, 1.5);
        m.mul.insert(Stat::MagicCriticalRateByCriticalRate, 2.0);
    });
    let c = pcs(&world, 3001);
    assert!((c.m_atk - (base.m_atk + 0.5 * base.p_atk.trunc())).abs() < 1e-9);
    assert!((c.m_crit_hit - (base.m_crit_hit + base.crit_hit.trunc())).abs() < 1e-9);

    set_mods(&mut world, &|m| {
        m.add.insert(Stat::CriticalRateSkill, 10_000.0);
    });
    let capped = pcs(&world, 3001).p_skill_crit_rate;
    set_mods(&mut world, &|m| {
        m.add.insert(Stat::CriticalRateSkill, 10_000.0);
        m.add.insert(Stat::AddMaxPhysicalSkillCriticalRate, 100.0);
    });
    assert_eq!(pcs(&world, 3001).p_skill_crit_rate, capped + 100.0);
}

/// `UseItem`: a quest item that is not quest-usable and whose `default_action`
/// is anything but `NONE` is refused with "You cannot use quest items."
#[test]
fn a_quest_item_with_a_default_action_cannot_be_used() {
    use crate::data::item_data::kinds::ActionType;
    const BOOK: i32 = 7082;
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut t = crate::game_loop::tests::henna_tests::etc_template(BOOK, "Book");
    t.is_quest_item = true;
    t.default_action = ActionType::Other;
    world.data.item_data.insert_for_test(t);
    give_item(&mut world, 3001, 9201, BOOK, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(9201));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_CANNOT_USE_QUEST_ITEMS
    ));
}

/// `RequestUnEquipItem` refuses mid-swing/mid-cast ("You cannot equip items
/// when using skills") and while dead (silently).
#[test]
fn unequip_is_refused_mid_swing_and_while_dead() {
    use crate::model::components::stats::StatModifiers;
    use crate::model::inventory::PaperdollSlot;
    use crate::model::stats::Stat;

    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4800_0000..0x4800_0200;
    let mut rx = ingame_player(&mut world, 1, 8905, 0, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&8905)
        .unwrap()
        .entered_world = true;
    world
        .objects
        .get_component_mut::<StatModifiers>(&8905)
        .unwrap()
        .add
        .insert(Stat::AgathionSlots, 1.0);
    inventory::add_inventory_item(&mut world, 8905, 48048, 1).unwrap();
    let oid = item_oid(&world, 8905, 48048);
    items::use_equipable_item(&mut world, 1, 8905, oid);
    let worn = |w: &World| {
        w.objects
            .get_component::<Inventory>(&8905)
            .unwrap()
            .paperdoll_object_id(PaperdollSlot::Agathion1)
    };
    assert_eq!(worn(&world), oid, "sanity: it is worn");
    drain(&mut rx);

    let tick = world.tick;
    world.objects.add_components(
        &8905,
        crate::model::components::combat::AttackState {
            attack_end_tick: tick + 50,
            stance_until_tick: tick + 100,
            swing_seq: 0,
        },
    );
    let body = (PaperdollSlot::Agathion1 as i32).to_le_bytes();
    items::handle_request_un_equip_item(&mut world, 1, &body);
    assert_eq!(worn(&world), oid, "mid-swing: still worn");
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_CANNOT_EQUIP_ITEMS_WHEN_USING_SKILLS)
    );
    world
        .objects
        .remove_component::<crate::model::components::combat::AttackState>(&8905);

    world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&8905)
        .unwrap()
        .dead = true;
    items::handle_request_un_equip_item(&mut world, 1, &body);
    assert_eq!(worn(&world), oid, "dead: still worn");
}
