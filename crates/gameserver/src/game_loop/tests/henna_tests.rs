use super::*;

use crate::data::henna_data::Henna;
use crate::data::item_data::kinds::{CrystalType, EtcItemType, ItemHandler, ItemKind};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::henna;
use crate::model::components::skills::{HennaSlots, SkillBook};
use crate::model::components::stats::BaseStats;
use crate::model::inventory::Inventory;

const DYE_ITEM: i32 = 4445;
const DYE_ID: i32 = 1;

pub(super) fn etc_template(item_id: i32, name: &str) -> ItemTemplate {
    ItemTemplate {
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
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        gear_score: 0,
        is_magic_weapon: false,
        is_appearanceable: false,
    }
}

/// A dye giving STR +5 / CON -2, allowed for class level 1, with an L-Coin
/// price and one granted skill.
const DYE_SKILL: i32 = 83017;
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
        wear_count: 3,
        wear_fee: 1000,
        l2coin_fee: 10,
        cancel_count: 1,
        cancel_fee: 500,
        cancel_l2coin_fee: 4,
        skills: vec![(DYE_SKILL, 2)],
        wear_classes: vec![1],
        duration: -1,
    }
}

/// The dye stack and the adena stack [`give_dyes_and_adena`] hands out.
const DYE_OBJ: i32 = 9001;
const ADENA_OBJ: i32 = 9002;

/// Install a level-1 class (class 0 in SECOND_CLASS_GROUP → 2 slots), the
/// test dye, its dye item + adena + L-Coin templates, and a live id pool.
fn install(world: &mut World) {
    world.id_pool = 0x4000_0000..0x4000_0100;
    world
        .data
        .categories
        .insert_for_test("SECOND_CLASS_GROUP", &[0]);
    install_items(world);
}

fn install_items(world: &mut World) {
    world.data.hennas.insert_for_test(test_dye());
    world
        .data
        .item_data
        .insert_for_test(etc_template(DYE_ITEM, "Dye"));
    world
        .data
        .item_data
        .insert_for_test(etc_template(ADENA_ID, "Adena"));
    world
        .data
        .item_data
        .insert_for_test(etc_template(LCOIN_ID, "L-Coin"));
}

fn give_dyes_and_adena(world: &mut World) {
    give_item(world, 3001, DYE_OBJ, DYE_ITEM, 5);
    give_item(world, 3001, ADENA_OBJ, ADENA_ID, 5000);
}

fn str_of(world: &World, oid: i32) -> i32 {
    world.objects.get_component::<BaseStats>(&oid).unwrap().str_
}
fn con_of(world: &World, oid: i32) -> i32 {
    world.objects.get_component::<BaseStats>(&oid).unwrap().con
}
fn slot(world: &World, i: usize) -> Option<i32> {
    world.objects.get_component::<HennaSlots>(&3001).unwrap().0[i]
}
fn skill_level(world: &World, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&3001)
        .unwrap()
        .0
        .get(&id)
        .copied()
}

/// The `NewHennaEquip` / `NewHennaUnequip` answer: `(slot, rest of the body)`.
fn new_henna_result(out: &[Vec<u8>], sub: i16) -> Vec<u8> {
    out.iter()
        .find(|p| is_ex(p, sub))
        .unwrap_or_else(|| panic!("ex 0x{sub:X} sent"))[3..]
        .to_vec()
}

fn equip(world: &mut World, slot: i32, cost: i32) {
    henna::handle_new_henna_equip(world, 1, slot, DYE_OBJ, cost);
}

/// Drawing a dye folds its stat bonus into the base stats, consumes the dyes +
/// the adena fee, fills the asked slot, grants the dye's skill, and answers
/// `NewHennaEquip(slot, dye, true)` + UserInfo.
#[test]
fn equip_henna_changes_stats_and_consumes() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    let (str0, con0) = (str_of(&world, 3001), con_of(&world, 3001));
    drain(&mut rx);

    equip(&mut world, 2, ADENA_ID);

    assert_eq!(str_of(&world, 3001), str0 + 5, "STR gained the dye bonus");
    assert_eq!(con_of(&world, 3001), con0 - 2, "CON took the dye penalty");
    assert_eq!(slot(&world, 0), None);
    assert_eq!(slot(&world, 1), Some(DYE_ID), "the asked slot is filled");
    assert_eq!(skill_level(&world, DYE_SKILL), Some(2), "the dye skill");
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(DYE_ITEM), 2, "3 dyes consumed");
    assert_eq!(inv.adena(), 4000, "1000 adena fee paid");
    let out = drain(&mut rx);
    let mut want = vec![2u8];
    want.extend(DYE_ID.to_le_bytes());
    want.push(1);
    assert_eq!(
        new_henna_result(&out, server_packets::opcodes::EX_NEW_HENNA_EQUIP),
        want
    );
    assert!(has_opcode(
        &out,
        crate::network::user_info::OPCODE_USER_INFO
    ));
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_HAVE_SPENT_S1_ADENA
    ));
}

/// Naming L-Coin as the cost item charges the L-Coin fee instead of adena,
/// and a purse with no adena at all still passes the gate on L-Coin.
#[test]
fn equip_henna_can_be_paid_in_l_coin() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_item(&mut world, 3001, DYE_OBJ, DYE_ITEM, 5);
    give_item(&mut world, 3001, 9003, LCOIN_ID, 50);
    drain(&mut rx);

    equip(&mut world, 1, LCOIN_ID);

    assert_eq!(slot(&world, 0), Some(DYE_ID));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(LCOIN_ID), 40, "the L-Coin fee");
    assert_eq!(inv.count_of(DYE_ITEM), 2);
}

/// Removing a dye reverts the stats, charges the cancel fee, refunds the
/// cancel count of dyes, drops the dye skill and answers
/// `NewHennaUnequip(slot, 1)`.
#[test]
fn remove_henna_reverts_and_refunds() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    let (str0, con0) = (str_of(&world, 3001), con_of(&world, 3001));
    equip(&mut world, 1, ADENA_ID);
    drain(&mut rx);

    henna::handle_new_henna_unequip(&mut world, 1, 1, ADENA_ID);

    assert_eq!(str_of(&world, 3001), str0, "STR reverted");
    assert_eq!(con_of(&world, 3001), con0, "CON reverted");
    assert_eq!(slot(&world, 0), None, "slot cleared");
    assert_eq!(
        skill_level(&world, DYE_SKILL),
        None,
        "the dye skill is gone"
    );
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    // Left after equip: 2 dyes; remove refunds cancel_count (1) → 3.
    assert_eq!(inv.count_of(DYE_ITEM), 3, "cancel count refunded");
    // After equip: 4000 adena; remove charges cancel_fee 500 → 3500.
    assert_eq!(inv.adena(), 3500, "cancel fee charged");
    let out = drain(&mut rx);
    assert!(has_sm(&out, server_packets::sm_ids::PATTERN_WAS_DELETED));
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_HAVE_OBTAINED_S1_X_S2
    ));
    assert_eq!(
        new_henna_result(&out, server_packets::opcodes::EX_NEW_HENNA_UNEQUIP),
        vec![1, 1]
    );
}

/// A cancel fee the purse cannot cover keeps the dye on, with Java's
/// "not enough adena to register" line and a failed `NewHennaUnequip`.
#[test]
fn remove_henna_without_the_fee_is_refused() {
    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_item(&mut world, 3001, DYE_OBJ, DYE_ITEM, 5);
    give_item(&mut world, 3001, ADENA_OBJ, ADENA_ID, 1200);
    equip(&mut world, 1, ADENA_ID);
    drain(&mut rx);

    henna::handle_new_henna_unequip(&mut world, 1, 1, ADENA_ID);

    assert_eq!(slot(&world, 0), Some(DYE_ID), "still worn");
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA_TO_REGISTER_THE_ITEM
    ));
    assert_eq!(
        new_henna_result(&out, server_packets::opcodes::EX_NEW_HENNA_UNEQUIP),
        vec![1, 0]
    );
}

/// A base-class character (no henna slots) is refused with "You cannot make a
/// pattern".
#[test]
fn base_class_has_no_henna_slots() {
    let (mut world, ..) = cast_test_world();
    // No SECOND_CLASS_GROUP membership → class 0 stays level 0 → 0 slots.
    world.id_pool = 0x4000_0000..0x4000_0100;
    install_items(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    let str0 = str_of(&world, 3001);
    drain(&mut rx);

    equip(&mut world, 1, ADENA_ID);

    assert_eq!(str_of(&world, 3001), str0, "no stat change");
    assert!(slot(&world, 0).is_none(), "no slot filled");
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_CANNOT_MAKE_A_PATTERN
    ));
}

/// The dye's stat bonus and skill survive a reload: `from_char` folds a stored
/// dye back into the base stats and re-grants its skill.
#[test]
fn stored_henna_folds_into_base_stats_on_load() {
    let (mut world, ..) = cast_test_world();
    world.data.hennas.insert_for_test(test_dye());
    let mut chr = dummy_char(3002, "Reload");
    chr.hennas = vec![(4, DYE_ID)]; // the fourth slot
    let bundle = Player::from_char(&world.data, &chr);
    // template class-0 base_str 40 (+5 dye), base_con 43 (-2 dye).
    assert_eq!(bundle.base_stats.str_, 45);
    assert_eq!(bundle.base_stats.con, 41);
    assert_eq!(bundle.henna.0[3], Some(DYE_ID));
    assert_eq!(bundle.skills.0.get(&DYE_SKILL), Some(&2));
}

/// Essence's dyes carry no `<duration>`: every one is permanent.
#[test]
fn dist_dyes_are_permanent() {
    let hennas = crate::data::henna_data::HennaData::load_from(crate::data::DIST_GAME);
    assert!(hennas.list_for_class(0).iter().all(|h| h.duration == -1));
}

/// The Essence draw window drops the class flag and duration (the wear count
/// becomes an int), and the remove window is an empty body.
#[test]
fn draw_and_remove_windows_carry_the_essence_fields() {
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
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
    assert_eq!(r.read_i32_array::<3>(), Some([DYE_ID, DYE_ITEM, 3]));
    assert_eq!(r.read_i64(), Some(1000));
    assert_eq!(r.remaining(), 0);

    henna::handle_remove_list(&mut world, 1);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[..] == [server_packets::opcodes::HENNA_UNEQUIP_LIST]),
        "HennaRemoveList is the bare opcode"
    );
}

/// `HennaInfo` writes LUC and CHA as 0 after WIT, and `3 - empty slots` for
/// the slot count: a level-1 class has 2 slots, one worn → 2.
#[test]
fn henna_info_writes_luc_cha_and_the_slot_count() {
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    equip(&mut world, 1, ADENA_ID);
    drain(&mut rx);

    henna::send_henna_info(&world, 1, 3001);

    let out = drain(&mut rx);
    let info = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_INFO)
        .expect("HennaInfo");
    let mut r = PacketReader::new(&info[1..]);
    r.read_bytes(6 * 2); // INT … WIT
    assert_eq!(r.read_i16(), Some(0), "LUC");
    assert_eq!(r.read_i16(), Some(0), "CHA");
    assert_eq!(r.read_i32(), Some(2), "3 - 1 empty slot");
    assert_eq!(r.read_i32_array::<3>(), Some([1, DYE_ID, 1]));
}

/// `NewHennaList` lists all four slots; only the fourth (the available-slot
/// count) has its "locked" byte clear.
#[test]
fn new_henna_list_writes_four_slots() {
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    equip(&mut world, 1, ADENA_ID);
    drain(&mut rx);

    henna::handle_new_henna_list(&mut world, 1);

    let out = drain(&mut rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_NEW_HENNA_LIST))
        .expect("NewHennaList");
    let mut r = PacketReader::new(&pkt[3..]);
    assert_eq!(r.read_u8(), Some(0), "send type");
    r.read_bytes(2 * 4 + 4); // daily step/count, resets, reset items
    assert_eq!(r.read_i32(), Some(4));
    let mut rows = Vec::new();
    for _ in 0..4 {
        let dye = r.read_i32().unwrap();
        r.read_i32(); // poten
        rows.push((dye, r.read_u8().unwrap()));
        r.read_bytes(2 + 4 + 2 * 4);
    }
    assert_eq!(rows, vec![(DYE_ID, 1), (0, 1), (0, 1), (0, 0)]);
    assert_eq!(r.remaining(), 0);
}

/// The previews are `getX() ± henna.getBaseStats(X)`, this dye's own bonus:
/// drawing the WIT +1 dye moves only WIT, removing the worn STR +5 / CON -2
/// dye takes its own bonus back off.
#[test]
fn dye_previews_use_the_previewed_dye() {
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    world.data.hennas.insert_for_test(Henna {
        dye_id: DYE_ID + 1,
        dye_item_id: DYE_ITEM + 1,
        str_: 0,
        con: 0,
        wit: 1,
        ..test_dye()
    });
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    equip(&mut world, 1, ADENA_ID);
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
        ((str_, str_ as i16), (con, con as i16))
    );
    assert_eq!(draw.len(), 1 + header + 6 * 6 + 4, "the trailing int");

    henna::handle_new_henna_unequip_info(&mut world, 1, DYE_ID);
    let out = drain(&mut rx);
    let remove = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_UNEQUIP_INFO)
        .expect("HennaItemRemoveInfo");
    assert_eq!(
        columns(remove, header),
        ((str_, (str_ - 5) as i16), (con, (con + 2) as i16))
    );
    let mut r = PacketReader::new(&remove[1 + header + 8 * 6..]);
    assert_eq!(r.read_i32(), Some(-60_000), "duration × 60000");

    // A dye the player does not wear is refused.
    henna::handle_new_henna_unequip_info(&mut world, 1, DYE_ID + 1);
    let out = drain(&mut rx);
    assert!(has_opcode(&out, server_packets::opcodes::ACTION_FAIL));
    assert!(!has_opcode(
        &out,
        server_packets::opcodes::HENNA_UNEQUIP_INFO
    ));
}

/// `HENNA_SLOTS_AVAILABLE` +1 (Expanded Potential of Dyes, 45269) past the
/// first class: four worn dyes still leave one empty slot, HennaInfo writes
/// `3 - 1`, NewHennaList unlocks the fourth row, and the fifth slot, which
/// Java's four-slot array throws on, is refused.
#[test]
fn an_extra_henna_slot_opens_a_fifth_that_cannot_be_drawn() {
    use crate::model::components::stats::StatModifiers;
    use crate::model::stats::Stat;
    use commons::network::PacketReader;

    let (mut world, ..) = cast_test_world();
    install(&mut world);
    world
        .data
        .categories
        .insert_for_test("THIRD_CLASS_GROUP", &[0]);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_dyes_and_adena(&mut world);
    world
        .objects
        .add_components(&3001, HennaSlots([Some(DYE_ID); 4]));
    world
        .objects
        .get_component_mut::<StatModifiers>(&3001)
        .unwrap()
        .add
        .insert(Stat::HennaSlotsAvailable, 1.0);
    drain(&mut rx);

    henna::send_henna_info(&world, 1, 3001);
    henna::handle_new_henna_list(&mut world, 1);
    let out = drain(&mut rx);
    let info = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::HENNA_INFO)
        .expect("HennaInfo");
    let mut r = PacketReader::new(&info[1..]);
    r.read_bytes(8 * 2);
    assert_eq!(r.read_i32(), Some(2), "3 - 1 empty slot");
    let list = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_NEW_HENNA_LIST))
        .expect("NewHennaList");
    let mut r = PacketReader::new(&list[3..]);
    r.read_bytes(1 + 2 * 4 + 4);
    assert_eq!(r.read_i32(), Some(4));
    let mut locks = Vec::new();
    for _ in 0..4 {
        r.read_bytes(8);
        locks.push(r.read_u8().unwrap());
        r.read_bytes(2 + 4 + 2 * 4);
    }
    assert_eq!(locks, vec![1, 1, 1, 1], "no row is the fifth");

    equip(&mut world, 5, ADENA_ID);
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(DYE_ITEM), 5, "nothing spent");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_MAKE_A_PATTERN
    ));
}

// --- dye potentials ---------------------------------------------------------

mod potentials {
    use super::*;
    use crate::model::components::player::{
        DYE_POTENTIAL_DAILY_COUNT, DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET,
    };
    use crate::model::components::skills::{HennaPoten, HennaPotentials};
    use commons::network::PacketReader;

    const PLAYER: i32 = 9851;
    /// Hidden Power Booster, step 1's fee item.
    const BOOSTER: i32 = 97147;
    /// Potential Enchantment Count Reset Ticket - Imprint.
    const RESET_TICKET: i32 = 101504;
    const LCOIN: i32 = 91663;

    /// The dist's items, skills and potentials, and an online player holding
    /// `items`.
    fn poten_world(items: &[(i32, i64)]) -> (World, UnboundedReceiver<bytes::Bytes>) {
        let (mut world, ..) = admin_world();
        world.data.item_data = crate::data::dist::items_owned();
        world.data.skill_data = crate::data::dist::skills_owned();
        world.data.henna_potential =
            crate::data::henna_potential_data::HennaPotentialData::load_from(
                crate::data::DIST_GAME,
                &world.data.item_data,
            );
        world.id_pool = 0x4100_0000..0x4100_0200;
        let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
        for &(item_id, count) in items {
            inventory::add_inventory_item(&mut world, PLAYER, item_id, count).unwrap();
        }
        drain(&mut rx);
        (world, rx)
    }

    fn poten(world: &World, slot: usize) -> HennaPoten {
        world
            .objects
            .get_component::<HennaPotentials>(&PLAYER)
            .copied()
            .unwrap_or_default()
            .0[slot - 1]
    }

    fn set_poten(world: &mut World, slot: usize, p: HennaPoten) {
        let mut all = world
            .objects
            .get_component::<HennaPotentials>(&PLAYER)
            .copied()
            .unwrap_or_default();
        all.0[slot - 1] = p;
        world.objects.add_components(&PLAYER, all);
    }

    fn count_of(world: &World, item_id: i32) -> i64 {
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .count_of(item_id)
    }

    fn skill_level(world: &World, id: i32) -> Option<i32> {
        world
            .objects
            .get_component::<SkillBook>(&PLAYER)
            .unwrap()
            .0
            .get(&id)
            .copied()
    }

    fn var(world: &World, key: &str) -> Option<i32> {
        crate::game_loop::helpers::player_var(world, PLAYER, key).and_then(|v| v.parse().ok())
    }

    fn ex_body(out: &[Vec<u8>], sub: i16) -> &[u8] {
        &out.iter()
            .find(|p| is_ex(p, sub))
            .unwrap_or_else(|| panic!("ex packet {sub:#x}"))[3..]
    }

    fn select(world: &mut World, slot: u8, poten_id: i32) {
        let mut b = vec![slot];
        b.extend(poten_id.to_le_bytes());
        henna::handle_poten_select(world, 1, &b);
    }

    fn enchant(world: &mut World, slot: u8, cost_item: i32) {
        let mut b = vec![slot];
        b.extend(cost_item.to_le_bytes());
        henna::handle_poten_enchant(world, 1, &b);
    }

    fn openslot(world: &mut World, slot: i32, step: i32) {
        let b: Vec<u8> = [slot, step, ADENA_ID]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        henna::handle_openslot(world, 1, &b);
    }

    /// `(slot, level, exp, daily step, daily count, active step, success)`
    /// of `NewHennaPotenEnchant`.
    fn enchant_reply(out: &[Vec<u8>]) -> (u8, i16, i32, i16, i16, i16, u8) {
        let mut r = PacketReader::new(ex_body(
            out,
            server_packets::opcodes::EX_NEW_HENNA_POTEN_ENCHANT,
        ));
        (
            r.read_u8().unwrap(),
            r.read_i16().unwrap(),
            r.read_i32().unwrap(),
            r.read_i16().unwrap(),
            r.read_i16().unwrap(),
            r.read_i16().unwrap(),
            r.read_u8().unwrap(),
        )
    }

    /// A slot takes only its own potentials; its skill waits for a step.
    /// An enchant that levels the slot grants the skill at the step below
    /// (the exp is not full), and unlocking a step costs nothing.
    #[test]
    fn select_enchant_and_unlock_a_potential() {
        let (mut world, mut rx) = poten_world(&[(BOOSTER, 3), (ADENA_ID, 100_000)]);

        // Potential 4 is slot 2's.
        select(&mut world, 1, 4);
        let out = drain(&mut rx);
        let b = ex_body(&out, server_packets::opcodes::EX_NEW_HENNA_POTEN_SELECT);
        assert_eq!(
            b,
            [&[1u8][..], &4i32.to_le_bytes(), &0i16.to_le_bytes(), &[0]].concat()
        );
        assert_eq!(poten(&world, 1).poten_id, 0);

        select(&mut world, 1, 1);
        let out = drain(&mut rx);
        let b = ex_body(&out, server_packets::opcodes::EX_NEW_HENNA_POTEN_SELECT);
        assert_eq!(b[b.len() - 1], 1, "accepted");
        assert_eq!(poten(&world, 1).poten_id, 1);
        assert_eq!(
            skill_level(&world, 83001),
            None,
            "level 1 has no active step"
        );

        // 19 of level 1's 20 exp; a roll under 60 adds 1.
        let p1 = poten(&world, 1);
        set_poten(
            &mut world,
            1,
            HennaPoten {
                enchant_exp: 19,
                ..p1
            },
        );
        world.force_roll(0);
        enchant(&mut world, 1, BOOSTER);
        let out = drain(&mut rx);
        assert_eq!(enchant_reply(&out), (1, 2, 0, 1, 19, 1, 1));
        assert_eq!(skill_level(&world, 83001), Some(1));
        assert_eq!(
            (count_of(&world, BOOSTER), count_of(&world, ADENA_ID)),
            (2, 90_000)
        );
        assert_eq!(var(&world, DYE_POTENTIAL_DAILY_COUNT), Some(19));
        let skill_list = crate::game_loop::helpers::skill_list_packet(&world, PLAYER, 0).unwrap();
        assert!(out.contains(&skill_list));

        // A fee item the step does not take is refused before anything goes.
        enchant(&mut world, 1, ADENA_ID);
        assert!(drain(&mut rx).is_empty());

        // Steps unlock one at a time, for free.
        openslot(&mut world, 1, 3);
        let out = drain(&mut rx);
        let b = ex_body(&out, server_packets::opcodes::EX_NEW_HENNA_POTEN_OPENSLOT);
        assert_eq!(
            b,
            [0, 1, 3, 1]
                .iter()
                .flat_map(|v: &i32| v.to_le_bytes())
                .collect::<Vec<_>>()
        );
        assert!(
            out.iter()
                .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
        );
        openslot(&mut world, 1, 2);
        let out = drain(&mut rx);
        let b = ex_body(&out, server_packets::opcodes::EX_NEW_HENNA_POTEN_OPENSLOT);
        assert_eq!(
            b,
            [1, 1, 2, 1]
                .iter()
                .flat_map(|v: &i32| v.to_le_bytes())
                .collect::<Vec<_>>()
        );
        assert_eq!(poten(&world, 1).unlock_slot, 2);
        assert_eq!(count_of(&world, ADENA_ID), 90_000);
    }

    /// At level 30 the exp tops out at 2500 and the step reads full, but the
    /// skill keeps its level until the next re-apply; past that the window
    /// answers without charging.
    #[test]
    fn the_top_level_caps_the_exp() {
        let (mut world, mut rx) = poten_world(&[(BOOSTER, 3), (ADENA_ID, 100_000)]);
        set_poten(
            &mut world,
            2,
            HennaPoten {
                slot_position: 2,
                poten_id: 4,
                enchant_level: 30,
                enchant_exp: 2499,
                unlock_slot: 30,
            },
        );
        world.force_roll(999_999); // the last bucket: +5
        enchant(&mut world, 2, BOOSTER);
        assert_eq!(enchant_reply(&drain(&mut rx)), (2, 30, 2500, 1, 19, 30, 1));
        assert_eq!(poten(&world, 2).enchant_exp, 2500);
        assert_eq!(skill_level(&world, 83004), None, "not re-applied");

        enchant(&mut world, 2, BOOSTER);
        assert_eq!(enchant_reply(&drain(&mut rx)), (2, 30, 2500, 1, 19, 30, 1));
        assert_eq!(count_of(&world, BOOSTER), 2, "the full slot costs nothing");

        // The next re-apply lands the full step.
        select(&mut world, 2, 4);
        assert_eq!(skill_level(&world, 83004), Some(30));
    }

    /// An empty count refuses the enchant; a reset item refills it to step 1's
    /// 20 and counts the reset; the daily reset clears the count, not the
    /// resets.
    #[test]
    fn the_daily_count_and_its_resets() {
        let (mut world, mut rx) =
            poten_world(&[(BOOSTER, 1), (ADENA_ID, 100_000), (RESET_TICKET, 1)]);
        crate::game_loop::helpers::set_player_var_int(
            &mut world,
            PLAYER,
            DYE_POTENTIAL_DAILY_COUNT,
            0,
        );
        enchant(&mut world, 1, BOOSTER);
        assert!(drain(&mut rx).is_empty());
        assert_eq!(count_of(&world, BOOSTER), 1);

        let reset = |world: &mut World, id: i32| {
            henna::handle_enchant_reset(world, 1, &id.to_le_bytes());
        };
        reset(&mut world, BOOSTER); // not a reset item
        assert!(drain(&mut rx).is_empty());

        reset(&mut world, RESET_TICKET);
        let out = drain(&mut rx);
        assert_eq!(
            ex_body(
                &out,
                server_packets::opcodes::EX_NEW_HENNA_POTEN_ENCHANT_RESET
            ),
            [1]
        );
        let list = ex_body(&out, server_packets::opcodes::EX_NEW_HENNA_LIST);
        let mut r = PacketReader::new(list);
        assert_eq!(
            (
                r.read_u8(),
                r.read_i16(),
                r.read_i16(),
                r.read_i16(),
                r.read_i16()
            ),
            (Some(1), Some(1), Some(20), Some(2), Some(-1)),
            "send type 1, step 1, 20 tries, reset count + 1"
        );
        assert_eq!(r.read_i32(), Some(3), "the three reset items");
        assert_eq!(count_of(&world, RESET_TICKET), 0);
        assert_eq!(var(&world, DYE_POTENTIAL_DAILY_COUNT), Some(20));
        assert_eq!(
            var(&world, DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET),
            Some(1)
        );

        reset(&mut world, LCOIN);
        assert!(has_sm(
            &drain(&mut rx),
            server_packets::sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION
        ));

        henna::reset_daily_henna_pattern(&mut world);
        assert_eq!(var(&world, DYE_POTENTIAL_DAILY_COUNT), None);
        assert_eq!(
            var(&world, DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET),
            Some(1)
        );
    }

    /// Each enchant counts toward the `enchanthenna` missions (1520 daily,
    /// 1521 weekly).
    #[test]
    fn an_enchant_counts_toward_the_hidden_power_missions() {
        use crate::model::components::player::DailyMissions;
        let (mut world, mut rx) = poten_world(&[(BOOSTER, 2), (ADENA_ID, 100_000)]);
        world.data.daily_missions =
            crate::data::daily_mission_data::DailyMissionData::load_from(crate::data::DIST_GAME, 0);
        world.force_roll(0);
        enchant(&mut world, 1, BOOSTER);
        drain(&mut rx);
        let progress = |world: &World, id: i32| {
            world
                .objects
                .get_component::<DailyMissions>(&PLAYER)
                .and_then(|d| d.0.get(&id))
                .map(|e| e.progress)
        };
        assert_eq!(
            (progress(&world, 1520), progress(&world, 1521)),
            (Some(1), Some(1))
        );
    }

    /// `restoreDyePoten` fills the slots from the front with whatever rows
    /// there are; the rest are numbered by index. Two slots that end up
    /// sharing a number store as one row, the later — Java's `REPLACE`s.
    #[test]
    fn stored_rows_fill_from_the_front() {
        let p = HennaPotentials::from_rows(&[(3, 9, 4, 7, 2)]);
        assert_eq!(
            p.0.map(|s| (s.slot_position, s.poten_id)),
            [(3, 9), (2, 0), (3, 0), (4, 0)]
        );
        assert_eq!(
            p.rows(),
            vec![(2, 0, 1, 0, 1), (3, 0, 1, 0, 1), (4, 0, 1, 0, 1)]
        );
    }
}

// --- composition --------------------------------------------------------------

mod composition {
    use super::*;
    use crate::data::henna_combination_data::HennaCombinationData;
    use commons::network::PacketReader;

    const PLAYER: i32 = 9861;
    /// STR Pattern <STR +1> → <STR +2> at 50%, for one 96623 and 400000 adena.
    const STR_1: i32 = 337;
    const STR_2: i32 = 338;
    const MATERIAL: i32 = 96623;

    fn compose_world(items: &[(i32, i64)]) -> (World, UnboundedReceiver<bytes::Bytes>) {
        let (mut world, ..) = admin_world();
        world.data.item_data = crate::data::dist::items_owned();
        world.data.hennas = crate::data::henna_data::HennaData::load_from(crate::data::DIST_GAME);
        world.data.henna_combination = HennaCombinationData::load_from(crate::data::DIST_GAME);
        world.id_pool = 0x4100_0000..0x4100_0200;
        let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
        world
            .objects
            .add_components(&PLAYER, HennaSlots([Some(STR_1), None, None, None]));
        for &(item_id, count) in items {
            inventory::add_inventory_item(&mut world, PLAYER, item_id, count).unwrap();
        }
        drain(&mut rx);
        (world, rx)
    }

    fn count_of(world: &World, item_id: i32) -> i64 {
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .count_of(item_id)
    }

    fn compose(world: &mut World, slot: i32, one: i32, two: i32) {
        let b: Vec<u8> = [slot, one, two]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        henna::handle_compose(world, 1, &b);
    }

    fn compose_reply(out: &[Vec<u8>]) -> Vec<u8> {
        out.iter()
            .find(|p| is_ex(p, server_packets::opcodes::EX_NEW_HENNA_COMPOSE))
            .expect("NewHennaPotenCompose")[3..]
            .to_vec()
    }

    fn reply(dye: i32, item: i32, success: bool) -> Vec<u8> {
        [
            &dye.to_le_bytes()[..],
            &item.to_le_bytes(),
            &[success as u8],
        ]
        .concat()
    }

    fn dye(world: &World) -> Option<i32> {
        world
            .objects
            .get_component::<HennaSlots>(&PLAYER)
            .unwrap()
            .0[0]
    }

    /// `Rnd.get(0, 100) <= 50` composes; above it the failure dye is the
    /// same one, so the slot stays. Either way the fee is spent and the
    /// panel resent.
    #[test]
    fn a_composition_succeeds_or_fails_on_its_chance() {
        let (mut world, mut rx) = compose_world(&[(MATERIAL, 2), (ADENA_ID, 1_000_000)]);
        let material = item_oid(&world, PLAYER, MATERIAL);

        world.force_roll(51);
        compose(&mut world, 1, -1, material);
        let out = drain(&mut rx);
        assert_eq!(compose_reply(&out), reply(STR_1, -1, false));
        assert!(
            out.iter()
                .any(|p| is_ex(p, server_packets::opcodes::EX_NEW_HENNA_LIST))
        );
        assert_eq!(dye(&world), Some(STR_1));
        assert_eq!(
            (count_of(&world, MATERIAL), count_of(&world, ADENA_ID)),
            (1, 600_000)
        );

        world.force_roll(50);
        compose(&mut world, 1, -1, material);
        assert_eq!(compose_reply(&drain(&mut rx)), reply(STR_2, -1, true));
        assert_eq!(dye(&world), Some(STR_2));
        assert_eq!(
            (count_of(&world, MATERIAL), count_of(&world, ADENA_ID)),
            (0, 200_000)
        );
    }

    /// Short of the commission, or of the material, the dye answers a
    /// failure and nothing is spent; an empty slot answers nothing.
    #[test]
    fn a_composition_short_of_its_fee_spends_nothing() {
        let (mut world, mut rx) = compose_world(&[(MATERIAL, 1), (ADENA_ID, 399_999)]);
        compose(&mut world, 1, -1, -1);
        assert_eq!(compose_reply(&drain(&mut rx)), reply(STR_1, -1, false));
        assert_eq!(
            (count_of(&world, MATERIAL), count_of(&world, ADENA_ID)),
            (1, 399_999)
        );

        let (mut world, mut rx) = compose_world(&[(ADENA_ID, 1_000_000)]);
        compose(&mut world, 1, -1, -1);
        assert_eq!(compose_reply(&drain(&mut rx)), reply(STR_1, -1, false));
        assert_eq!(count_of(&world, ADENA_ID), 1_000_000);

        compose(&mut world, 2, -1, -1);
        assert!(drain(&mut rx).is_empty());
    }

    /// The prob list carries each worn dye's second items and chances × 100,
    /// headed by `available - empty`: at base class that is all four slots,
    /// however few dyes follow. STR +1 has two compositions.
    #[test]
    fn the_prob_list_lists_the_worn_dyes() {
        let (mut world, mut rx) = compose_world(&[]);
        henna::handle_compose_prob_list(&mut world, 1);
        let out = drain(&mut rx);
        let pkt = out
            .iter()
            .find(|p| is_ex(p, server_packets::opcodes::EX_NEW_HENNA_COMPOSE_PROB_LIST))
            .expect("NewHennaComposeProbList");
        let mut r = PacketReader::new(&pkt[3..]);
        let mut ints = Vec::new();
        while let Some(v) = r.read_i32() {
            ints.push(v);
        }
        assert_eq!(ints, vec![4, STR_1, 2, MATERIAL, 5000, 100722, 5000]);
    }
}
