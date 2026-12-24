//! A transformation's `<items>` block (R12g): Java's
//! `canManipulateWithItemId` at each item request, the block in `ItemList`,
//! and `RequestUnEquipItem`'s other gates.

use super::*;
use crate::data::item_data::SLOT_R_HAND;
use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::template::ItemTemplate;
use crate::game_loop::admin::transforms::{apply_transform, remove_transform};
use crate::game_loop::tests::skill_shield_tests::gear;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 3001;
const ADENA: i32 = 57;
const SCROLL: i32 = 7801;
const SWORD: i32 = 7802;
const SCROLL_OID: i32 = 60_011;
const SWORD_OID: i32 = 60_012;
/// The dist's frog form: adena only.
const FROG: i32 = 111;

fn setup() -> (World, tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.transforms = crate::data::TransformData::load_from(crate::data::DIST_GAME).into();
    let mut scroll = ItemTemplate::default();
    scroll.item_id = SCROLL;
    scroll.name = "Scroll".into();
    scroll.kind = ItemKind::Etc;
    world.data.item_data.insert_for_test(scroll);
    world
        .data
        .item_data
        .insert_for_test(gear(SWORD, ItemKind::Weapon, SLOT_R_HAND));
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, SCROLL_OID, SCROLL, 1);
    give_item(&mut world, PLAYER, SWORD_OID, SWORD, 1);
    (world, rx)
}

fn wear_sword(world: &mut World) {
    items::handle_use_item(world, 1, &use_item_body(SWORD_OID));
    assert!(worn(world), "the sword went on");
}

fn worn(world: &World) -> bool {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .paperdoll_slot_of(SWORD_OID)
        .is_some()
}

fn unequip_body() -> Vec<u8> {
    (PaperdollSlot::RHand as i32).to_le_bytes().to_vec()
}

/// Under the frog's whitelist only adena may be handled: `UseItem` answers
/// `S1_CANNOT_BE_USED…`, destroy answers with Java's text, and the
/// untransform lifts it.
#[test]
fn a_whitelist_keeps_every_other_item_from_the_player() {
    let (mut world, mut rx) = setup();
    apply_transform(&mut world, PLAYER, FROG);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD_OID));
    assert!(!worn(&world));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS
    ));

    let mut destroy = SCROLL_OID.to_le_bytes().to_vec();
    destroy.extend_from_slice(&1i64.to_le_bytes());
    items::handle_request_destroy_item(&mut world, 1, &destroy);
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert_eq!(inv.count_of(SCROLL), 1, "not destroyed");
    assert!(inv.can_manipulate_with_item_id(ADENA));

    remove_transform(&mut world, PLAYER);
    wear_sword(&mut world);
}

/// `ItemList` carries the block: count, the mode's client id, the ids.
#[test]
fn the_item_list_carries_the_block() {
    let (mut world, _rx) = setup();
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    let plain = crate::network::enter_world::item_list(inv, &world.data, 2, &Default::default());
    assert_eq!(&plain[plain.len() - 2..], &[0, 0]);

    apply_transform(&mut world, PLAYER, FROG);
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    let blocked = crate::network::enter_world::item_list(inv, &world.data, 2, &Default::default());
    let mut tail = 1i16.to_le_bytes().to_vec();
    tail.push(1); // WHITELIST
    tail.extend_from_slice(&ADENA.to_le_bytes());
    assert_eq!(&blocked[blocked.len() - tail.len()..], tail.as_slice());
}

/// A template with both lists: the blacklist is set second and replaces the
/// whitelist, as in Java.
#[test]
fn a_blacklist_set_after_a_whitelist_wins() {
    let (mut world, _rx) = setup();
    world.data.transforms.insert_xml_for_test(&format!(
        r#"<list><transform id="4244" type="COMBAT">
            <Male><items>
              <item id="{ADENA}" allowed="true" />
              <item id="{SCROLL}" allowed="false" />
            </items></Male>
            <Female></Female>
        </transform></list>"#
    ));
    apply_transform(&mut world, PLAYER, 4244);
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert!(!inv.can_manipulate_with_item_id(SCROLL));
    assert!(
        inv.can_manipulate_with_item_id(SWORD),
        "not on the blacklist"
    );
}

/// `RequestUnEquipItem`: a blocked item stays on with `THAT_ITEM_CANNOT_BE_
/// TAKEN_OFF`, and nothing comes off mid-swing.
#[test]
fn the_unequip_gates() {
    let (mut world, mut rx) = setup();
    wear_sword(&mut world);

    world
        .objects
        .get_component_mut::<crate::model::components::combat::AttackState>(&PLAYER)
        .unwrap()
        .attack_end_tick = world.tick + 10;
    drain(&mut rx);
    items::handle_request_un_equip_item(&mut world, 1, &unequip_body());
    assert!(worn(&world), "kept mid-swing");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_CHANGE_WEAPONS_DURING_AN_ATTACK
    ));
    world.tick += 20;

    apply_transform(&mut world, PLAYER, FROG);
    drain(&mut rx);
    items::handle_request_un_equip_item(&mut world, 1, &unequip_body());
    assert!(worn(&world), "blocked by the frog");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THAT_ITEM_CANNOT_BE_TAKEN_OFF
    ));

    remove_transform(&mut world, PLAYER);
    items::handle_request_un_equip_item(&mut world, 1, &unequip_body());
    assert!(!worn(&world));
}

/// A force-equip weapon (combat flag, territory ward) stays on for a
/// player.
#[test]
fn a_force_equip_weapon_stays_on() {
    let (mut world, mut rx) = setup();
    let mut t = world.data.item_data.get(SWORD).unwrap().clone();
    t.is_force_equip = true;
    world.data.item_data.insert_for_test(t);
    wear_sword(&mut world);
    drain(&mut rx);

    items::handle_request_un_equip_item(&mut world, 1, &unequip_body());
    assert!(worn(&world));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THAT_ITEM_CANNOT_BE_TAKEN_OFF
    ));
}
