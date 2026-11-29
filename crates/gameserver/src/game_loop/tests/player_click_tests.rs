//! `Action` on a player (`PlayerClick`, `PlayerShiftClick`) and the
//! `Action` packet's own refusals.

use super::*;
use crate::model::PlayerIntent;
use crate::model::components::combat::{Intent, LockedTarget};
use crate::model::components::player::{AdminFlags, Observing};
use crate::model::components::social::{PendingRequest, RequestKind};
use crate::model::components::space::{InstanceId, Position};
use crate::network::server_packets::sm_ids;

const A: i32 = 3101;
const B: i32 = 3102;

fn two_players() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    let rx = ingame_player(&mut world, 1, A, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, B, 0, 0, 0);
    (world, rx)
}

fn click(world: &mut World, target: i32) {
    handle_action(world, 1, &action_body(target, 0));
}

fn target_of(world: &World) -> Option<i32> {
    world.objects.get_component::<TargetRef>(&A).unwrap().0
}

fn intent(world: &World) -> Option<PlayerIntent> {
    world.objects.get_component::<Intent>(&A).map(|i| i.0)
}

fn place(world: &mut World, oid: i32, x: i32) {
    let pos = world.objects.get_component_mut::<Position>(&oid).unwrap();
    pos.x = x;
}

/// A spectator is told why; a bot-penalised player is refused.
#[test]
fn a_spectator_cannot_click() {
    let (mut world, mut rx) = two_players();
    world.objects.add_components(
        &A,
        Observing {
            return_pos: (0, 0, 0),
        },
    );
    drain(&mut rx);
    click(&mut world, B);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_SPECTATOR_MODE
    ));
    assert_eq!(target_of(&world), None);
}

/// Another instance, a hidden non-party player, or a pending request to
/// answer: the click is refused.
#[test]
fn the_action_packet_refuses_what_java_refuses() {
    let (mut world, _rx) = two_players();
    world.objects.add_components(&B, InstanceId(5));
    click(&mut world, B);
    assert_eq!(target_of(&world), None, "other instance");
    world.objects.remove_component::<InstanceId>(&B);

    world.objects.add_components(
        &B,
        AdminFlags {
            hidden: true,
            ..Default::default()
        },
    );
    click(&mut world, B);
    assert_eq!(target_of(&world), None, "hidden");
    world.objects.remove_component::<AdminFlags>(&B);

    world.objects.add_components(
        &A,
        PendingRequest {
            kind: RequestKind::FriendInvite,
            other: B,
            answerer: true,
            seq: 1,
        },
    );
    click(&mut world, B);
    assert_eq!(target_of(&world), None, "answering a request");
    world.objects.remove_component::<PendingRequest>(&A);

    click(&mut world, B);
    assert_eq!(target_of(&world), Some(B));
}

/// A taunted player may not click another player.
#[test]
fn a_locked_target_refuses_another_player() {
    let (mut world, mut rx) = two_players();
    world.objects.add_components(&A, LockedTarget(9999));
    drain(&mut rx);
    click(&mut world, B);
    assert!(has_sm(&drain(&mut rx), sm_ids::FAILED_TO_CHANGE_ENMITY));
    assert_eq!(target_of(&world), None);
}

/// The second click attacks an auto-attackable player, unless the cursed
/// weapon rule stands between them.
#[test]
fn the_second_click_attacks_a_chaotic_player() {
    let (mut world, _rx) = two_players();
    world
        .objects
        .get_component_mut::<Player>(&B)
        .unwrap()
        .reputation = -100;
    click(&mut world, B);
    click(&mut world, B);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Attack {
            target_object_id: B
        })
    );

    world.objects.remove_component::<Intent>(&A);
    {
        let b = world.objects.get_component_mut::<Player>(&B).unwrap();
        b.cursed_weapon_equipped_id = 8190;
        b.reputation = -100;
    }
    world.objects.get_component_mut::<Player>(&A).unwrap().level = 20;
    click(&mut world, B);
    assert_eq!(intent(&world), None, "under 21 never attacks the cursed");
}

/// The second click on a peaceful player follows them: a walk once out of
/// `Rnd.get(50, 100)`, given up past 3000.
#[test]
fn the_second_click_follows_a_peaceful_player() {
    let (mut world, _rx) = two_players();
    place(&mut world, B, 1000);
    click(&mut world, B);
    world.force_roll(0);
    click(&mut world, B);
    assert!(matches!(
        intent(&world),
        Some(PlayerIntent::Follow {
            target_object_id: B,
            ..
        })
    ));
    assert!(
        world
            .objects
            .has_component::<crate::model::components::space::Movement>(&A),
        "walking over"
    );

    place(&mut world, B, 5000);
    advance_ticks(&mut world, 10);
    crate::game_loop::combat::player_combat_tick(&mut world);
    assert_eq!(intent(&world), None, "past 3000 the follow ends");
}

/// A seated player does not follow.
#[test]
fn a_seated_player_does_not_follow() {
    let (mut world, _rx) = two_players();
    click(&mut world, B);
    world
        .objects
        .get_component_mut::<Player>(&A)
        .unwrap()
        .sitting = true;
    click(&mut world, B);
    assert_eq!(intent(&world), None);
}

/// The second click on a store walks over first; the store opens on
/// arrival.
#[test]
fn a_store_opens_on_arrival() {
    use crate::model::inventory::Inventory;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut seller_rx = ingame_player_access(&mut world, 2, B, 0);
    let mut rx = ingame_player_access(&mut world, 1, A, 0);
    inventory::add_inventory_item(&mut world, B, 1458, 10).unwrap();
    let crystal = item_oid(&world, B, 1458);
    let mut w = PacketWriter::new();
    w.write_u8(cop::SET_PRIVATE_STORE_LIST_SELL);
    w.write_i32(0);
    w.write_i32(1);
    w.write_i32(crystal);
    w.write_i64(4);
    w.write_i64(100);
    w.write_string("");
    on_packet(&mut world, 2, w.into_bytes());
    drain(&mut seller_rx);
    assert!(world.objects.get_component::<Inventory>(&B).is_some());
    place(&mut world, A, 400);
    click(&mut world, B);
    drain(&mut rx);

    click(&mut world, B);
    assert!(matches!(
        intent(&world),
        Some(PlayerIntent::Interact {
            target_object_id: B
        })
    ));
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_LIST),
        "not before arriving"
    );
    advance_world(&mut world, 100);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_LIST)
    );
}

/// A GM's shift-click selects the player and opens `charinfo.htm`; anyone
/// else's only selects.
#[test]
fn a_gm_shift_click_opens_the_character_info() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, A, 100);
    let _b = ingame_player_access(&mut world, 2, B, 0);
    drain(&mut rx);
    handle_action(&mut world, 1, &action_body(B, 1));
    assert_eq!(target_of(&world), Some(B));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
    );

    let (mut world, mut rx) = two_players();
    handle_action(&mut world, 1, &action_body(B, 1));
    handle_action(&mut world, 1, &action_body(B, 1));
    assert_eq!(target_of(&world), Some(B));
    assert_eq!(intent(&world), None, "a shift-click never follows");
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
    );
}
