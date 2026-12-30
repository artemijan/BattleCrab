use super::*;

use crate::game_loop::character::henna;
use data::henna_data::Henna;
use data::item_data::kinds::{CrystalType, EtcItemType, ItemHandler, ItemKind};
use data::item_data::template::ItemTemplate;
use data::model::components::skills::HennaSlots;
use data::model::components::stats::BaseStats;
use data::model::inventory::Inventory;

const DYE_ITEM: i32 = 4445;
const DYE_ID: i32 = 1;

fn etc_template(item_id: i32, name: &str) -> ItemTemplate {
    ItemTemplate {
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        commission_item_type: data::item_data::kinds::COMMISSION_OTHER_ITEM,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        elementable: false,
        attributes: Default::default(),
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: data::item_data::kinds::ActionType::Other,
        item_id,
        name: name.into(),
        kind: ItemKind::Etc,
        body_part: 0,
        weight: 0,
        is_stackable: true,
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
        is_dragon_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        reduced_soulshot: 0,
        reduced_soulshot_chance: 0,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: Default::default(),
        is_appearanceable: false,
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        is_magic_weapon: false,
        is_force_equip: false,
    }
}

/// A dye giving STR +5 / CON -2, allowed for class 0.
fn test_dye() -> Henna {
    Henna {
        dye_id: DYE_ID,
        dye_item_id: DYE_ITEM,
        str_: 5,
        con: -2,
        dex: 0,
        int_: 0,
        men: 0,
        wit: 0,
        luc: 0,
        cha: 0,
        wear_count: 3,
        wear_fee: 1000,
        cancel_count: 1,
        cancel_fee: 500,
        wear_classes: vec![0, WARRIOR, GLADIATOR, SIGEL_PHOENIX_KNIGHT],
        duration: -1,
        is_premium: false,
        skills: Vec::new(),
    }
}

/// `PlayerClass.level()` 1, 2 and 4: two slots, three slots, and an awakened
/// class's three.
const WARRIOR: i32 = 1;
const GLADIATOR: i32 = 2;
const SIGEL_PHOENIX_KNIGHT: i32 = 148;

/// The slots follow the class's depth in the class tree, so a test names
/// its class.
fn set_class(world: &mut World, oid: i32, class_id: i32) {
    world
        .objects
        .get_component_mut::<data::model::Player>(&oid)
        .unwrap()
        .class_id = class_id;
}

/// Install the test dye, its dye item + adena templates, and a live id pool.
fn install(world: &mut World) {
    world.id_pool = 0x4000_0000..0x4000_0100;
    world.data.hennas.insert_for_test(test_dye());
    world
        .data
        .item_data
        .insert_for_test(etc_template(DYE_ITEM, "Dye"));
    world
        .data
        .item_data
        .insert_for_test(etc_template(57, "Adena"));
}

fn str_of(world: &World, oid: i32) -> i32 {
    world.objects.get_component::<BaseStats>(&oid).unwrap().str_
}
fn con_of(world: &World, oid: i32) -> i32 {
    world.objects.get_component::<BaseStats>(&oid).unwrap().con
}

/// Drawing a dye folds its stat bonus into the base stats, consumes the dyes +
/// fee, fills a slot, and pushes UserInfo + HennaInfo.
#[test]
fn equip_henna_changes_stats_and_consumes() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, WARRIOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    let (str0, con0) = (str_of(&world, 3001), con_of(&world, 3001));
    drain(&mut rx);

    henna::handle_equip(&mut world, 1, DYE_ID);

    assert_eq!(str_of(&world, 3001), str0 + 5, "STR gained the dye bonus");
    assert_eq!(con_of(&world, 3001), con0 - 2, "CON took the dye penalty");
    assert_eq!(
        world.objects.get_component::<HennaSlots>(&3001).unwrap().0[0],
        Some(DYE_ID),
        "slot filled"
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(DYE_ITEM), 2, "3 dyes consumed");
    assert_eq!(inv.adena(), 4000, "1000 adena fee paid");
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::HENNA_INFO),
        "HennaInfo sent"
    );
    assert!(has_sm(
        &out,
        server_packets::sm_ids::THE_SYMBOL_HAS_BEEN_ADDED
    ));
    assert!(
        has_sm(&out, server_packets::sm_ids::S2_S1_S_DISAPPEARED),
        "the three dyes are reported gone"
    );
}

/// An awakened class sits four deep in the class tree: three slots, and a
/// regular dye goes on.
#[test]
fn an_awakened_class_has_three_henna_slots() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, SIGEL_PHOENIX_KNIGHT);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    drain(&mut rx);

    henna::handle_equip(&mut world, 1, DYE_ID);

    assert_eq!(
        world.objects.get_component::<HennaSlots>(&3001).unwrap().0[0],
        Some(DYE_ID),
        "slot filled"
    );
    let out = drain(&mut rx);
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL
    ));
    drain(&mut rx);
    henna::handle_remove_list(&mut world, 1);
    let out = drain(&mut rx);
    let list = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_UNEQUIP_LIST)
        .expect("HennaRemoveList");
    // adena (8), max slots (4), then "used": 3 - (3 slots - 1 worn) = 1.
    assert_eq!(list[13..17], 1i32.to_le_bytes());
}

/// A dye id the data does not hold answers both info requests with
/// `ActionFailed`; the remove info says nothing for id 0.
#[test]
fn an_unknown_dye_fails_the_info_requests() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    drain(&mut rx);
    let failed = server_packets::action_failed();

    henna::handle_item_info(&mut world, 1, 999);
    assert_eq!(drain(&mut rx), vec![failed.clone()]);
    henna::handle_item_remove_info(&mut world, 1, 999);
    assert_eq!(drain(&mut rx), vec![failed]);
    henna::handle_item_remove_info(&mut world, 1, 0);
    assert!(drain(&mut rx).is_empty());
}

/// Removing a dye reverts the stats, charges the cancel fee, and refunds the
/// cancel count of dyes.
#[test]
fn remove_henna_reverts_and_refunds() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, WARRIOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    let (str0, con0) = (str_of(&world, 3001), con_of(&world, 3001));
    henna::handle_equip(&mut world, 1, DYE_ID);
    drain(&mut rx);

    henna::handle_remove(&mut world, 1, DYE_ID);

    assert_eq!(str_of(&world, 3001), str0, "STR reverted");
    assert_eq!(con_of(&world, 3001), con0, "CON reverted");
    assert_eq!(
        world.objects.get_component::<HennaSlots>(&3001).unwrap().0[0],
        None,
        "slot cleared"
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    // Left after equip: 2 dyes; remove refunds cancel_count (1) → 3.
    assert_eq!(inv.count_of(DYE_ITEM), 3, "cancel count refunded");
    // After equip: 4000 adena; remove charges cancel_fee 500 → 3500.
    assert_eq!(inv.adena(), 3500, "cancel fee charged");
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::THE_SYMBOL_HAS_BEEN_DELETED
    ));
}

/// A base-class character (no henna slots) is refused with NO_SLOT.
#[test]
fn base_class_has_no_henna_slots() {
    let (mut world, ..) = cast_test_world();
    // Class 0 has no parent: class level 0, no slots.
    world.id_pool = 0x4000_0000..0x4000_0100;
    world.data.hennas.insert_for_test(test_dye());
    world
        .data
        .item_data
        .insert_for_test(etc_template(DYE_ITEM, "Dye"));
    world
        .data
        .item_data
        .insert_for_test(etc_template(57, "Adena"));
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    let str0 = str_of(&world, 3001);
    drain(&mut rx);

    henna::handle_equip(&mut world, 1, DYE_ID);

    assert_eq!(str_of(&world, 3001), str0, "no stat change");
    assert!(
        world.objects.get_component::<HennaSlots>(&3001).unwrap().0[0].is_none(),
        "no slot filled"
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL
    ));
}

/// The dye's stat bonus survives a reload: `from_char` folds a stored dye back
/// into the base stats.
#[test]
fn stored_henna_folds_into_base_stats_on_load() {
    let (mut world, ..) = cast_test_world();
    world.data.hennas.insert_for_test(test_dye());
    let mut chr = dummy_char(3002, "Reload");
    chr.hennas = vec![(1, DYE_ID)]; // slot 1
    let bundle = Player::from_char(&world.data, &chr);
    // template class-0 base_str 40 (+5 dye), base_con 43 (-2 dye).
    assert_eq!(bundle.base_stats.str_, 45);
    assert_eq!(bundle.base_stats.con, 41);
    assert_eq!(bundle.henna.0[0], Some(DYE_ID));
}

/// `<duration time>` is read off the dist (Salvation's premium dyes last a
/// week, 10080 minutes), and a dye without one keeps Java's -1.
#[test]
fn dist_dye_durations_load() {
    let hennas = data::henna_data::HennaData::load_from(data::DIST_GAME);
    assert_eq!(hennas.get(500).map(|h| h.duration), Some(10080));
    assert_eq!(hennas.get(1).map(|h| h.duration), Some(-1));
}

/// The protocol-140 draw window adds the dye's duration to each line; the
/// remove window replaces the class flag with two zero ints.
#[test]
fn draw_and_remove_windows_carry_the_salvation_fields() {
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, WARRIOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    drain(&mut rx);

    henna::handle_item_list(&mut world, 1);
    let out = drain(&mut rx);
    let list = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_EQUIP_LIST)
        .expect("HennaEquipList");
    let mut r = PacketReader::new(&list[1..]);
    r.read_bytes(8 + 4); // adena, slots
    assert_eq!(r.read_i32(), Some(1));
    r.read_bytes(4 + 4 + 8 + 8 + 4);
    assert_eq!(r.read_i32(), Some(-1), "a permanent dye's duration");
    assert_eq!(r.remaining(), 0);

    henna::handle_equip(&mut world, 1, DYE_ID);
    drain(&mut rx);
    henna::handle_remove_list(&mut world, 1);
    let out = drain(&mut rx);
    let list = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_UNEQUIP_LIST)
        .expect("HennaRemoveList");
    let mut r = PacketReader::new(&list[1..]);
    r.read_bytes(8);
    assert_eq!(r.read_i32(), Some(3), "no premium dye: max 3");
    // Java's "used" is `3 - getHennaEmptySlots()`: class level 1 has two
    // slots, one worn, so one empty — and 3 - 1 = 2.
    assert_eq!(r.read_i32(), Some(2));
    assert_eq!(r.read_i32(), Some(DYE_ID));
    r.read_bytes(4 + 8 + 8);
    assert_eq!(r.read_i32_array::<2>(), Some([0, 0]));
    assert_eq!(r.remaining(), 0);
}

/// A LUC/CHA dye raises the two stats like any other, and `HennaInfo` writes
/// its totals after WIT.
#[test]
fn a_luc_cha_dye_reaches_the_stats_and_henna_info() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    world.data.hennas.insert_for_test(Henna {
        str_: 0,
        con: 0,
        luc: 2,
        cha: 1,
        ..test_dye()
    });
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, WARRIOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    let before = *world.objects.get_component::<BaseStats>(&3001).unwrap();
    drain(&mut rx);

    henna::handle_equip(&mut world, 1, DYE_ID);

    let after = *world.objects.get_component::<BaseStats>(&3001).unwrap();
    assert_eq!((after.luc, after.cha), (before.luc + 2, before.cha + 1));
    let out = drain(&mut rx);
    let info = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_INFO)
        .expect("HennaInfo");
    let mut r = commons::network::PacketReader::new(&info[1..]);
    r.read_bytes(6 * 2); // INT … WIT
    assert_eq!(r.read_i16(), Some(2), "LUC");
    assert_eq!(r.read_i16(), Some(1), "CHA");
}

/// Java's preview columns are `getX() ± getHennaValue(X)`: the worn dyes'
/// total, whichever dye is being previewed. With the STR +5 / CON -2 dye worn,
/// previewing a dye with no STR still shows STR +5 in the draw window and
/// STR -5 in the remove window.
#[test]
fn dye_previews_use_the_worn_total() {
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    world.data.hennas.insert_for_test(Henna {
        dye_id: DYE_ID + 1,
        str_: 0,
        con: 0,
        wit: 1,
        ..test_dye()
    });
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, WARRIOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    henna::handle_equip(&mut world, 1, DYE_ID);
    let (str_, con) = (str_of(&world, 3001), con_of(&world, 3001));
    drain(&mut rx);

    // INT, STR, CON pairs of (current i32, equip i16) after the fixed header.
    let columns = |pkt: &[u8], header: usize| {
        let mut r = PacketReader::new(&pkt[1..]);
        r.read_bytes(header);
        let mut pair = || (r.read_i32().unwrap(), r.read_i16().unwrap());
        let _int = pair();
        (pair(), pair())
    };
    // dye id, item id, count, fee, allowed, adena
    let header = 4 + 4 + 8 + 8 + 4 + 8;

    henna::handle_item_info(&mut world, 1, DYE_ID + 1);
    let out = drain(&mut rx);
    let draw = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_ITEM_INFO)
        .expect("HennaItemDrawInfo");
    assert_eq!(
        columns(draw, header),
        ((str_, (str_ + 5) as i16), (con, (con - 2) as i16))
    );

    henna::handle_item_remove_info(&mut world, 1, DYE_ID + 1);
    let out = drain(&mut rx);
    let remove = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_UNEQUIP_INFO)
        .expect("HennaItemRemoveInfo");
    assert_eq!(
        columns(remove, header),
        ((str_, (str_ - 5) as i16), (con, (con + 2) as i16))
    );
}

// --- the premium slot, timed dyes and dye skills (Salvation) ---------------

const PREMIUM_DYE_ID: i32 = 2;

/// A premium dye like the dist's `dye_human` (500): 7 days, Fire Resistance +
/// Unbind — but with a cancel fee, to see who pays it.
fn premium_dye() -> Henna {
    Henna {
        dye_id: PREMIUM_DYE_ID,
        wear_count: 1,
        wear_fee: 0,
        cancel_count: 0,
        cancel_fee: 500,
        duration: 10080,
        is_premium: true,
        skills: vec![(21358, 1), (21402, 1)],
        ..test_dye()
    }
}

/// For a class at class level 2 (`GLADIATOR`): three slots, and the premium
/// slot opens. Dist skills, so the dye skills resolve.
fn install_second_class(world: &mut World) {
    install(world);
    world.data.hennas.insert_for_test(premium_dye());
    world.data.skill_data = data::dist::skills_owned();
}

fn option_skill(world: &World, oid: i32, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::components::skills::OptionSkills>(&oid)
        .and_then(|o| o.0.get(&id).copied())
}

fn duration_var(world: &World, oid: i32, slot: usize) -> Option<i64> {
    world
        .objects
        .get_component::<data::model::components::player::PlayerVariables>(&oid)
        .and_then(|v| v.0.get(&format!("HennaDuration{slot}")))
        .and_then(|v| v.parse().ok())
}

/// A premium dye goes to the 4th slot, starts its 7 days, grants its skills,
/// and `HennaInfo` shows it in the premium block with the time left. Taking it
/// off a non-premium account charges no fee and takes the skills back.
#[test]
fn a_premium_dye_takes_the_fourth_slot() {
    let (mut world, ..) = cast_test_world();
    install_second_class(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, GLADIATOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9002, 57, 5000);
    drain(&mut rx);

    let before = commons::util::now_millis();
    henna::handle_equip(&mut world, 1, PREMIUM_DYE_ID);

    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots, [None, None, None, Some(PREMIUM_DYE_ID)]);
    assert_eq!(option_skill(&world, 3001, 21358), Some(1));
    assert_eq!(option_skill(&world, 3001, 21402), Some(1));
    let expiry = duration_var(&world, 3001, 4).expect("HennaDuration4");
    assert!((before + 604_800_000..=before + 604_810_000).contains(&expiry));

    let out = drain(&mut rx);
    let info = out
        .iter()
        .rfind(|p| p[0] == server_packets::opcodes::HENNA_INFO)
        .expect("HennaInfo");
    let mut r = commons::network::PacketReader::new(&info[1..]);
    r.read_bytes(16);
    assert_eq!(r.read_i32(), Some(0), "3 - empty slots: all three free");
    assert_eq!(r.read_i32(), Some(0), "no regular dye listed");
    assert_eq!(r.read_i32(), Some(PREMIUM_DYE_ID));
    let left = r.read_i32().unwrap();
    assert!((604_790..=604_800).contains(&left), "seconds left: {left}");
    assert_eq!(r.read_i32(), Some(1), "allowed for the class");

    henna::handle_remove(&mut world, 1, PREMIUM_DYE_ID);
    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots, [None; 4]);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .adena(),
        5000,
        "the premium slot of a non-premium account costs nothing to clear"
    );
    assert_eq!(option_skill(&world, 3001, 21358), None);
    assert_eq!(option_skill(&world, 3001, 21402), None);
    assert_eq!(duration_var(&world, 3001, 4), None);
}

/// The premium slot needs a second class: below it the draw is refused with
/// only an `ActionFailed`.
#[test]
fn a_premium_dye_needs_a_second_class() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    world.data.hennas.insert_for_test(premium_dye());
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, WARRIOR);
    give_item(&mut world, 3001, 9001, DYE_ITEM, 5);
    drain(&mut rx);

    henna::handle_equip(&mut world, 1, PREMIUM_DYE_ID);

    let slots = |world: &World| world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots(&world), [None; 4]);
    assert_eq!(count_of_item(&world, 3001, DYE_ITEM), 5, "no dye is taken");
    let opcodes: Vec<u8> = drain(&mut rx).iter().map(|p| p[0]).collect();
    assert_eq!(opcodes, [server_packets::opcodes::ACTION_FAIL]);

    // The class is all that was missing.
    set_class(&mut world, 3001, GLADIATOR);
    henna::handle_equip(&mut world, 1, PREMIUM_DYE_ID);
    assert_eq!(slots(&world), [None, None, None, Some(PREMIUM_DYE_ID)]);
    assert_eq!(count_of_item(&world, 3001, DYE_ITEM), 4);
}

/// `addHenna`'s slot rules: a regular dye never takes the 4th slot, and a
/// premium one never the first three — unless `EnableAnyHennaAtPremiumSlot`.
#[test]
fn add_henna_keeps_the_premium_slot_for_premium_dyes() {
    let (mut world, ..) = cast_test_world();
    install_second_class(&mut world);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, GLADIATOR);
    world
        .objects
        .get_component_mut::<HennaSlots>(&3001)
        .unwrap()
        .0 = [Some(DYE_ID), Some(DYE_ID), Some(DYE_ID), None];

    assert!(!henna::add_henna(&mut world, 1, 3001, &test_dye()));
    world.cfg.premium.henna_slot_all_dyes = true;
    assert!(henna::add_henna(&mut world, 1, 3001, &test_dye()));
    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots[3], Some(DYE_ID));

    world.cfg.premium.henna_slot_all_dyes = false;
    world
        .objects
        .get_component_mut::<HennaSlots>(&3001)
        .unwrap()
        .0 = [None; 4];
    assert!(henna::add_henna(&mut world, 1, 3001, &premium_dye()));
    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots, [None, None, None, Some(PREMIUM_DYE_ID)]);
}

/// `restoreHenna` leaves out a timed dye whose `HennaDuration<slot>` has
/// passed; one with time left, or with no variable at all, is worn.
#[test]
fn restore_drops_an_expired_timed_dye() {
    let mut hennas = data::henna_data::HennaData::empty();
    hennas.insert_for_test(premium_dye());
    let now = commons::util::now_millis();
    let restore = |expiry: Option<i64>| {
        let mut vars = data::model::components::player::PlayerVariables::default();
        if let Some(e) = expiry {
            vars.set_long("HennaDuration4", e);
        }
        data::model::components::skills::HennaSlots::restore_slots(
            &hennas,
            &[(4, PREMIUM_DYE_ID)],
            &vars,
            now,
        )[3]
    };
    assert_eq!(restore(Some(now - 1)), None);
    assert_eq!(restore(Some(now + 1_000)), Some(PREMIUM_DYE_ID));
    assert_eq!(restore(None), Some(PREMIUM_DYE_ID));
}

/// The timed dye's `HennaDurationTask`: armed at the draw for the dye's full
/// time — 28 days for 40320 minutes, which Java's `int` arithmetic sends to
/// the past — and taking the dye and its skills off when it fires, with no
/// refund (Java delays the task by the absolute expiry, so it never runs).
#[test]
fn a_timed_dye_comes_off_at_its_expiry() {
    let (mut world, ..) = cast_test_world();
    install_second_class(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, GLADIATOR);
    let dye = Henna {
        duration: 40320,
        cancel_count: 1,
        ..premium_dye()
    };
    world.data.hennas.insert_for_test(dye.clone());
    assert!(henna::add_henna(&mut world, 1, 3001, &dye));
    let expiries: Vec<u64> = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter(|(_, t)| {
            matches!(
                t,
                crate::game_loop::scheduler::ScheduledTask::HennaExpire {
                    object_id: 3001,
                    slot: 4,
                    dye_id: PREMIUM_DYE_ID,
                    ..
                }
            )
        })
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        expiries,
        vec![world.tick + data::model::ticks::ms_to_ticks(40_320i64 * 60_000)],
        "due in 28 days"
    );
    drain(&mut rx);

    world.tick = expiries[0];
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots, [None; 4]);
    assert_eq!(option_skill(&world, 3001, 21358), None);
    assert_eq!(duration_var(&world, 3001, 4), None);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::THE_SYMBOL_HAS_BEEN_DELETED
    ));
    assert!(
        !has_sm(&out, server_packets::sm_ids::YOU_HAVE_EARNED_S2_S1_S),
        "an expired dye gives nothing back"
    );
}

/// A task whose draw is gone does nothing: the dye was taken off and drawn
/// again, so `HennaDuration4` names another expiry.
#[test]
fn a_stale_dye_task_does_nothing() {
    let (mut world, ..) = cast_test_world();
    install_second_class(&mut world);
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    set_class(&mut world, 3001, GLADIATOR);
    assert!(henna::add_henna(&mut world, 1, 3001, &premium_dye()));
    let expiry = duration_var(&world, 3001, 4).unwrap();
    henna::henna_expired(&mut world, 3001, 4, PREMIUM_DYE_ID, expiry - 1);
    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots[3], Some(PREMIUM_DYE_ID), "another draw's task");
    henna::henna_expired(&mut world, 3001, 4, PREMIUM_DYE_ID, expiry);
    let slots = world.objects.get_component::<HennaSlots>(&3001).unwrap().0;
    assert_eq!(slots[3], None, "this draw's task");
}

/// The premium dye's time left, in seconds: past ~24.8 days Java's `int`
/// cast of the milliseconds wraps; the port divides first.
#[test]
fn premium_time_left_does_not_wrap() {
    const NOW: i64 = 1_700_000_000_000;
    assert_eq!(henna::seconds_left(NOW + 28 * 86_400_000, NOW), 2_419_200);
    assert_eq!(henna::seconds_left(NOW + 1_999, NOW), 1);
    assert_eq!(henna::seconds_left(NOW - 5_000, NOW), 0);
}
