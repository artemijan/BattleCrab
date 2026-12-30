//! `AttackRequest`: what the first click on a target, and one on a ground
//! item, start.

use super::*;
use data::model::components::combat::ItemTargetRef;

const ME: i32 = 28_101;
const MOB: i32 = 28_301;
const MOB_ID: i32 = 92_801;

/// `if (player.getTarget() != target) target.onAction(player)`: the first
/// request selects, the second attacks.
#[test]
fn an_attack_request_selects_first_and_attacks_second() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 20, 0, 0);
    drain(&mut rx);

    handle_attack_request(&mut world, 1, &attack_request_body(MOB));
    assert_eq!(world.comp::<TargetRef>(ME).0, Some(MOB));
    assert!(!world.objects.has_component::<Intent>(&ME), "no attack yet");
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::MY_TARGET_SELECTED
    ));

    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(MOB));
    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(model::PlayerIntent::Attack { .. }))
    ));
}

/// A request on a ground item the player does not hold is the item's click
/// (`ItemAction`): the walk to pick it up, not an attack.
#[test]
fn an_attack_request_on_a_ground_item_walks_to_pick_it_up() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        5,
        0,
        200,
        0,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    assert!(!world.objects.has_component::<ItemTargetRef>(&ME));

    handle_attack_request(&mut world, 1, &attack_request_body(item));

    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(model::PlayerIntent::PickUp { .. }))
    ));
}
