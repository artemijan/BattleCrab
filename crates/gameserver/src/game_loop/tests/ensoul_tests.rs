//! Arcana Mace (6579, S grade) has one regular and one special slot; option 1
//! is Might, option 526 is Tyrr, a special-slot option.

use super::*;
use commons::number::ToNumber;

use crate::game_loop::items::ensoul;
use data::model::components::skills::{Buffs, SkillBook};
use data::model::inventory::Inventory;

const PLAYER: i32 = 8101;
const CID: u32 = 1;
const ARCANA_MACE: i32 = 6579;
const MACE_OID: i32 = 9601;
const MIGHT: i32 = 1;
const MIGHT_SKILL: i32 = 13856;
const TYRR: i32 = 526;
const TYRR_SKILL: i32 = 13898;
/// Expertise level 5 is S grade.
const EXPERTISE: i32 = 239;

fn ensoul_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = data::dist::items_owned();
    world.data.skill_data = data::dist::skills_owned();
    world.data.ensoul = data::EnsoulData::load_from(data::DIST_GAME).into();
    world.id_pool = 0x4300_0000..0x4300_0100;
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    (world, rx)
}

fn set_expertise(world: &mut World, level: i32) {
    world
        .comp_mut::<SkillBook>(PLAYER)
        .0
        .insert(EXPERTISE, level);
}

fn give_ensouled_mace(world: &mut World) {
    let World { objects, data, .. } = world;
    let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
    inv.add_item(&data.item_data, MACE_OID, ARCANA_MACE, 1);
    inv.set_ensoul_options(MACE_OID, [MIGHT, 0], TYRR);
}

#[track_caller]
fn wearing_the_ensouled_mace() -> World {
    let (mut world, _rx) = ensoul_world();
    set_expertise(&mut world, 5);
    give_ensouled_mace(&mut world);
    use_item(&mut world, MACE_OID);
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), Some(1));
    world
}

#[test]
fn equipping_grants_the_soul_crystal_skills_and_unequipping_takes_them() {
    let mut world = wearing_the_ensouled_mace();
    assert_eq!(option_skill(&world, PLAYER, TYRR_SKILL), Some(1));
    assert!(
        pumped(&world, PLAYER, MIGHT_SKILL),
        "Might's P. Atk. is pumped"
    );
    assert!(
        !world.comp::<SkillBook>(PLAYER).0.contains_key(&MIGHT_SKILL),
        "never filed in the persisted book"
    );

    use_item(&mut world, MACE_OID);
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), None);
    assert_eq!(option_skill(&world, PLAYER, TYRR_SKILL), None);
    assert!(
        !pumped(&world, PLAYER, MIGHT_SKILL),
        "the pump buff goes with it"
    );
}

#[test]
fn an_over_grade_weapon_grants_nothing_on_equip_but_does_at_login() {
    let (mut world, mut rx) = ensoul_world();
    set_expertise(&mut world, 4);
    give_ensouled_mace(&mut world);
    drain(&mut rx);

    use_item(&mut world, MACE_OID);
    assert!(
        world.bag(PLAYER).paperdoll_slot_of(MACE_OID).is_some(),
        "worn all the same"
    );
    assert_eq!(
        option_skill(&world, PLAYER, MIGHT_SKILL),
        None,
        "A grade wears S"
    );

    ensoul::apply_equipped(&mut world, PLAYER);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), Some(1));
    assert!(pumped(&world, PLAYER, MIGHT_SKILL));
}

#[test]
fn destroying_the_worn_weapon_clears_its_skills() {
    let mut world = wearing_the_ensouled_mace();

    items::destroy_item_by_object_id(&mut world, PLAYER, MACE_OID, 1);
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), None);
    assert_eq!(option_skill(&world, PLAYER, TYRR_SKILL), None);
    assert!(!pumped(&world, PLAYER, MIGHT_SKILL));
}

#[test]
fn the_load_drops_what_java_would_not_restore() {
    let (world, _rx) = ensoul_world();

    let mut row = item_row_at(MACE_OID, ARCANA_MACE, 1, "INVENTORY", 0);
    // The mace has one regular slot, so position 1 is past it.
    row.ensoul_options = [MIGHT, MIGHT];
    row.ensoul_special_option = TYRR;
    data::model::player_load::restore_item_ensoul(&world.data, &mut row);
    assert_eq!(row.ensoul_options, [MIGHT, 0]);
    assert_eq!(row.ensoul_special_option, TYRR);

    row.ensoul_options = [99_999, 0];
    data::model::player_load::restore_item_ensoul(&world.data, &mut row);
    assert_eq!(row.ensoul_options, [0, 0], "unknown option");

    let mut adena = item_row_at(MACE_OID + 1, 57, 1, "INVENTORY", 0);
    adena.ensoul_options = [MIGHT, 0];
    adena.ensoul_special_option = TYRR;
    data::model::player_load::restore_item_ensoul(&world.data, &mut adena);
    assert_eq!(
        (adena.ensoul_options, adena.ensoul_special_option),
        ([0, 0], 0)
    );
}

/// The item block sets `SOUL_CRYSTAL` (0x10) and appends two lists, each a
/// count byte then the ids; empty slots are skipped, not written as 0.
#[test]
fn the_item_block_carries_the_soul_crystal_lists() {
    let (mut world, _rx) = ensoul_world();
    give_ensouled_mace(&mut world);
    let inv = world.bag(PLAYER);
    let item = inv.by_object_id(MACE_OID).unwrap();
    let template = world.data.item_data.get(ARCANA_MACE).unwrap();

    let mut w = PacketWriter::new();
    network::enter_world::write_item_entry(&mut w, item, template, false);
    let bytes = w.into_bytes();
    assert_eq!(bytes[0], 0x10, "mask");
    let mut tail = vec![1u8];
    tail.extend_from_slice(&MIGHT.to_le_bytes());
    tail.push(1);
    tail.extend_from_slice(&TYRR.to_le_bytes());
    assert!(bytes.ends_with(&tail), "regular then special list");

    let mut plain = *item;
    plain.ensoul_options = [0; 2];
    plain.ensoul_special_option = 0;
    let mut w = PacketWriter::new();
    network::enter_world::write_item_entry(&mut w, &plain, template, false);
    let bytes = w.into_bytes();
    assert_eq!(bytes[0], 0, "no mask bit and no trailing lists");
    assert_eq!(
        bytes.len(),
        1 + 4 + 4 + 1 + 8 + 1 + 1 + 2 + 8 + 1 + 1 + 4 + 4 + 1 + 1 + 1
    );
}

/// Slot type 1 is a regular slot.
const MIGHT_STONE: i32 = 46444;
/// Slot type 2 is a special (mystic) slot.
const TYRR_STONE: i32 = 46553;
const S_GEMSTONE: i32 = 2134;
const STONE_OID: i32 = 9602;
const GEMS_OID: i32 = 9603;
const MYSTIC_OID: i32 = 9604;
const HELIOS_SHAPER: i32 = 17416;

/// `RequestItemEnsoul` body: item, count, then `(type, position, crystal,
/// option)` per entry.
pub(super) fn ensoul_body(item_oid: i32, entries: &[(u8, u8, i32, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(item_oid);
    w.write_u8(entries.len().to_u8());
    for &(slot_type, position, crystal, option) in entries {
        w.write_u8(slot_type);
        w.write_u8(position);
        w.write_i32(crystal);
        w.write_i32(option);
    }
    w.into_bytes()
}

fn extraction_body(item_oid: i32, slot_type: u8, position: u8) -> Vec<u8> {
    packet_body(&[&item_oid, &slot_type, &position])
}

fn slots(world: &World, oid: i32) -> ([i32; 2], i32) {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .and_then(|inv| inv.by_object_id(oid))
        .map(|it| (it.ensoul_options, it.ensoul_special_option))
        .unwrap()
}

fn ensoul_result(packets: &[Vec<u8>]) -> Option<Vec<u8>> {
    packets
        .iter()
        .find(|p| p.len() >= 3 && p[0] == 0xFE && i16::from_le_bytes([p[1], p[2]]) == 0x181)
        .map(|p| p[3..].to_vec())
}

/// S grade fees are 19 gemstones for the regular slot and 7 for the mystic one.
#[test]
fn ensouling_fills_both_slots_and_takes_the_fees() {
    let (mut world, mut rx) = ensoul_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, MIGHT_STONE, 1);
    give_item(&mut world, PLAYER, MYSTIC_OID, TYRR_STONE, 1);
    give_item(&mut world, PLAYER, GEMS_OID, S_GEMSTONE, 30);
    drain(&mut rx);

    ensoul::handle_request_item_ensoul(
        &mut world,
        CID,
        &ensoul_body(
            MACE_OID,
            &[(1, 1, STONE_OID, MIGHT), (2, 1, MYSTIC_OID, TYRR)],
        ),
    );
    assert_eq!(slots(&world, MACE_OID), ([MIGHT, 0], TYRR));
    assert_eq!(count_of_item(&world, PLAYER, MIGHT_STONE), 0);
    assert_eq!(count_of_item(&world, PLAYER, TYRR_STONE), 0);
    assert_eq!(count_of_item(&world, PLAYER, S_GEMSTONE), 30 - 19 - 7);
    let mut expect = vec![1u8, 1];
    expect.extend_from_slice(&MIGHT.to_le_bytes());
    expect.push(1);
    expect.extend_from_slice(&TYRR.to_le_bytes());
    assert_eq!(ensoul_result(&drain(&mut rx)), Some(expect));
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), None);
}

/// On a worn weapon the skill is granted at once with no expertise check;
/// re-ensouling an S-grade slot costs 10.
#[test]
fn ensouling_a_worn_weapon_grants_and_replaces_the_skill() {
    let (mut world, mut rx) = ensoul_world();
    set_expertise(&mut world, 5);
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    use_item(&mut world, MACE_OID);
    set_expertise(&mut world, 0);
    give_item(&mut world, PLAYER, STONE_OID, MIGHT_STONE, 2);
    give_item(&mut world, PLAYER, GEMS_OID, S_GEMSTONE, 29);
    drain(&mut rx);

    let body = ensoul_body(MACE_OID, &[(1, 1, STONE_OID, MIGHT)]);
    ensoul::handle_request_item_ensoul(&mut world, CID, &body);
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), Some(1));
    assert!(pumped(&world, PLAYER, MIGHT_SKILL));
    assert_eq!(count_of_item(&world, PLAYER, S_GEMSTONE), 10);

    let body = ensoul_body(MACE_OID, &[(1, 1, STONE_OID, 16)]);
    ensoul::handle_request_item_ensoul(&mut world, CID, &body);
    assert_eq!(slots(&world, MACE_OID).0, [16, 0]);
    assert_eq!(
        count_of_item(&world, PLAYER, S_GEMSTONE),
        0,
        "the re-ensoul fee"
    );
    let replacement = world.data.ensoul.option(16).unwrap();
    let (skill_id, level) = (replacement.skill_id, replacement.skill_level);
    assert_ne!(skill_id, MIGHT_SKILL);
    assert_eq!(
        option_skill(&world, PLAYER, MIGHT_SKILL),
        None,
        "the old skill is gone"
    );
    assert!(!pumped(&world, PLAYER, MIGHT_SKILL));
    assert_eq!(option_skill(&world, PLAYER, skill_id), Some(level));
}

fn ready_to_ensoul() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut rx) = ensoul_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, MIGHT_STONE, 1);
    give_item(&mut world, PLAYER, GEMS_OID, S_GEMSTONE, 19);
    drain(&mut rx);
    (world, rx)
}

#[test]
fn seated_refuses_and_frozen_only_complains() {
    let (mut world, mut rx) = ready_to_ensoul();
    let body = ensoul_body(MACE_OID, &[(1, 1, STONE_OID, MIGHT)]);

    world.player_mut(PLAYER).sitting = true;
    ensoul::handle_request_item_ensoul(&mut world, CID, &body);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_SEATED
    ));
    assert_eq!(slots(&world, MACE_OID).0, [0, 0]);
    world.player_mut(PLAYER).sitting = false;

    world
        .comp_mut::<Buffs>(PLAYER)
        .0
        .push(data::model::skill::active_buff::ActiveBuff {
            abnormal_type: "FREEZING".into(),
            ..data::model::skill::active_buff::ActiveBuff::passive_pump(1, 1, Vec::new())
        });
    ensoul::handle_request_item_ensoul(&mut world, CID, &body);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::CANNOT_USE_THE_SOUL_CRYSTAL_SYSTEM_WHILE_FROZEN
    ));
    assert_eq!(slots(&world, MACE_OID).0, [MIGHT, 0], "and carries on");
}

/// An invalid entry (position 3 here) aborts with the earlier entries already
/// paid for and filed, and nothing more is sent.
#[test]
fn an_invalid_entry_aborts_after_the_earlier_ones_landed() {
    let (mut world, mut rx) = ready_to_ensoul();

    ensoul::handle_request_item_ensoul(
        &mut world,
        CID,
        &ensoul_body(MACE_OID, &[(1, 1, STONE_OID, MIGHT), (1, 3, 0, 0)]),
    );
    assert_eq!(
        slots(&world, MACE_OID).0,
        [MIGHT, 0],
        "the first entry landed"
    );
    assert_eq!(ensoul_result(&drain(&mut rx)), None, "no result");
}

#[test]
fn extraction_does_nothing_without_a_removal_fee() {
    use data::item_data::kinds::CrystalType;
    let (mut world, mut rx) = ensoul_world();
    let ensoul = &mut world.data.ensoul;
    ensoul.insert_removal_fee_for_test(CrystalType::S, Vec::new());
    ensoul.insert_removal_fee_for_test(CrystalType::R99, vec![(57, 100)]);
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, GEMS_OID, 57, 100);
    world
        .bag_mut(PLAYER)
        .set_ensoul_options(MACE_OID, [MIGHT, 0], 0);
    drain(&mut rx);

    ensoul::handle_request_try_ensoul_extraction(&mut world, CID, &extraction_body(MACE_OID, 1, 1));
    assert_eq!(slots(&world, MACE_OID).0, [MIGHT, 0]);
    assert_eq!(count_of_item(&world, PLAYER, 57), 100, "nothing is paid");
    commons::assert_empty!(drain(&mut rx));
}

/// Extraction moves slot 1 down; on a worn weapon the moved option's skill is
/// removed and not re-granted.
#[test]
fn extracting_slot_zero_returns_the_stone_and_moves_slot_one_down() {
    use data::item_data::kinds::CrystalType;
    let (mut world, mut rx) = ensoul_world();
    world
        .data
        .ensoul
        .insert_removal_fee_for_test(CrystalType::R99, vec![(57, 100)]);
    set_expertise(&mut world, 10);
    give_item(&mut world, PLAYER, MACE_OID, HELIOS_SHAPER, 1);
    give_item(&mut world, PLAYER, GEMS_OID, 57, 100);
    world
        .bag_mut(PLAYER)
        .set_ensoul_options(MACE_OID, [MIGHT, FOCUS], 0);
    use_item(&mut world, MACE_OID);
    let moved_skill = world.data.ensoul.option(FOCUS).unwrap().skill_id;
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), Some(1));
    assert!(option_skill(&world, PLAYER, moved_skill).is_some());
    drain(&mut rx);

    ensoul::handle_request_try_ensoul_extraction(&mut world, CID, &extraction_body(MACE_OID, 1, 1));
    assert_eq!(slots(&world, MACE_OID).0, [FOCUS, 0]);
    assert_eq!(count_of_item(&world, PLAYER, 57), 0);
    assert_eq!(
        count_of_item(&world, PLAYER, MIGHT_STONE),
        1,
        "the lowest stone listing Might"
    );
    assert_eq!(option_skill(&world, PLAYER, MIGHT_SKILL), None);
    assert_eq!(
        option_skill(&world, PLAYER, moved_skill),
        None,
        "not re-granted"
    );
}

const FOCUS: i32 = 31;

#[test]
fn the_ensoul_bypasses_open_their_windows() {
    for (command, sub_opcode) in [
        ("show_ensoul_window", 0x180i16),
        ("SHOW_EXTRACT_ENSOUL_WINDOW", 0x1B4),
    ] {
        let (mut world, ..) = test_world();
        add_test_npc(&mut world, NPC_OID, 30678, "Folk", 40, 100, 0, 0);
        let mut rx = ingame_player(&mut world, CID, PLAYER, 60, 0, 0);
        drain(&mut rx);
        handle_request_bypass_to_server(
            &mut world,
            CID,
            &bypass_body(&format!("npc_{NPC_OID}_{command}")),
        );
        let sent = drain(&mut rx);
        assert!(
            sent.iter().any(|p| p.len() == 3
                && p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]]) == sub_opcode),
            "{command}"
        );
    }
}

const MS_LIST: i32 = 990_601;
const ENSOULED_SPECIAL: i32 = TYRR;

fn upgrade_list(world: &mut World, product: i32) {
    let mut list = test_multisell(MS_LIST, -1, &[(&[(ARCANA_MACE, 1)], (product, 1))]);
    list.maintain_enchantment = true;
    world.data.multisells.insert_for_test(list);
}

fn choose_with_options(regular: &[i32], special: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(MS_LIST);
    w.write_i32(1);
    w.write_i64(1);
    w.write_i16(0);
    w.write_i32(0);
    w.write_i32(0);
    for value in server_packets::NO_ATTRIBUTES {
        w.write_i16(value);
    }
    for list in [regular, special] {
        w.write_u8(list.len().to_u8());
        for &id in list {
            w.write_i32(id);
        }
    }
    w.into_bytes()
}

fn open_upgrade(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, product: i32) {
    upgrade_list(world, product);
    give_ensouled_mace(world);
    drain(rx);
    crate::game_loop::commerce::multisell::separate_and_send(
        world, CID, PLAYER, None, MS_LIST, true,
    );
}

fn product_slots(world: &World, item_id: i32) -> Option<([i32; 2], i32)> {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .and_then(|inv| inv.first_of_item(item_id))
        .map(|it| (it.ensoul_options, it.ensoul_special_option))
}

#[test]
fn the_echoed_soul_crystals_decide_a_maintain_enchantment_upgrade() {
    use data::model::components::commerce::ActiveMultisell;
    const TALLUM_DLE: i32 = 6580;
    let carried = Some(([MIGHT, 0], ENSOULED_SPECIAL));
    let cases: [(&str, i32, &[i32], Option<([i32; 2], i32)>); 4] = [
        ("the item's own", TALLUM_DLE, &[MIGHT], carried),
        ("one missing", TALLUM_DLE, &[], None),
        ("one too many", HELIOS_SHAPER, &[MIGHT, FOCUS], carried),
        ("an unknown one", TALLUM_DLE, &[MIGHT, 99_999], None),
    ];
    let mut shown = vec![1u8];
    shown.extend_from_slice(&MIGHT.to_le_bytes());
    shown.push(1);
    shown.extend_from_slice(&ENSOULED_SPECIAL.to_le_bytes());
    for (label, product, echo, result) in cases {
        let (mut world, mut rx) = ensoul_world();
        open_upgrade(&mut world, &mut rx, product);
        let list = drain(&mut rx)
            .into_iter()
            .find(|p| p[0] == server_packets::opcodes::MULTI_SELL_LIST)
            .expect("the window");
        assert!(
            list.windows(shown.len()).any(|w| w == shown.as_slice()),
            "{label}: the row shows the mace's options"
        );
        assert!(world.objects.has_component::<ActiveMultisell>(&PLAYER));

        crate::game_loop::commerce::multisell::handle_multi_sell_choose(
            &mut world,
            CID,
            &choose_with_options(echo, &[ENSOULED_SPECIAL]),
        );
        assert_eq!(product_slots(&world, product), result, "{label}: product");
        assert_eq!(
            count_of_item(&world, PLAYER, ARCANA_MACE),
            i64::from(result.is_none()),
            "{label}: the mace is traded in only with the product"
        );
        if label == "an unknown one" {
            assert!(
                !world.objects.has_component::<ActiveMultisell>(&PLAYER),
                "{label}: the window closes"
            );
        }
    }
}

#[test]
fn a_plain_maintain_window_carries_only_the_items_own_soul_crystals() {
    for ensouled in [false, true] {
        let (mut world, _rx) = ensoul_world();
        upgrade_list(&mut world, HELIOS_SHAPER);
        give_ensouled_mace(&mut world);
        if !ensouled {
            world
                .bag_mut(PLAYER)
                .set_ensoul_options(MACE_OID, [0, 0], 0);
        }
        crate::game_loop::commerce::multisell::separate_and_send(
            &mut world, CID, PLAYER, None, MS_LIST, false,
        );
        crate::game_loop::commerce::multisell::handle_multi_sell_choose(
            &mut world,
            CID,
            &choose_with_options(&[FOCUS], &[ENSOULED_SPECIAL]),
        );
        assert_eq!(count_of_item(&world, PLAYER, ARCANA_MACE), 0, "traded in");
        let own = if ensouled {
            ([MIGHT, 0], ENSOULED_SPECIAL)
        } else {
            ([0, 0], 0)
        };
        assert_eq!(product_slots(&world, HELIOS_SHAPER), Some(own));
    }
}

#[test]
fn a_plain_maintain_window_shows_the_stand_in_item() {
    let (mut world, mut rx) = ensoul_world();
    upgrade_list(&mut world, 6580);
    give_ensouled_mace(&mut world);
    drain(&mut rx);
    crate::game_loop::commerce::multisell::separate_and_send(
        &mut world, CID, PLAYER, None, MS_LIST, false,
    );
    let list = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::MULTI_SELL_LIST)
        .expect("the window");
    let mut options = vec![1u8];
    options.extend_from_slice(&MIGHT.to_le_bytes());
    assert!(list.windows(options.len()).any(|w| w == options.as_slice()));
}
