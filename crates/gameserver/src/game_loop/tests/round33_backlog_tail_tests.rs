//! Round 33 backlog, talk-stop/offline-trader tail
//! (`parity-audit-2026-12-24-round33-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use crate::game_loop::combat::target::interact_with_npc;
use crate::game_loop::commerce::offline_trade;
use crate::model::components::space::PathWait;
use crate::network::server_packets::opcodes;

const ME: i32 = 33_101;
const FOLK: i32 = NPC_OID + 3_301;
const FOLK_ID: i32 = 93_301;

fn stop_moves(pkts: &[Vec<u8>]) -> usize {
    pkts.iter().filter(|p| p[0] == opcodes::STOP_MOVE).count()
}

// --- §1: the talk stop counts a path search as moving -------------------------

/// A player whose path search is still out (Java would already be moving)
/// talks to an NPC within reach: the search is dropped and `StopMove` goes
/// out, as `clientStopMoving` does for a moving player.
#[test]
fn talking_during_a_path_search_drops_it() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    let seq = world.next_path_seq();
    world.objects.add_components(&ME, PathWait { seq });
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert_eq!(stop_moves(&drain(&mut rx)), 1);
}

/// An NPC whose own path search is out counts as moving: the talking
/// player gets `stopMove(null)`, whose `StopMove` goes out even though the
/// player stands still.
#[test]
fn talking_to_an_npc_mid_search_stops_the_player() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    let seq = world.next_path_seq();
    world.objects.add_components(&FOLK, PathWait { seq });
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert_eq!(stop_moves(&drain(&mut rx)), 1);
}

/// Neither side moving: no stop at all.
#[test]
fn talking_while_both_stand_sends_no_stop() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert_eq!(stop_moves(&drain(&mut rx)), 0);
}

// --- §2: an offline trader gets the full restore ------------------------------

/// `OfflineTraderTable` loads the shop with `Player.load`, which runs the
/// whole `Player.restore`: an item skill (here a rune's passive) is in
/// place on the restored shop.
#[test]
fn a_restored_offline_trader_has_its_item_skills() {
    const RUNE: i32 = 9601;
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = RUNE;
    t.name = "Rune".into();
    t.etc_item_type = crate::data::item_data::kinds::EtcItemType::EnchtAttrRune;
    t.item_skills = vec![(17569, 1)];
    world.data.item_data.insert_for_test(t);
    let cfg = &mut world.cfg.offline_trade;
    cfg.trade_enable = true;
    cfg.restore_offliners = true;
    cfg.max_days = 0;

    let mut chr = dummy_char(ME, "Shopkeeper");
    chr.x = 100;
    chr.y = 200;
    chr.items = vec![
        item_row_at(0x3300_0001, 1458, 5, "INVENTORY", 0),
        item_row_at(0x3300_0002, RUNE, 1, "INVENTORY", 0),
    ];
    offline_trade::restore_offline_traders(
        &mut world,
        vec![db::OfflineTraderRow {
            char: chr,
            time: 0,
            store_type: 1,
            title: "crystals".into(),
            items: vec![(0x3300_0001, 5, 250)],
        }],
    );

    assert!(world.offline_traders.contains_key(&ME));
    let rows = crate::game_loop::helpers::skill_list_rows(&world, ME).unwrap();
    assert!(
        rows.iter().any(|r| r.id == 17569 && r.level == 1),
        "the rune's skill is granted at restore"
    );
}
