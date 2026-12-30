//! A GM's shift-click on what is already targeted, on a decoy, and
//! `//fakechat` and `//quest_info`.

use super::shift_click_tests::shift_click;
use super::*;
use data::door_data::DoorOpenMethod;

const GM: i32 = 8401;
const PL: i32 = 8402;

fn gm_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let rx = ingame_player_access(&mut world, 1, GM, 100);
    (world, rx)
}

fn validate_location_of(out: &[Vec<u8>], oid: i32) -> bool {
    out.iter().any(|p| {
        p[0] == server_packets::opcodes::VALIDATE_LOCATION
            && i32::from_le_bytes(p[1..5].try_into().unwrap()) == oid
    })
}

/// §1.1: `DoorShiftClick` and `StaticObjectShiftClick` call `setTarget`
/// unconditionally, and Java's `setTarget` on the unchanged target still sends
/// `ValidateLocation`; the window comes back as well. `PlayerShiftClick` tests
/// "already targeted?" first, but the `//character_info <name>` it runs then
/// calls `setTarget(player)` itself (`showCharacterInfo`).
#[test]
fn a_second_gm_shift_click_on_the_target_revalidates_its_location() {
    const STATIC_OID: i32 = 50102;
    let (mut world, mut rx) = gm_world();
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, DoorOpenMethod::None),
    );
    let _pl = ingame_player(&mut world, 2, PL, 50, 2, 3);
    world.objects.spawn(
        STATIC_OID,
        (
            data::model::static_object::StaticObj {
                object_id: STATIC_OID,
                static_id: 24220001,
                mesh: 0,
            },
            data::model::components::space::Position {
                x: 40,
                y: 2,
                z: 3,
                heading: 0,
            },
        ),
    );

    for (label, oid, window) in [
        ("door", door, true),
        ("static object", STATIC_OID, false),
        ("player", PL, true),
    ] {
        let first = shift_click(&mut world, &mut rx, oid);
        assert!(
            validate_location_of(&first, oid),
            "{label}: the first click selects it"
        );
        let second = shift_click(&mut world, &mut rx, oid);
        assert!(
            validate_location_of(&second, oid),
            "{label}: ValidateLocation again on the unchanged target"
        );
        assert!(
            !has_opcode(&second, server_packets::opcodes::MY_TARGET_SELECTED),
            "{label}: no second selection"
        );
        if window {
            assert!(
                second.iter().any(|p| decode_npc_html(p).is_some()),
                "{label}: its window again"
            );
        } else {
            assert!(
                has_opcode(&second, server_packets::opcodes::STATIC_OBJECT),
                "{label}: shown again"
            );
        }
    }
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
                .has_component::<data::model::components::summons::Decoy>(oid)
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
        gm(world, 1, line);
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

/// Java prints the listener types in registration order: `Ruine` registers
/// its start NPC, then the first-talk one, then the talk one.
#[test]
fn quest_info_lists_the_types_in_registration_order() {
    let (mut world, mut rx) = gm_world();
    drain(&mut rx);
    gm(&mut world, 1, "quest_info Ruine");
    let page = served_html(&mut rx).expect("the page");
    assert!(
        page.contains("3: ON_NPC_QUEST_START, ON_NPC_FIRST_TALK, ON_NPC_TALK"),
        "{page}"
    );
    // A script whose order is the fixed one is not in the table.
    assert_eq!(
        crate::game_loop::quests::java_listener_order(
            "quests/Q00903_TheCallOfAntharas",
            "Q00903_TheCallOfAntharas"
        ),
        None
    );
    // An annotation listener comes first (`initializeAnnotationListeners`
    // runs in `Quest`'s constructor, ahead of the subclass body).
    assert_eq!(
        crate::game_loop::quests::java_listener_order("ai/areas/CrumaTower", "CrumaTower"),
        Some(
            &[
                "ON_CREATURE_DAMAGE_RECEIVED",
                "ON_NPC_SPAWN",
                "ON_ATTACKABLE_ATTACK"
            ][..]
        )
    );
}
