//! The three pet packets Java sends that the port had no writer for:
//! `ExPetInfo` (a pet as other players see it), `PetInventoryUpdate` (what
//! changed in the pet's bag) and `PetStatusShow` (the owner's click on the
//! summon).

use super::*;
use data::model::components::stats::{CombatStats, Speeds};

/// `0xFE` + `EX_PET_INFO` (0x015E, little-endian).
const EX_PET_INFO_HEADER: [u8; 3] = [0xFE, 0x5E, 0x01];

fn ex_pet_info_of(packets: &[Vec<u8>], pet_oid: i32) -> Option<Vec<u8>> {
    packets
        .iter()
        .find(|p| p.len() >= 7 && p[..3] == EX_PET_INFO_HEADER && p[3..7] == pet_oid.to_le_bytes())
        .cloned()
}

/// `Summon.broadcastNpcInfo` for a pet: the bystander gets `ExPetInfo`, never
/// `SummonInfo`, and its body is `SummonInfo`'s byte for byte (the two Java
/// classes write the same blocks behind different opcodes).
#[test]
fn others_see_a_summoned_pet_as_ex_pet_info() {
    let (mut world, _db, _l) = servitor_world();
    let mut owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut other_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut owner_rx);
    let _ = drain(&mut other_rx);

    let pet_oid = summoned_pet(&mut world);

    let owner_packets = drain(&mut owner_rx);
    let other_packets = drain(&mut other_rx);
    assert!(
        ex_pet_info_of(&owner_packets, pet_oid).is_none(),
        "the owner has the PetInfo view"
    );
    assert!(
        !other_packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SUMMON_INFO),
        "a pet is never sent as SummonInfo"
    );
    let sent = ex_pet_info_of(&other_packets, pet_oid).expect("ExPetInfo to the bystander");
    // `onSpawn`'s `updateAndBroadcastStatus(0)`: value 0, with the summon
    // animation still on (the SUMMONED block) — not the old value 2.
    assert_eq!(sent[7], 0, "value 0 = the spawn broadcast");
    assert_eq!(sent[8..10], 37i16.to_le_bytes(), "mask_bits_37");
    assert_eq!(
        Some(sent.clone()),
        crate::game_loop::servitor::summon_info_packet(&world, pet_oid, OWNER + 1, 0, true),
        "the bystander's own view of the pet"
    );

    let npc = world.comp::<data::model::npc::Npc>(pet_oid);
    let t = npc.template(&world.data).unwrap();
    let pos = *world.position(pet_oid);
    let vitals = *world.vitals(pet_oid);
    let speeds = *world.comp::<Speeds>(pet_oid);
    let combat = *world.comp::<CombatStats>(pet_oid);
    let owner_name = world.player(OWNER).name.clone();
    let name =
        crate::game_loop::servitor::pet::summon_pet_name(&world, pet_oid).unwrap_or_default();
    let build = |pet: bool| {
        server_packets::summon_info(&server_packets::SummonInfoView {
            object_id: pet_oid,
            t,
            pos: &pos,
            vitals: &vitals,
            speeds: &speeds,
            combat: &combat,
            owner_name: &owner_name,
            name: &name,
            value: 0,
            show_summon_animation: true,
            auto_attackable: false,
            relation: 0,
            in_combat: false,
            in_water: false,
            transformation_display_id: 0,
            pvp_flag: 0,
            reputation: 0,
            team: 0,
            clan: None,
            weapon: 0,
            armor: 0,
            abnormal_visuals: &[],
            pet,
        })
    };
    let as_pet = build(true);
    let as_servitor = build(false);
    assert_eq!(as_servitor[0], server_packets::opcodes::SUMMON_INFO);
    assert_eq!(as_pet[..3], EX_PET_INFO_HEADER);
    assert_eq!(as_pet[3..], as_servitor[1..], "SummonInfo's body");
}

/// `Summon.sendInfo` for a non-owner: a pet that comes into someone's view is
/// introduced with `ExPetInfo` too.
#[test]
fn a_pet_coming_into_view_is_introduced_with_ex_pet_info() {
    let (mut world, _db, _l) = servitor_world();
    let _owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);

    let mut late_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut late_rx);
    visibility::on_enter_world(&world, 2, OWNER + 1);

    let packets = drain(&mut late_rx);
    assert!(
        ex_pet_info_of(&packets, pet_oid).is_some(),
        "ExPetInfo sent"
    );
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SUMMON_INFO),
        "and not SummonInfo"
    );
}

/// The `PetInventoryUpdate` packets among `packets`, in send order, each
/// with its index.
fn pet_inventory_updates(packets: &[Vec<u8>]) -> Vec<(usize, Vec<u8>)> {
    packets
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0] == server_packets::opcodes::PET_INVENTORY_UPDATE)
        .map(|(i, p)| (i, p.clone()))
        .collect()
}

/// `AbstractInventoryUpdate.writeItems` with one entry: `byte 0, int 0,
/// int 1`, then the change type, the item mask, object id, item id, the T1
/// byte and the count.
fn assert_one_entry(pkt: &[u8], change: i16, object_id: i32, item_id: i32, count: i64) {
    assert_eq!(pkt[0], 0xB4, "PET_INVENTORY_UPDATE");
    assert_eq!(pkt[1], 0);
    assert_eq!(pkt[2..6], 0i32.to_le_bytes());
    assert_eq!(pkt[6..10], 1i32.to_le_bytes(), "one entry");
    assert_eq!(pkt[10..12], change.to_le_bytes(), "change type");
    assert_eq!(pkt[13..17], object_id.to_le_bytes(), "object id");
    assert_eq!(pkt[17..21], item_id.to_le_bytes(), "item id");
    assert_eq!(pkt[22..30], count.to_le_bytes(), "count");
}

/// Feeding by hand through the pet window. `PetFood.useFood` →
/// `Pet.destroyItem`: the owner is told the pet's food stack went down by one
/// (a modified entry, as the stack survives). What its species does not eat
/// (Java `canEatFoodId`) is refused and kept.
#[test]
fn a_hand_fed_pet_eats_only_its_food_and_sends_pet_inventory_update() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_food(&mut world, 100);
    let pet_oid = plain_wolf(&mut world);
    put_food_in_pet(&mut world, 2);
    world.comp_mut::<PetOf>(pet_oid).fed = 50;
    let food_oid = world.comp::<PetInventory>(OWNER).0.items()[0].object_id;
    let _ = drain(&mut rx);

    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &food_oid.to_le_bytes());
    assert_eq!(fed(&world, pet_oid), 150, "hand-fed one helping");
    let updates = pet_inventory_updates(&drain(&mut rx));
    assert_eq!(updates.len(), 1, "one PetInventoryUpdate");
    assert_one_entry(&updates[0].1, 2, food_oid, WOLF_FOOD, 1);

    world.tick += 20; // past the item flood protector
    world.comp_mut::<PetOf>(pet_oid).fed = 50;
    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &food_oid.to_le_bytes());
    assert_eq!(fed(&world, pet_oid), 150);
    assert_eq!(pet_item_count(&world, WOLF_FOOD), 0, "the last one is gone");

    // No food at all, and another animal's.
    const OTHER_FOOD: i32 = WOLF_FOOD + 90_000;
    insert_adena_template(&mut world);
    let mut other = world.data.item_data.get(WOLF_FOOD).unwrap().clone();
    other.item_id = OTHER_FOOD;
    world.data.item_data.insert_for_test(other);
    world.comp_mut::<PetOf>(pet_oid).fed = 50;
    for (oid, item_id) in [(7_400_001, 57), (7_400_002, OTHER_FOOD)] {
        let item = give_pet_item(&mut world, oid, item_id, 1);
        world.tick += 20;
        crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &item.to_le_bytes());
        assert_eq!(fed(&world, pet_oid), 50, "{item_id}: bar untouched");
        assert_eq!(
            pet_item_count(&world, item_id),
            1,
            "{item_id}: not consumed"
        );
    }
}

/// `Pet.transferItem` (`RequestGetItemFromPet`): a partial take modifies the
/// pet's stack, the rest of it removes the stack, and the pet's update goes
/// out ahead of the owner's `InventoryUpdate`.
#[test]
fn taking_from_the_pet_sends_pet_inventory_update() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_food(&mut world, 100);
    plain_wolf(&mut world);
    put_food_in_pet(&mut world, 5);
    let in_pet = world.comp::<PetInventory>(OWNER).0.items()[0].object_id;
    let _ = drain(&mut rx);

    world.tick += 20;
    crate::game_loop::servitor::handle_get_item_from_pet(
        &mut world,
        CID,
        &transfer_body(in_pet, 2),
    );
    let packets = drain(&mut rx);
    let updates = pet_inventory_updates(&packets);
    assert_eq!(updates.len(), 1);
    assert_one_entry(&updates[0].1, 2, in_pet, WOLF_FOOD, 3);
    let owner_update = packets
        .iter()
        .position(|p| p[0] == 0x21)
        .expect("the owner's InventoryUpdate");
    assert!(updates[0].0 < owner_update, "the pet's update goes first");

    world.tick += 20;
    crate::game_loop::servitor::handle_get_item_from_pet(
        &mut world,
        CID,
        &transfer_body(in_pet, 3),
    );
    let updates = pet_inventory_updates(&drain(&mut rx));
    assert_eq!(updates.len(), 1);
    assert_one_entry(&updates[0].1, 3, in_pet, WOLF_FOOD, 3);
}

/// `PetStatusShow`: `summonType`, then the summon's object id.
fn status_show_of(packets: &[Vec<u8>]) -> Option<&Vec<u8>> {
    packets
        .iter()
        .find(|p| p[0] == server_packets::opcodes::PET_STATUS_SHOW)
}

/// `SummonClick`: the owner clicking their targeted servitor gets
/// `PetStatusShow`, then an `ActionFailed`.
#[test]
fn clicking_your_servitor_opens_its_status_window() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    let _ = drain(&mut rx);

    crate::game_loop::combat::target::npc_chat::interact_with_npc(&mut world, CID, OWNER, servitor);

    let packets = drain(&mut rx);
    let show = status_show_of(&packets).expect("PetStatusShow");
    let summon_type = i32::from(crate::game_loop::servitor::summon_type(&world, servitor));
    let mut expected = vec![0xB1];
    expected.extend_from_slice(&summon_type.to_le_bytes());
    expected.extend_from_slice(&servitor.to_le_bytes());
    assert_eq!(show, &expected);
    let at = packets.iter().position(|p| p == show).unwrap();
    assert!(
        packets[at + 1..]
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "followed by ActionFailed"
    );
}

/// `PetClick`: within 150 the window opens (no `ActionFailed`); beyond it the
/// owner walks up first and nothing opens yet.
#[test]
fn clicking_your_pet_opens_its_status_window_within_150() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);

    world.position_mut(pet_oid).x = 1000;
    let _ = drain(&mut rx);
    crate::game_loop::combat::target::npc_chat::interact_with_npc(&mut world, CID, OWNER, pet_oid);
    assert!(status_show_of(&drain(&mut rx)).is_none(), "too far yet");
    assert!(
        matches!(
            world
                .objects
                .get_component::<data::model::components::combat::Intent>(&OWNER),
            Some(data::model::components::combat::Intent(
                data::model::PlayerIntent::Interact { target_object_id }
            )) if *target_object_id == pet_oid
        ),
        "the owner walks up to the pet"
    );

    world
        .objects
        .remove_component::<data::model::components::combat::Intent>(&OWNER);
    {
        let pos = world.position_mut(pet_oid);
        pos.x = 100;
        pos.y = 0;
    }
    crate::game_loop::combat::target::npc_chat::interact_with_npc(&mut world, CID, OWNER, pet_oid);
    let packets = drain(&mut rx);
    let show = status_show_of(&packets).expect("PetStatusShow");
    let summon_type = i32::from(crate::game_loop::servitor::summon_type(&world, pet_oid));
    assert_eq!(show[1..5], summon_type.to_le_bytes());
    assert_eq!(show[5..9], pet_oid.to_le_bytes());
    assert!(
        !packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "PetClick sends no ActionFailed"
    );
}
