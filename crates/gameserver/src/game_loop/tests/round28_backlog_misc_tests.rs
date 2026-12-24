//! Round 28 backlog: macros, quests and admin
//! (docs/salvation/parity-audit-2026-12-24-round28-backlog-misc.md).

use super::freya_line_tests::{beside, seconds};
use super::level_82_tests::{ERMIAN, by_the_soldier, memo, press, take_up};
use super::talking_island_tests::PLAYER;
use super::*;
use crate::game_loop::client::shortcuts;
use crate::model::components::social::Quests;

/// A macro with a SHORTCUT-type command is stored and echoed, as Java's
/// `RequestMakeMacro` does (the port-only SM 810 refusal is gone).
#[test]
fn a_shortcut_macro_is_accepted() {
    let (mut world, _db_tx, _db_rx, _link) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    shortcuts::handle_request_make_macro(
        &mut world,
        1,
        &make_macro_body(0, "loop", "d", &[(4, 0, 11, "")]),
    );
    let pkt = rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::MACRO_LIST);
    assert_eq!(pkt[1], 1, "ADD");
    let macros = world.objects.get_component::<Macros>(&3001).unwrap();
    assert_eq!(macros.entries.len(), 1);
    assert_eq!(macros.entries[0].commands[0].kind, MacroType::Shortcut);
    assert_eq!(macros.entries[0].commands[0].d2, 11);
}

/// Q454: a soldier struck on the way gasps and still reaches Ermian (Java
/// drops the escort there: J, fixed).
#[test]
fn q454_a_soldier_struck_on_the_way_still_arrives() {
    const GASP: i32 = 1_620_046;
    let (mut world, soldier, mut rxs) = by_the_soldier(1);
    take_up(&mut world, PLAYER, soldier);
    press(&mut world, PLAYER, soldier, "agree2");
    assert_eq!(memo(&world, PLAYER), 2);
    seconds(&mut world, 2);
    drain(&mut rxs[0]);
    combat::npc_receive_damage(
        &mut world,
        soldier,
        PLAYER,
        10.0,
        combat::DamageHit::default(),
    );
    let script_value = world
        .objects
        .get_component::<model::npc::Npc>(&soldier)
        .unwrap()
        .script_value;
    assert_eq!(script_value, 2, "still on the way");
    seconds(&mut world, 3);
    assert!(says(&drain(&mut rxs[0]), GASP));
    beside(&mut world, ERMIAN);
    seconds(&mut world, 3);
    assert_eq!(memo(&world, PLAYER), 4, "saved");
}

/// Q623: a 940–999 roll pays the adena and XP prize instead of taking the
/// ingredients for nothing (J, fixed).
#[test]
fn q623_the_last_band_pays() {
    let q = "Q00623_TheFinestFood";
    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (7199, "Leaf of Flava", true),
            (7200, "Buffalo Meat", true),
            (7201, "Horn of Antelope", true),
        ],
    );
    add_test_npc(&mut world, NPC_OID, 31521, "Folk", 70, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    set_level(&mut world, 3001, 71);
    let bypass = |world: &mut World, button: &str| {
        let command = format!("npc_{NPC_OID}_Script {q} {button}");
        handle_request_bypass_to_server(world, 1, &bypass_body(command.trim_end()));
    };
    bypass(&mut world, "");
    bypass(&mut world, "31521-03.htm");
    assert_eq!(quest_cond(&world, 3001, q), Some(1));
    for item in [7199, 7200, 7201] {
        give_item(&mut world, 3001, 0x0623_0000 + item, item, 100);
    }
    let quests = world.objects.get_component_mut::<Quests>(&3001).unwrap();
    let qs = quests.0.get_mut(q).unwrap();
    qs.vars.insert("cond".into(), "2".into());
    let adena = item_count(&world, 3001, 57);
    world.force_roll(999);
    bypass(&mut world, "31521-06.html");
    assert_eq!(item_count(&world, 3001, 57), adena + 73_000);
    assert_eq!(item_count(&world, 3001, 7199), 0, "the ingredients go");
    assert_eq!(quest_cond(&world, 3001, q), None);
}
