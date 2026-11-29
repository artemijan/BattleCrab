//! The revenge history (`RevengeHistoryManager`).

use super::*;
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::{inventory, revenge};
use crate::model::components::space::Position;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const VICTIM: i32 = 6001;
const KILLER: i32 = 6002;
const HELPER: i32 = 6003;
const NOW: i64 = 1_793_787_320_123;
const SIX_HOURS: i64 = 21_600_000;

struct Setup {
    world: World,
    db_rx: db::CmdRx,
    victim_rx: UnboundedReceiver<bytes::Bytes>,
    helper_rx: UnboundedReceiver<bytes::Bytes>,
}

fn setup() -> Setup {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4200_0000..0x4200_0200;
    let victim_rx = ingame_player(&mut world, 1, VICTIM, 1000, 2000, -100);
    let _killer_rx = ingame_player(&mut world, 2, KILLER, 5000, 6000, -200);
    let helper_rx = ingame_player(&mut world, 3, HELPER, 9000, 9000, 0);
    Setup {
        world,
        db_rx,
        victim_rx,
        helper_rx,
    }
}

fn entries(world: &World, oid: i32) -> Vec<crate::db::RevengeRow> {
    world.revenge_history.get(&oid).cloned().unwrap_or_default()
}

fn names_body(victim: &str, killer: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_sized_string(victim);
    w.write_sized_string(killer);
    w.into_bytes()
}

fn list_count(out: &[Vec<u8>]) -> Option<i32> {
    out.iter()
        .rfind(|p| is_ex(p, opcodes::EX_PVPBOOK_SHARE_REVENGE_LIST))
        .map(|p| i32::from_le_bytes(p[5..9].try_into().unwrap()))
}

fn position(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y, p.z)
}

#[test]
fn a_kill_by_a_player_opens_one_entry_on_the_killer() {
    let Setup {
        mut world,
        mut victim_rx,
        ..
    } = setup();
    drain(&mut victim_rx);
    crate::game_loop::combat::death::player_do_die(&mut world, VICTIM, KILLER);
    let e = entries(&world, VICTIM);
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].kind, revenge::REVENGE);
    assert_eq!(
        (e[0].killer.name.as_str(), e[0].victim.name.as_str()),
        ("P6002", "P6001")
    );
    assert_eq!(
        (
            e[0].show_location_remaining,
            e[0].teleport_remaining,
            e[0].shared_teleport_remaining
        ),
        (5, 5, 1)
    );
    let out = drain(&mut victim_rx);
    let info = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PVPBOOK_SHARE_REVENGE_NEW_REVENGEINFO))
        .expect("new revenge info");
    assert_eq!(
        i32::from_le_bytes(info[3..7].try_into().unwrap()),
        revenge::REVENGE
    );
    assert_eq!(list_count(&out), Some(1));

    // The same killer again: nothing new. A self-kill: nothing.
    revenge::add_new_kill_at(&mut world, VICTIM, KILLER, NOW);
    assert_eq!(entries(&world, VICTIM).len(), 1);
    crate::game_loop::combat::death::player_do_die(&mut world, KILLER, KILLER);
    assert!(entries(&world, KILLER).is_empty());
}

#[test]
fn an_entry_expires_at_the_next_kill_or_save() {
    let Setup {
        mut world,
        mut db_rx,
        ..
    } = setup();
    revenge::add_new_kill_at(&mut world, VICTIM, KILLER, NOW);
    // Six hours on, to the millisecond, it still stands.
    revenge::add_new_kill_at(&mut world, VICTIM, HELPER, NOW + SIX_HOURS);
    assert_eq!(entries(&world, VICTIM).len(), 2);
    drain_db(&mut db_rx);
    revenge::store_me_at(&mut world, NOW + SIX_HOURS + 1);
    let e = entries(&world, VICTIM);
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].killer.name, "P6003");
    let stored = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            db::DbCommand::StoreRevengeHistory { rows } => Some(rows),
            _ => None,
        })
        .expect("stored");
    assert_eq!(stored, vec![(VICTIM, e[0].clone())]);
}

#[test]
fn the_list_is_only_the_players_own() {
    let Setup {
        mut world,
        mut victim_rx,
        ..
    } = setup();
    revenge::add_new_kill_at(&mut world, VICTIM, KILLER, NOW);
    drain(&mut victim_rx);
    let mut w = PacketWriter::new();
    w.write_i32(KILLER);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PVPBOOK_SHARE_REVENGE_LIST, &w.into_bytes()),
    );
    assert!(drain(&mut victim_rx).is_empty());
    let mut w = PacketWriter::new();
    w.write_i32(VICTIM);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PVPBOOK_SHARE_REVENGE_LIST, &w.into_bytes()),
    );
    let out = drain(&mut victim_rx);
    assert_eq!(list_count(&out), Some(1));
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PVPBOOK_SHARE_REVENGE_LIST))
        .unwrap();
    // The killer's online flag sits 12 bytes from the end.
    assert_eq!(
        i32::from_le_bytes(p[p.len() - 12..p.len() - 8].try_into().unwrap()),
        2
    );
}

#[test]
fn the_first_look_is_free_then_it_costs() {
    let Setup {
        mut world,
        mut victim_rx,
        ..
    } = setup();
    revenge::add_new_kill_at(&mut world, VICTIM, KILLER, NOW);
    inventory::add_inventory_item(&mut world, VICTIM, ADENA_ID, 60_000).unwrap();
    drain(&mut victim_rx);
    let look = |world: &mut World| {
        on_packet(
            world,
            1,
            ex_packet(
                exop::EX_PVPBOOK_SHARE_REVENGE_KILLER_LOCATION,
                &names_body("P6001", "P6002"),
            ),
        )
    };
    look(&mut world);
    let out = drain(&mut victim_rx);
    let loc = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PVPBOOK_SHARE_REVENGE_KILLER_LOCATION))
        .expect("the location");
    // "P6002" (2 + 10 bytes), then x, y, z.
    assert_eq!(i32::from_le_bytes(loc[15..19].try_into().unwrap()), 5000);
    assert_eq!(inventory::adena(&world, VICTIM), 60_000);
    assert_eq!(entries(&world, VICTIM)[0].show_location_remaining, 4);
    look(&mut world);
    assert_eq!(inventory::adena(&world, VICTIM), 10_000);
    assert_eq!(entries(&world, VICTIM)[0].show_location_remaining, 3);
    // 100,000 next: refused, nothing spent.
    look(&mut world);
    assert_eq!(entries(&world, VICTIM)[0].show_location_remaining, 3);
    assert!(has_sm(
        &drain(&mut victim_rx),
        sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA
    ));

    // The killer gone: "offline".
    handle_logout(&mut world, 2);
    look(&mut world);
    assert!(has_sm(
        &drain(&mut victim_rx),
        sm_ids::THE_ENEMY_IS_OFFLINE_AND_CANNOT_BE_FOUND_RIGHT_NOW
    ));
}

#[test]
fn a_teleport_takes_l_coins_and_lands_on_the_killer() {
    let Setup {
        mut world,
        mut victim_rx,
        ..
    } = setup();
    revenge::add_new_kill_at(&mut world, VICTIM, KILLER, NOW);
    inventory::add_inventory_item(&mut world, VICTIM, LCOIN_ID, 100).unwrap();
    drain(&mut victim_rx);
    // Under another name: nothing.
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_PVPBOOK_SHARE_REVENGE_TELEPORT_TO_KILLER,
            &names_body("P6003", "P6002"),
        ),
    );
    assert_eq!(inventory::count_of(&world, VICTIM, LCOIN_ID), 100);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_PVPBOOK_SHARE_REVENGE_TELEPORT_TO_KILLER,
            &names_body("P6001", "P6002"),
        ),
    );
    assert_eq!(inventory::count_of(&world, VICTIM, LCOIN_ID), 90);
    assert_eq!(entries(&world, VICTIM)[0].teleport_remaining, 4);
    assert_eq!(position(&world, VICTIM).0, 5000);
    assert!(crate::game_loop::skills::abnormal::has_abnormal_type(
        &world, VICTIM, "HIDE"
    ));

    // A dead killer is out of reach.
    world
        .objects
        .get_component_mut::<Vitals>(&KILLER)
        .unwrap()
        .dead = true;
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_PVPBOOK_SHARE_REVENGE_TELEPORT_TO_KILLER,
            &names_body("P6001", "P6002"),
        ),
    );
    assert!(has_sm(
        &drain(&mut victim_rx),
        sm_ids::THE_CHARACTER_IS_IN_A_LOCATION_WHERE_IT_IS_IMPOSSIBLE_TO_USE_THIS_FUNCTION
    ));
    assert_eq!(inventory::count_of(&world, VICTIM, LCOIN_ID), 90);
}

#[test]
fn a_help_request_shares_one_teleport_with_the_top_ranked() {
    let Setup {
        mut world,
        mut victim_rx,
        mut helper_rx,
        ..
    } = setup();
    revenge::add_new_kill_at(&mut world, VICTIM, KILLER, NOW);
    inventory::add_inventory_item(&mut world, VICTIM, ADENA_ID, 100_000).unwrap();
    inventory::add_inventory_item(&mut world, HELPER, LCOIN_ID, 100).unwrap();
    // The helper, an offline character and the killer are ranked.
    world.char_ranking.list = [HELPER, 7777, KILLER]
        .into_iter()
        .map(|char_id| crate::model::ranking::RankedChar {
            char_id,
            ..Default::default()
        })
        .collect();
    drain(&mut victim_rx);
    drain(&mut helper_rx);
    let mut body = names_body("P6001", "P6002");
    body.extend_from_slice(&2i32.to_le_bytes());
    revenge::handle_req_share_at(&mut world, 1, &body, NOW + 1000);
    assert_eq!(inventory::adena(&world, VICTIM), 0);
    let own = &entries(&world, VICTIM)[0];
    assert_eq!(
        (own.kind, own.shared, own.share_time),
        (revenge::OWN_HELP_REQUEST, true, NOW + 1000)
    );
    let shared = entries(&world, HELPER);
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].kind, revenge::HELP_REQUEST);
    assert_eq!(
        (
            shared[0].teleport_remaining,
            shared[0].shared_teleport_remaining,
            shared[0].kill_time
        ),
        (0, 1, NOW)
    );
    assert_eq!(entries(&world, 7777).len(), 1, "kept for when they log in");
    assert!(entries(&world, KILLER).is_empty(), "never the killer");
    assert!(
        drain(&mut helper_rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_PVPBOOK_SHARE_REVENGE_NEW_REVENGEINFO))
    );

    // The victim's own teleports are gone; the helper's shared one works once.
    inventory::add_inventory_item(&mut world, VICTIM, LCOIN_ID, 100).unwrap();
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_PVPBOOK_SHARE_REVENGE_TELEPORT_TO_KILLER,
            &names_body("P6001", "P6002"),
        ),
    );
    assert_eq!(inventory::count_of(&world, VICTIM, LCOIN_ID), 100);
    let shared_tp = names_body("P6001", "P6002");
    for _ in 0..2 {
        on_packet(
            &mut world,
            3,
            ex_packet(
                exop::EX_PVPBOOK_SHARE_REVENGE_SHARED_TELEPORT_TO_KILLER,
                &shared_tp,
            ),
        );
    }
    assert_eq!(inventory::count_of(&world, HELPER, LCOIN_ID), 0);
    assert_eq!(position(&world, HELPER).0, 5000);
    assert_eq!(entries(&world, HELPER)[0].shared_teleport_remaining, 0);

    // A second request on the same killer is refused: already shared.
    inventory::add_inventory_item(&mut world, VICTIM, ADENA_ID, 100_000).unwrap();
    revenge::handle_req_share_at(&mut world, 1, &body, NOW + 2000);
    assert_eq!(inventory::adena(&world, VICTIM), 100_000);
}

#[test]
fn a_request_on_an_absent_killer_says_so() {
    let Setup {
        mut world,
        mut victim_rx,
        ..
    } = setup();
    let mut body = names_body("P6001", "Nobody");
    body.extend_from_slice(&1i32.to_le_bytes());
    drain(&mut victim_rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_PVPBOOK_SHARE_REVENGE_REQ_SHARE_REVENGEINFO, &body),
    );
    assert!(has_sm(&drain(&mut victim_rx), sm_ids::S1_CURRENTLY_OFFLINE));
}
