//! E12.4c1: the small `ai/others` scripts on the real dist.

use super::*;
use crate::game_loop::quests;
use crate::model::components::combat::{CoreAiDisabled, Immobilized, SeesThroughSilentMove};
use crate::model::components::skills::Buffs;

const ME: i32 = 6601;
const GIRAN: (i32, i32, i32) = (83400, 148600, -3400);

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    (world, rx)
}

fn spawn(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn_npc_at(world, npc_id, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0).unwrap()
}

#[test]
fn the_blood_queen_sees_through_silent_move() {
    let (mut world, _rx) = setup();
    let queen = spawn(&mut world, 20142);
    assert!(world.objects.has_component::<SeesThroughSilentMove>(&queen));
    let other = spawn(&mut world, 20120);
    assert!(!world.objects.has_component::<SeesThroughSilentMove>(&other));
}

#[test]
fn a_training_dummy_neither_fights_nor_moves() {
    let (mut world, _rx) = setup();
    let dummy = spawn(&mut world, 22183);
    assert!(world.objects.has_component::<CoreAiDisabled>(&dummy));
    assert!(world.objects.has_component::<Immobilized>(&dummy));
}

/// Nobody can wear transformation 258, so the beast goes back at the first
/// two-second check.
#[test]
fn a_divine_beast_goes_back_without_its_transformation() {
    let (mut world, _rx) = setup();
    let beast =
        game_loop::servitor::summon_servitor(&mut world, ME, 14870, 710, 0, 0, 0).expect("beast");
    assert_eq!(game_loop::servitor::servitor_of(&world, ME), Some(beast));
    advance_world(&mut world, 25);
    assert_eq!(game_loop::servitor::servitor_of(&world, ME), None);
}

fn buff_ids(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<Buffs>(&ME)
        .map(|b| b.0.iter().map(|x| x.skill_id).collect())
        .unwrap_or_default()
}

#[test]
fn a_first_login_gets_the_buffs_once() {
    let (mut world, _rx) = setup();
    game_loop::helpers::set_player_var(&mut world, ME, "FIRST_LOGIN_BUFF", "true");
    quests::dispatch::notify_login(&mut world, 1, ME);
    let ids = buff_ids(&world);
    for id in [1068, 1040, 1204, 1086, 1085] {
        assert!(ids.contains(&id), "buff {id}");
    }
    assert!(game_loop::helpers::player_var(&world, ME, "FIRST_LOGIN_BUFF").is_none());

    world
        .objects
        .get_component_mut::<Buffs>(&ME)
        .unwrap()
        .0
        .clear();
    quests::dispatch::notify_login(&mut world, 1, ME);
    assert!(buff_ids(&world).is_empty(), "only the first login");
}

fn wear_mask(world: &mut World, enchant: i32) {
    let obj_id = 0x5100_0001;
    let World { objects, data, .. } = world;
    let inv = objects
        .get_component_mut::<crate::model::inventory::Inventory>(&ME)
        .expect("inventory");
    inv.add_item(&data.item_data, obj_id, 100545, 1);
    inv.equip_item(
        &data.item_data,
        obj_id,
        crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    inv.set_enchant_level(obj_id, enchant);
}

/// A titled level-76+ monster hit and killed by a +8 mask wearer brings out
/// the Ghost Fighter, after the wearer.
#[test]
fn a_phantom_mask_calls_a_ghost_knight() {
    let (mut world, _rx) = setup();
    wear_mask(&mut world, 8);
    let npc_id = (76..=90)
        .flat_map(|level| world.data.npc_data.monsters_of_level(level))
        .find(|t| !t.title.is_empty())
        .map(|t| t.id)
        .expect("a titled monster");
    let npc = spawn(&mut world, npc_id);

    // Unmarked: no knight.
    quests::notify_kill(&mut world, ME, npc, npc_id, false);
    assert!(world.npcs_with_id(22900).is_empty());

    quests::notify_attack(&mut world, ME, npc, npc_id, None, false);
    quests::notify_kill(&mut world, ME, npc, npc_id, false);
    let ghosts = world.npcs_with_id(22900).to_vec();
    assert_eq!(ghosts.len(), 1);
    let hate = world
        .objects
        .get_component::<crate::model::npc::AggroList>(&ghosts[0])
        .and_then(|a| a.0.get(&ME).map(|e| e.hate))
        .unwrap_or(0.0);
    assert_eq!(hate, 500.0);
}
