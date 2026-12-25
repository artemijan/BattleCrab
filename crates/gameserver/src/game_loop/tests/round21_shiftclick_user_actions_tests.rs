//! Round 21 parity: the GM shift-click windows, the user actions and the
//! `voice` bypass
//! (`docs/salvation/parity-audit-2026-12-24-round21-shiftclick-user-actions.md`).

use super::*;
use crate::data::door_data::DoorOpenMethod;

const GM: i32 = 8401;
const PL: i32 = 8402;

fn gm_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let rx = ingame_player_access(&mut world, 1, GM, 100);
    (world, rx)
}

fn shift_click(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    oid: i32,
) -> Vec<Vec<u8>> {
    drain(rx);
    handle_action(world, 1, &action_body(oid, 1));
    drain(rx)
}

fn validate_location_of(out: &[Vec<u8>], oid: i32) -> bool {
    out.iter().any(|p| {
        p[0] == server_packets::opcodes::VALIDATE_LOCATION
            && i32::from_le_bytes(p[1..5].try_into().unwrap()) == oid
    })
}

fn texts(out: &[Vec<u8>]) -> Vec<String> {
    out.iter().filter_map(|p| system_message_text(p)).collect()
}

/// §1.1: `DoorShiftClick` calls `setTarget` unconditionally, and Java's
/// `setTarget` on the unchanged target still sends `ValidateLocation`; the
/// window comes back as well.
#[test]
fn a_second_gm_shift_click_on_a_door_revalidates_its_location() {
    let (mut world, mut rx) = gm_world();
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, DoorOpenMethod::None),
    );

    let first = shift_click(&mut world, &mut rx, door);
    assert!(
        validate_location_of(&first, door),
        "the first click selects it"
    );
    let second = shift_click(&mut world, &mut rx, door);

    assert!(
        validate_location_of(&second, door),
        "ValidateLocation again on the unchanged target"
    );
    assert!(
        !has_opcode(&second, server_packets::opcodes::MY_TARGET_SELECTED),
        "no second selection"
    );
    assert!(
        second.iter().any(|p| decode_npc_html(p).is_some()),
        "doorinfo.htm again"
    );
}

/// §1.1, the same for `StaticObjectShiftClick`.
#[test]
fn a_second_gm_shift_click_on_a_static_object_revalidates_its_location() {
    let (mut world, mut rx) = gm_world();
    const STATIC_OID: i32 = 50102;
    world.objects.spawn(
        STATIC_OID,
        (
            crate::model::static_object::StaticObj {
                object_id: STATIC_OID,
                static_id: 24220001,
                mesh: 0,
            },
            crate::model::components::space::Position {
                x: 40,
                y: 2,
                z: 3,
                heading: 0,
            },
        ),
    );
    shift_click(&mut world, &mut rx, STATIC_OID);

    let second = shift_click(&mut world, &mut rx, STATIC_OID);

    assert!(validate_location_of(&second, STATIC_OID));
    assert!(has_opcode(&second, server_packets::opcodes::STATIC_OBJECT));
}

/// §1.1's other half: `PlayerShiftClick` tests "already targeted?" first, but
/// the `//character_info <name>` it runs then calls `setTarget(player)`
/// itself (`showCharacterInfo`), and an unchanged target answers with
/// `ValidateLocation`: a second shift-click on a player revalidates too.
#[test]
fn a_second_gm_shift_click_on_a_player_revalidates_through_character_info() {
    let (mut world, mut rx) = gm_world();
    let _pl = ingame_player(&mut world, 2, PL, 50, 2, 3);
    shift_click(&mut world, &mut rx, PL);

    let second = shift_click(&mut world, &mut rx, PL);

    assert!(validate_location_of(&second, PL));
    assert!(
        second.iter().any(|p| decode_npc_html(p).is_some()),
        "character info again"
    );
}

/// §1.2: a decoy is `InstanceType.Decoy` under `Creature`, so no shift
/// handler serves it: a GM's shift-click is a bare `ActionFailed`, with no
/// NPC info window and no selection.
#[test]
fn a_gm_shift_click_on_a_decoy_does_nothing() {
    let (mut world, mut rx) = gm_world();
    let _pl = ingame_player(&mut world, 2, PL, 0, 0, 0);
    let t = dist::npcs().get(13328).unwrap().clone();
    world.data.npc_data.insert_for_test(t);
    crate::game_loop::npc::decoy::summon(&mut world, PL, 13328, (0, 0, 0), 0);
    let decoy = npc_oids_where(&mut world, |_| true)
        .into_iter()
        .find(|oid| {
            world
                .objects
                .has_component::<crate::model::components::summons::Decoy>(oid)
        })
        .expect("a decoy");

    let out = shift_click(&mut world, &mut rx, decoy);

    assert!(
        out.iter().all(|p| decode_npc_html(p).is_none()),
        "no window"
    );
    assert!(has_opcode(&out, server_packets::opcodes::ACTION_FAIL));
    assert_eq!(
        crate::game_loop::combat::target::current(&world, GM),
        None,
        "the GM's target is left alone"
    );
}

/// §4.1: `AdminFakePlayers` answers even with the fake players off — a bare
/// `//fakechat` gets the usage (Java throws in `substring(15)`; J, fixed), as
/// does a short line; an
/// unknown player "Player not found.", and anything else "Fake player not
/// found." (`FakePlayerData` is empty on this dist).
#[test]
fn fakechat_answers_with_the_fake_players_off() {
    let (mut world, mut rx) = gm_world();
    let _pl = ingame_player(&mut world, 2, PL, 50, 2, 3);
    let mut run = |world: &mut World, line: &str| {
        drain(&mut rx);
        on_packet(world, 1, build_admin(line));
        texts(&drain(&mut rx))
    };

    let bare = run(&mut world, "fakechat");
    assert_eq!(
        bare,
        vec!["Usage: //fakechat playername fpcname message".to_string()]
    );
    assert_eq!(
        run(&mut world, "fakechat P8402 Evi"),
        vec!["Usage: //fakechat playername fpcname message".to_string()]
    );
    assert_eq!(
        run(&mut world, "fakechat Nobody Evi hello there"),
        vec!["Player not found.".to_string()]
    );
    assert_eq!(
        run(&mut world, "fakechat p8402 Evi hello"),
        vec!["Fake player not found.".to_string()],
        "the player lookup ignores case"
    );
}
