//! `AdminMenu` against Java.

use super::*;
use model::components::combat::TargetRef;
use model::components::space::Position;
use server_packets::sm_ids;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn gm(world: &mut World, cmd: &str) {
    crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
}

fn pages(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| decode_npc_html(p)).collect()
}

fn setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, oid, 100);
    drain(&mut gm_rx);
    (world, gm_rx)
}

fn near(world: &World, oid: i32, x: i32, y: i32) -> bool {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x - x).abs() <= 50 && (p.y - y).abs() <= 50
}

/// `//kill_menu` with nothing selected is Java's `NullPointerException`; a
/// player kill opens the character panel, an NPC kill the main menu.
#[test]
fn kill_menu_pages() {
    let (mut world, mut gm_rx) = setup(9301);
    let _p_rx = ingame_player(&mut world, 2, 9302, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);

    gm(&mut world, "admin_kill_menu");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        [
            "Exception during execution of  'admin_kill_menu': java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.WorldObject.asCreature()\" because \"obj\" is null"
        ]
    );

    world.objects.add_components(&9301, TargetRef(Some(9302)));
    gm(&mut world, "admin_kill_menu");
    let page = pages(&drain(&mut gm_rx)).pop().unwrap();
    assert!(page.contains("Character Selection Menu"), "{page}");

    world
        .objects
        .add_components(&9301, TargetRef(Some(NPC_OID)));
    gm(&mut world, "admin_kill_menu");
    let page = pages(&drain(&mut gm_rx)).pop().unwrap();
    assert!(page.contains("Main Admin Menu"), "{page}");
}

/// `//recall_char_menu <name>` brings the player over and clears the GM's
/// target; the party and clan forms answer Java's refusals.
#[test]
fn recall_menus() {
    let (mut world, mut gm_rx) = setup(9303);
    let mut p_rx = ingame_player(&mut world, 2, 9304, 5000, 5000, 0);
    world.objects.add_components(&9303, TargetRef(Some(9304)));
    drain(&mut p_rx);

    gm(&mut world, "admin_recall_char_menu P9304");
    assert!(near(&world, 9304, 0, 0), "recalled to the GM");
    assert!(
        world
            .objects
            .get_component::<TargetRef>(&9303)
            .is_none_or(|t| t.0.is_none()),
        "the GM's target is cleared"
    );
    assert_eq!(pages(&drain(&mut gm_rx)).len(), 1, "one panel");
    assert_eq!(texts(&drain(&mut p_rx)), ["Admin is teleporting you."]);

    gm(&mut world, "admin_recall_party_menu");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Usage: //recall_party_menu <playerName>"]
    );
    gm(&mut world, "admin_recall_party_menu Nobody");
    assert_eq!(
        ids_after_opcode(&drain(&mut gm_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        [sm_ids::INVALID_TARGET]
    );
    set_position(&mut world, 9304, (7000, 7000, 0));
    gm(&mut world, "admin_recall_party_menu P9304");
    assert!(texts(&drain(&mut gm_rx)).contains(&"Player is not in party.".to_string()));
    assert!(near(&world, 9304, 0, 0), "recalled alone");

    gm(&mut world, "admin_recall_clan_menu");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Usage: //recall_clan_menu <playerName>"]
    );
    gm(&mut world, "admin_recall_clan_menu P9304");
    assert!(texts(&drain(&mut gm_rx)).contains(&"Player is not in a clan.".to_string()));
}

/// `//teleport_character_to_menu <name> <x> <y> <z>` moves the player and
/// shows the panel twice; a bad coordinate is the handler's exception line.
#[test]
fn teleport_character_to_menu() {
    let (mut world, mut gm_rx) = setup(9305);
    let _p_rx = ingame_player(&mut world, 2, 9306, 0, 0, 0);

    gm(
        &mut world,
        "admin_teleport_character_to_menu P9306 3000 4000 0",
    );
    assert!(near(&world, 9306, 3000, 4000));
    assert_eq!(pages(&drain(&mut gm_rx)).len(), 2);

    gm(&mut world, "admin_teleport_character_to_menu P9306 1 two 3");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        [
            "Exception during execution of  'admin_teleport_character_to_menu P9306 1 two 3': java.lang.NumberFormatException: For input string: \"two\""
        ]
    );
}
