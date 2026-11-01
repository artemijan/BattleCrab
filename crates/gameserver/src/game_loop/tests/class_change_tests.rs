//! Essence class transfer through the client window (E6):
//! `ExRequestClassChange`, `ExRequestClassChangeVerifying`, the
//! `SecondClassChange` / `ThirdClassChange` alarms and `canUseEquipment`.

use super::*;

use crate::game_loop::character::class_change::can_use_equipment;
use crate::model::Player;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 2101;
const CID: u32 = 1;

const FIGHTER: i32 = 0;
const WARRIOR: i32 = 1;
const WIZARD: i32 = 11;
const GLADIATOR: i32 = 2;

const ADEN_SWORD: i32 = 93028;
const ADEN_SPEAR: i32 = 93034;
const MOON_ARMOR_SET: i32 = 93493;
const GIFT_BOX: i32 = 93496;

/// A spawned Human player on `class_id` at `level`, over the Essence class,
/// category, skill-tree and item tables.
fn transfer_world(class_id: i32, level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    world.data.player_templates = dist::player_templates_owned();
    world.data.skill_trees = dist::skill_trees_owned();
    world.data.item_data = dist::items_owned();
    world.data.categories = crate::data::CategoryData::load_from(crate::data::DIST_GAME);
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
    p.class_id = class_id;
    p.base_class_id = class_id;
    p.level = level;
    p.race = crate::enums::Race::Human as i32;
    drain(&mut rx);
    (world, rx)
}

fn class_change(world: &mut World, class_id: i32) {
    on_packet(
        world,
        CID,
        ex_packet(
            cp::ex_opcodes::EX_REQUEST_CLASS_CHANGE,
            &class_id.to_le_bytes(),
        ),
    );
}

fn verify(world: &mut World, class_id: i32) {
    on_packet(
        world,
        CID,
        ex_packet(
            cp::ex_opcodes::EX_REQUEST_CLASS_CHANGE_VERIFYING,
            &class_id.to_le_bytes(),
        ),
    );
}

fn class_of(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    (p.class_id, p.base_class_id)
}

fn alarms(out: &[Vec<u8>]) -> usize {
    out.iter()
        .filter(|p| is_ex(p, server_packets::opcodes::EX_CLASS_CHANGE_SET_ALARM))
        .count()
}

// ---------------------------------------------------------------------------
// ExRequestClassChange

/// The E6 gate: a level-18 Fighter becomes a Warrior through the window and
/// gets the Warrior pack, the transfer line and the fanfare.
#[test]
fn a_level_18_fighter_changes_class_through_the_window() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 18);

    class_change(&mut world, WARRIOR);

    assert_eq!(class_of(&world), (WARRIOR, WARRIOR), "base class follows");
    for item in [ADEN_SWORD, ADEN_SPEAR, MOON_ARMOR_SET, GIFT_BOX] {
        assert_eq!(count_of_item(&world, PLAYER, item), 1, "reward {item}");
    }
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_THE_CLASS_CHANGE
    ));
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::PLAY_SOUND),
        "the fanfare plays"
    );
    assert_eq!(alarms(&out), 0, "the tutorial is on: no follow-up alarm");
}

#[test]
fn level_17_is_one_short_of_the_first_transfer() {
    let (mut world, _rx) = transfer_world(FIGHTER, 17);

    class_change(&mut world, WARRIOR);

    assert_eq!(class_of(&world), (FIGHTER, FIGHTER));
    assert_eq!(count_of_item(&world, PLAYER, ADEN_SWORD), 0);
}

#[test]
fn a_class_that_does_not_advance_from_the_current_one_is_refused() {
    let (mut world, _rx) = transfer_world(FIGHTER, 40);

    class_change(&mut world, WIZARD);
    assert_eq!(class_of(&world), (FIGHTER, FIGHTER), "a mage line");

    class_change(&mut world, GLADIATOR);
    assert_eq!(class_of(&world), (FIGHTER, FIGHTER), "two tiers up");
}

#[test]
fn the_second_transfer_gates_at_38() {
    let (mut world, _rx) = transfer_world(WARRIOR, 37);
    class_change(&mut world, GLADIATOR);
    assert_eq!(class_of(&world).0, WARRIOR);

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .level = 38;
    class_change(&mut world, GLADIATOR);
    assert_eq!(class_of(&world), (GLADIATOR, GLADIATOR));
    assert_eq!(
        count_of_item(&world, PLAYER, ADEN_SWORD),
        0,
        "Gladiator has no pack"
    );
}

/// With the tutorial off there is no pack, and a character already past the
/// next gate is told so straight away.
#[test]
fn with_the_tutorial_off_there_is_no_pack_but_the_next_alarm_fires() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 40);
    world.cfg.character.disable_tutorial = true;

    class_change(&mut world, WARRIOR);

    assert_eq!(class_of(&world).0, WARRIOR);
    assert_eq!(count_of_item(&world, PLAYER, ADEN_SWORD), 0);
    assert_eq!(alarms(&drain(&mut rx)), 1, "a Warrior at 40 may move on");
}

// ---------------------------------------------------------------------------
// ExRequestClassChangeVerifying and the alarm listeners

#[test]
fn verifying_lights_the_button_for_a_first_transfer_class_at_40() {
    let (mut world, mut rx) = transfer_world(WARRIOR, 39);
    verify(&mut world, WARRIOR);
    assert_eq!(alarms(&drain(&mut rx)), 0);

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .level = 40;
    verify(&mut world, GLADIATOR);
    assert_eq!(alarms(&drain(&mut rx)), 0, "not the current class");
    verify(&mut world, WARRIOR);
    assert_eq!(alarms(&drain(&mut rx)), 1);
}

/// A base class needs its race's tutorial quest completed, and the Essence
/// quests are not registered yet.
#[test]
fn verifying_a_base_class_needs_its_tutorial_quest() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 20);
    verify(&mut world, FIGHTER);
    assert_eq!(alarms(&drain(&mut rx)), 0);
}

#[test]
fn reaching_40_on_a_first_transfer_class_sounds_the_alarm() {
    let (mut world, mut rx) = transfer_world(WARRIOR, 39);

    crate::game_loop::death::add_level(&mut world, PLAYER, 39, 40);

    assert_eq!(alarms(&drain(&mut rx)), 1);
}

#[test]
fn a_base_class_gets_no_level_alarm() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 39);

    crate::game_loop::death::add_level(&mut world, PLAYER, 39, 40);

    assert_eq!(alarms(&drain(&mut rx)), 0);
}

// ---------------------------------------------------------------------------
// canUseEquipment

/// Any dist item of the given weapon type.
fn weapon_of(world: &World, kind: crate::data::item_data::kinds::WeaponType) -> i32 {
    (1..200_000)
        .find(|&id| {
            world
                .data
                .item_data
                .get(id)
                .is_some_and(|t| t.is_equipable())
                && world.data.item_data.weapon_type(id) == kind
        })
        .expect("a weapon of that type")
}

#[test]
fn race_weapon_rules() {
    use crate::data::item_data::kinds::WeaponType;
    let (mut world, _rx) = transfer_world(WARRIOR, 40);
    let rapier = weapon_of(&world, WeaponType::Rapier);
    let ancient = weapon_of(&world, WeaponType::AncientSword);
    let pistols = weapon_of(&world, WeaponType::Pistols);
    let sword = weapon_of(&world, WeaponType::Sword);

    assert!(can_use_equipment(&world, PLAYER, sword));
    assert!(can_use_equipment(&world, PLAYER, rapier), "a human may");
    assert!(!can_use_equipment(&world, PLAYER, ancient), "Kamael only");
    assert!(!can_use_equipment(&world, PLAYER, pistols), "Sylph only");

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = crate::enums::Race::Dwarf as i32;
    assert!(!can_use_equipment(&world, PLAYER, rapier));

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = crate::enums::Race::Sylph as i32;
    assert!(can_use_equipment(&world, PLAYER, pistols));
    assert!(!can_use_equipment(&world, PLAYER, sword), "pistols only");
}

/// The refusal reaches the client as the equip-condition line, and the item
/// stays in the bag.
#[test]
fn use_item_refuses_an_unusable_weapon() {
    use crate::data::item_data::kinds::WeaponType;
    let (mut world, mut rx) = transfer_world(WARRIOR, 40);
    let ancient = weapon_of(&world, WeaponType::AncientSword);
    give_item(&mut world, PLAYER, 777_001, ancient, 1);

    let mut w = PacketWriter::new();
    w.write_i32(777_001);
    w.write_i32(0);
    let mut pkt = vec![cop::USE_ITEM];
    pkt.extend(w.into_bytes());
    on_packet(&mut world, CID, pkt);

    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM
    ));
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert!(inv.paperdoll_slot_of(777_001).is_none());
}
