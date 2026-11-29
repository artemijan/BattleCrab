//! The Essence pet window: learning skills, evolving, the evolve row that
//! picks the species at the next summon, equipment and extraction.

use super::*;
use crate::game_loop::servitor::{essence, pet_equip};
use crate::model::components::summons::PetSkills;
use crate::network::server_packets::{opcodes, sm_ids};

/// The Essence wolf collar and its line: `(npc, index, evolve level)`.
const COLLAR: i32 = 93960;
const LINE: [(i32, i32, i32); 5] = [
    (16104, 34, 0),
    (16105, 35, 1),
    (16106, 36, 1),
    (16107, 37, 2),
    (16108, 38, 2),
];
const FIRST_FEE: i32 = 94096;
const SECOND_FEE: i32 = 94117;

fn stackable(world: &mut World, item_id: i32) {
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id,
            kind: crate::data::item_data::kinds::ItemKind::Etc,
            is_stackable: true,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
}

fn give(world: &mut World, item_id: i32, count: i64) {
    inventory::add_inventory_item_tracked(world, OWNER, item_id, count);
}

/// The wolf line (type 12) with levels 1, 40 and 76, the real acquire list
/// and pet types, and the collar in the owner's bag.
fn essence_world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, _db, _l) = servitor_world();
    let rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world.data.pet_acquire_list =
        crate::data::pet_acquire_list::PetAcquireList::load_from(crate::data::DIST_GAME);
    world.data.pet_types =
        crate::data::pet_type_data::PetTypeData::load_from(crate::data::DIST_GAME);
    for (npc_id, index, evolve_level) in LINE {
        let mut t = crate::data::npc_data::default_template(npc_id);
        t.type_name = "Pet".into();
        t.name = format!("Wolf {npc_id}");
        t.base_hp_max = 300.0;
        t.collision_radius = 10.0;
        world.data.npc_data.insert_for_test(t);
        world
            .data
            .pet_data
            .insert_for_test(crate::data::pet_data::PetTemplate {
                npc_id,
                item_id: COLLAR,
                pet_type: 12,
                index,
                evolve_level,
                levels: [(1, 0), (40, 40_000), (76, 76_000)]
                    .into_iter()
                    .map(|(level, exp)| {
                        (
                            level,
                            crate::data::pet_data::PetLevel {
                                max_meal: 100,
                                exp,
                                max_hp: 300.0,
                                ..Default::default()
                            },
                        )
                    })
                    .collect(),
                ..Default::default()
            });
    }
    // Dire Claw and Steel Skin, the rows the tests learn.
    for (id, level) in [(49022, 1), (49022, 2), (49207, 1)] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level,
            ..Default::default()
        });
    }
    for item_id in [COLLAR, FIRST_FEE, SECOND_FEE, 102030, 102027] {
        stackable(&mut world, item_id);
    }
    give(&mut world, COLLAR, 1);
    let collar = world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == COLLAR)
        .unwrap()
        .object_id;
    (world, rx, collar)
}

fn summon(world: &mut World, collar: i32) -> i32 {
    park_collar(world, collar);
    summon_pet(world, OWNER).expect("summoned")
}

fn npc_of(world: &World, pet: i32) -> i32 {
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&pet)
        .unwrap()
        .npc_id
}

fn learned(world: &World, pet: i32) -> Vec<(i32, i32)> {
    world
        .objects
        .get_component::<PetSkills>(&pet)
        .map(|s| s.0.clone())
        .unwrap_or_default()
}

fn acquire(world: &mut World, id: i32, level: i32) {
    let mut body = id.to_le_bytes().to_vec();
    body.extend(level.to_le_bytes());
    essence::handle_acquire_pet_skill(world, CID, &body);
}

/// The tail of `PetSummonInfo`: type, evolve level, npc id.
fn summon_info_tail(pkts: &[Vec<u8>]) -> (i32, i32, i32) {
    let p = pkts
        .iter()
        .rev()
        .find(|p| p[0] == opcodes::PET_INFO)
        .expect("PetSummonInfo");
    let at = |i: usize| i32::from_le_bytes(p[p.len() - i..p.len() - i + 4].try_into().unwrap());
    (at(12), at(8), at(4))
}

#[test]
fn a_skill_without_items_is_learned_for_free() {
    let (mut world, mut rx, collar) = essence_world();
    let pet = summon(&mut world, collar);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_PET_SKILL_LIST) && p[3] == 1)
    );
    assert_eq!(summon_info_tail(&out), (12, 0, -1));

    acquire(&mut world, 49022, 1);
    assert_eq!(learned(&world, pet), vec![(49022, 1)]);
    let out = drain(&mut rx);
    let list = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PET_SKILL_LIST))
        .unwrap();
    assert_eq!(list[3], 0, "not on enter");
    assert_eq!(i32::from_le_bytes(list[4..8].try_into().unwrap()), 1);
    let result = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ACQUIRE_PET_SKILL_RESULT))
        .unwrap();
    assert_eq!(result[3], 0, "the byte is !success");

    // A row that is not on the type's list teaches nothing.
    acquire(&mut world, 49022, 99);
    assert_eq!(learned(&world, pet), vec![(49022, 1)]);
}

/// Steel Skin 1 lists two items; Java's loop takes the first it can destroy
/// and stops, so either one pays.
#[test]
fn one_of_the_listed_items_pays_for_a_skill() {
    let (mut world, mut rx, collar) = essence_world();
    let pet = summon(&mut world, collar);
    acquire(&mut world, 49207, 1);
    assert!(learned(&world, pet).is_empty(), "nothing to pay with");

    give(&mut world, 102027, 3);
    drain(&mut rx);
    acquire(&mut world, 49207, 1);
    assert_eq!(learned(&world, pet), vec![(49207, 1)]);
    assert_eq!(inventory::count_of(&world, OWNER, 102027), 2);

    // A later level replaces the earlier one in place.
    acquire(&mut world, 49022, 1);
    acquire(&mut world, 49022, 2);
    assert_eq!(learned(&world, pet), vec![(49207, 1), (49022, 2)]);
}

/// The first stage: level 40, a fee item, a `First` species of the collar, a
/// `PetTypes` stat skill, a name from its type, and the collar flagged. The second stage
/// takes the old npc id + 2. A re-summon finds the same species by the row.
#[test]
fn a_pet_evolves_twice_and_resummons_as_the_evolved_species() {
    let (mut world, mut rx, collar) = essence_world();
    put_saved(&mut world, saved_row(collar, 40, 40_000, 100, 300.0));
    let pet = summon(&mut world, collar);
    world
        .objects
        .get_component_mut::<PetSkills>(&pet)
        .unwrap()
        .add(49022, 4);
    give(&mut world, FIRST_FEE, 1);
    drain(&mut rx);

    essence::handle_evolve_pet(&mut world, CID);
    assert_eq!(inventory::count_of(&world, OWNER, FIRST_FEE), 0);
    let first = pet_of(&world, OWNER).expect("the evolved pet is out");
    let first_npc = npc_of(&world, first);
    assert!([16105, 16106].contains(&first_npc));
    let index = world.data.pet_data.get(first_npc).unwrap().index;
    let row = world.objects.get_component::<PlayerPets>(&OWNER).unwrap().0[&collar].clone();
    assert_eq!(row.evolve, Some((index, 1)));
    assert!(row.skills.is_empty(), "the rows were restored and deleted");
    let skills = learned(&world, first);
    assert_eq!(skills[0], (49022, 4), "the old skills come along");
    assert!(
        skills[1..]
            .iter()
            .any(|&(id, _)| (49201..=49206).contains(&id)),
        "a stat skill from PetTypes: {skills:?}"
    );
    // Named `"<the skill's type prefix> <a given name>"`.
    let name = world
        .objects
        .get_component::<crate::model::components::summons::PetName>(&first)
        .unwrap()
        .0
        .clone();
    let stat = skills[1..]
        .iter()
        .find(|&&(id, _)| (49201..=49206).contains(&id))
        .unwrap();
    assert!(
        world
            .data
            .pet_types
            .rank_name(&name)
            .starts_with(&format!("{};{};", stat.0, stat.1)),
        "{name}"
    );
    let collar_item = world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .by_object_id(collar)
        .cloned()
        .unwrap();
    assert_eq!(collar_item.custom_type2, 1);
    assert_eq!(collar_item.enchant_level, 40);
    let out = drain(&mut rx);
    assert_eq!(summon_info_tail(&out), (12, 1, first_npc));

    // Second stage: below 76 nothing happens, the fee stays.
    give(&mut world, SECOND_FEE, 1);
    essence::handle_evolve_pet(&mut world, CID);
    assert_eq!(pet_of(&world, OWNER), Some(first));
    assert_eq!(inventory::count_of(&world, OWNER, SECOND_FEE), 1);

    world
        .objects
        .get_component_mut::<PetOf>(&first)
        .unwrap()
        .level = 76;
    essence::handle_evolve_pet(&mut world, CID);
    let second = pet_of(&world, OWNER).unwrap();
    assert_eq!(npc_of(&world, second), first_npc + 2);
    let index = world.data.pet_data.get(first_npc + 2).unwrap().index;
    assert_eq!(
        world.objects.get_component::<PlayerPets>(&OWNER).unwrap().0[&collar].evolve,
        Some((index, 2))
    );

    // Unsummon and summon again: the row picks the `Second` species.
    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    unsummon_servitor(&mut world, OWNER);
    let again = summon(&mut world, collar);
    assert_eq!(npc_of(&world, again), first_npc + 2);
    assert_eq!(learned(&world, again).len(), skills.len());
}

#[test]
fn a_seated_owner_cannot_evolve() {
    let (mut world, mut rx, collar) = essence_world();
    put_saved(&mut world, saved_row(collar, 40, 40_000, 100, 300.0));
    let pet = summon(&mut world, collar);
    give(&mut world, FIRST_FEE, 1);
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .sitting = true;
    drain(&mut rx);
    essence::handle_evolve_pet(&mut world, CID);
    assert_eq!(pet_of(&world, OWNER), Some(pet));
    assert_eq!(inventory::count_of(&world, OWNER, FIRST_FEE), 1);
    let texts: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert_eq!(texts, vec!["You can't evolve in this time.".to_string()]);
}

const PET_CHEST: i32 = 3891;
const EVENT_CHEST: i32 = 3892;

fn pet_chest(world: &mut World, item_id: i32, additional_name: &str) {
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id,
            kind: crate::data::item_data::kinds::ItemKind::Armor,
            body_part: crate::data::item_data::SLOT_CHEST,
            additional_name: additional_name.into(),
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
}

fn owner_oid_of(world: &World, item_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == item_id)
        .map(|i| i.object_id)
}

fn pet_bag(world: &World) -> Vec<(i32, i32, bool)> {
    let pi = &world
        .objects
        .get_component::<PetInventory>(&OWNER)
        .unwrap()
        .0;
    pi.items()
        .iter()
        .map(|i| {
            (
                i.object_id,
                i.item_id,
                pi.paperdoll_slot_of(i.object_id).is_some(),
            )
        })
        .collect()
}

/// `ExPetEquipItem` moves the piece, same instance, onto the pet and wears
/// it; `ExPetUnequipItem` moves it back.
#[test]
fn pet_equip_moves_the_item_both_ways() {
    let (mut world, mut rx, collar) = essence_world();
    pet_chest(&mut world, PET_CHEST, "");
    let _pet = summon(&mut world, collar);
    give(&mut world, PET_CHEST, 1);
    let chest = owner_oid_of(&world, PET_CHEST).unwrap();
    drain(&mut rx);

    pet_equip::handle_pet_equip_item(&mut world, CID, &chest.to_le_bytes());
    assert_eq!(pet_bag(&world), vec![(chest, PET_CHEST, true)]);
    assert_eq!(owner_oid_of(&world, PET_CHEST), None);
    // `player.transferItem`'s owner update, `useEquippableItem` →
    // `sendInventoryUpdate` (the pet's update, its item list,
    // `PetSummonInfo`), then `sendInfos`' own `PetSummonInfo`.
    let ops = pet_window_ops(&drain(&mut rx));
    assert_eq!(
        ops,
        vec![
            INVENTORY_UPDATE,
            opcodes::PET_INVENTORY_UPDATE,
            opcodes::PET_ITEM_LIST,
            opcodes::PET_INFO,
            opcodes::PET_INFO
        ]
    );

    // Past the UseItem flood window.
    world.tick += 10;
    pet_equip::handle_pet_unequip_item(&mut world, CID, &chest.to_le_bytes());
    assert!(pet_bag(&world).is_empty());
    assert_eq!(owner_oid_of(&world, PET_CHEST), Some(chest));
    // `Pet.transferItem`: the owner's line added first, then the pet's
    // line removed through `sendInventoryUpdate`, then `sendInfos`.
    let ops = pet_window_ops(&drain(&mut rx));
    assert_eq!(
        ops,
        vec![
            INVENTORY_UPDATE,
            opcodes::PET_INVENTORY_UPDATE,
            opcodes::PET_ITEM_LIST,
            opcodes::PET_INFO,
            opcodes::PET_INFO
        ]
    );
}

const INVENTORY_UPDATE: u8 = 0x21;

/// The inventory and pet-window packets, in order.
fn pet_window_ops(packets: &[Vec<u8>]) -> Vec<u8> {
    packets
        .iter()
        .map(|p| p[0])
        .filter(|&op| {
            [
                INVENTORY_UPDATE,
                opcodes::PET_INVENTORY_UPDATE,
                opcodes::PET_ITEM_LIST,
                opcodes::PET_INFO,
            ]
            .contains(&op)
        })
        .collect()
}

/// An "event" additional name is refused with 1518 and stays put.
#[test]
fn pet_equip_refuses_event_items() {
    let (mut world, mut rx, collar) = essence_world();
    pet_chest(&mut world, EVENT_CHEST, "Event");
    let _pet = summon(&mut world, collar);
    give(&mut world, EVENT_CHEST, 1);
    let chest = owner_oid_of(&world, EVENT_CHEST).unwrap();
    drain(&mut rx);

    pet_equip::handle_pet_equip_item(&mut world, CID, &chest.to_le_bytes());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM
    ));
    assert!(pet_bag(&world).is_empty());
    assert_eq!(owner_oid_of(&world, EVENT_CHEST), Some(chest));
}

/// The real type-12 level-50 row: 120M exp per extract item, 100k adena
/// each, 20 of 91663 once.
const EXTRACT_ITEM: i32 = 94480;
const DEFAULT_FEE: i32 = 91663;

fn extract_world(adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, collar) = essence_world();
    world.data.pet_extract =
        crate::data::pet_extract_data::PetExtractData::load_from(crate::data::DIST_GAME);
    for item_id in [EXTRACT_ITEM, DEFAULT_FEE, 57] {
        stackable(&mut world, item_id);
    }
    put_saved(&mut world, saved_row(collar, 50, 250_000_000, 100, 300.0));
    give(&mut world, 57, adena);
    give(&mut world, DEFAULT_FEE, 20);
    // Something in the shared pet bag.
    let World { data, objects, .. } = &mut world;
    objects
        .get_component_mut::<PetInventory>(&OWNER)
        .unwrap()
        .0
        .add_item(&data.item_data, 7_600_002, 102030, 3);
    (world, rx, collar)
}

fn extract_result(pkts: &[Vec<u8>]) -> Option<i32> {
    pkts.iter()
        .find(|p| is_ex(p, opcodes::EX_RESULT_PET_EXTRACT_SYSTEM))
        .map(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()))
}

#[test]
fn pet_extract_trades_exp_for_items() {
    let (mut world, mut rx, collar) = extract_world(200_000);
    drain(&mut rx);
    essence::handle_try_pet_extract(&mut world, CID, &collar.to_le_bytes());
    assert_eq!(extract_result(&drain(&mut rx)), Some(1));
    assert_eq!(inventory::count_of(&world, OWNER, EXTRACT_ITEM), 2);
    assert_eq!(inventory::count_of(&world, OWNER, 57), 0);
    assert_eq!(inventory::count_of(&world, OWNER, DEFAULT_FEE), 0);
    assert_eq!(inventory::count_of(&world, OWNER, COLLAR), 0);
    // The bag came over first.
    assert!(pet_bag(&world).is_empty());
    assert_eq!(inventory::count_of(&world, OWNER, 102030), 3);
}

/// Short on the per-item fee: 347 and false, yet the bag has already moved.
#[test]
fn pet_extract_short_fee_still_empties_the_bag() {
    let (mut world, mut rx, collar) = extract_world(199_999);
    drain(&mut rx);
    essence::handle_try_pet_extract(&mut world, CID, &collar.to_le_bytes());
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::INCORRECT_ITEM_COUNT));
    assert_eq!(extract_result(&out), Some(0));
    assert_eq!(inventory::count_of(&world, OWNER, COLLAR), 1);
    assert_eq!(inventory::count_of(&world, OWNER, EXTRACT_ITEM), 0);
    assert_eq!(inventory::count_of(&world, OWNER, 102030), 3);
}

/// The collar of the pet that is out is refused outright.
#[test]
fn pet_extract_refuses_the_summoned_collar() {
    let (mut world, mut rx, collar) = extract_world(200_000);
    let _pet = summon(&mut world, collar);
    drain(&mut rx);
    essence::handle_try_pet_extract(&mut world, CID, &collar.to_le_bytes());
    assert_eq!(extract_result(&drain(&mut rx)), Some(0));
    assert_eq!(inventory::count_of(&world, OWNER, 102030), 0);
}
