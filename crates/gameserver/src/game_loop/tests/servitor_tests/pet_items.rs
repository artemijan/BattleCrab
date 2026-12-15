//! The pet window's potions and scrolls (R12h): `ItemSkillsTemplate` with the
//! pet as the user, and `Elixir`'s refusal.

use super::*;
use crate::data::item_data::kinds::{ActionType, EtcItemType, ItemHandler, ItemKind};
use crate::data::item_data::template::ItemTemplate;
use crate::network::server_packets::sm_ids;

const PET_POTION: i32 = 7301;
const PET_SKILL: i32 = 9301;
const POTION_OID: i32 = 7_300_001;

fn potion(world: &mut World, handler: ItemHandler, tradable: bool) {
    let mut t = ItemTemplate::default();
    t.item_id = PET_POTION;
    t.name = "Pet Potion".into();
    t.kind = ItemKind::Etc;
    t.for_npc = true;
    t.is_stackable = true;
    t.handler = handler;
    t.item_skills = vec![(PET_SKILL, 1)];
    t.default_action = ActionType::SkillReduce;
    t.immediate_effect = true;
    t.etc_item_type = EtcItemType::Potion;
    t.reuse_delay = 10_000;
    t.trade_flags.tradable = tradable;
    world.data.item_data.insert_for_test(t);
    world.data.skill_data.insert_for_test(Skill {
        id: PET_SKILL,
        level: 1,
        name: "Pet Heal".into(),
        ..Default::default()
    });
}

/// A pet out of its collar with `count` potions in its bag.
fn pet_with_potions(
    world: &mut World,
    handler: ItemHandler,
    tradable: bool,
) -> (i32, UnboundedReceiver<bytes::Bytes>) {
    let rx = ingame_caster(world, CID, OWNER, 0, 0);
    let collar = give_collar(world);
    register_food(world, 100);
    potion(world, handler, tradable);
    park_collar(world, collar);
    let pet_oid = summon_pet(world, OWNER).unwrap();
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<PetInventory>(&OWNER)
        .unwrap()
        .0
        .add_item(&data.item_data, POTION_OID, PET_POTION, 3);
    (pet_oid, rx)
}

fn potions_left(world: &World) -> i64 {
    world
        .objects
        .get_component::<PetInventory>(&OWNER)
        .unwrap()
        .0
        .count_of(PET_POTION)
}

/// The pet drinks: the owner is told, one potion is spent, and the item's
/// reuse lands on the pet.
#[test]
fn a_pet_drinks_a_potion() {
    let (mut world, _db, _l) = servitor_world();
    let (pet_oid, mut rx) = pet_with_potions(&mut world, ItemHandler::ItemSkills, true);
    drain(&mut rx);

    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &POTION_OID.to_le_bytes());
    assert_eq!(potions_left(&world), 2);
    assert!(has_sm(&drain(&mut rx), sm_ids::YOUR_PET_USES_S1));
    assert!(crate::game_loop::items::item_reuse::remaining_ms(&world, pet_oid, POTION_OID) > 0);
}

/// "Pets can use items only when they are tradable."
#[test]
fn a_pet_cannot_use_an_untradable_item() {
    let (mut world, _db, _l) = servitor_world();
    let (_pet, mut rx) = pet_with_potions(&mut world, ItemHandler::ItemSkills, false);
    drain(&mut rx);

    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &POTION_OID.to_le_bytes());
    assert_eq!(potions_left(&world), 3);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM
    ));
}

/// `Elixir` refuses any user but a player.
#[test]
fn a_pet_cannot_use_an_elixir() {
    let (mut world, _db, _l) = servitor_world();
    let (_pet, mut rx) = pet_with_potions(&mut world, ItemHandler::Elixir, true);
    drain(&mut rx);

    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &POTION_OID.to_le_bytes());
    assert_eq!(potions_left(&world), 3);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM
    ));
}

/// `ItemSkills` asks the owner's Olympiad state, since a pet's `asPlayer()`
/// is its owner.
#[test]
fn a_pet_cannot_use_item_skills_in_its_owner_s_olympiad_match() {
    let (mut world, _db, _l) = servitor_world();
    let (_pet, mut rx) = pet_with_potions(&mut world, ItemHandler::ItemSkills, true);
    start_olympiad_match(&mut world, OWNER, 9999);
    drain(&mut rx);

    crate::game_loop::servitor::handle_pet_use_item(&mut world, CID, &POTION_OID.to_le_bytes());
    assert_eq!(potions_left(&world), 3);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_THAT_ITEM_IN_A_OLYMPIAD_MATCH
    ));
}
