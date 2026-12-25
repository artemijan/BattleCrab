//! Round 24 backlog, second half of "Other"
//! (`docs/salvation/parity-audit-2026-12-24-round24-backlog-other-b.md`).

use super::*;

use crate::game_loop::client::flood;
use commons::config::PropertiesParser;
use data::config::flood_protector::{FloodAction, FloodProtectorsConfig};
use network::client_packets::ex_opcodes as exop;

fn set_flood_config(world: &mut World, ini: &str) {
    world.cfg.flood_protector = FloodProtectorsConfig::from_parser(
        &PropertiesParser::from_content("FloodProtector.ini", ini),
    );
}

/// The slot was not charged by what came before: the next check passes,
/// the one after it does not.
fn assert_uncharged(world: &mut World, action: FloodAction) {
    assert!(
        flood::gate(world, 1, action),
        "the dropped packet charged nothing"
    );
    assert!(!flood::gate(world, 1, action), "the window is live");
}

/// An empty bypass is refused ahead of `canUseServerBypass`, so it does not
/// use up the window.
#[test]
fn an_empty_bypass_does_not_charge_the_bypass_window() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorServerBypassInterval = 6000\n");
    let _rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    on_packet(
        &mut world,
        1,
        [vec![cop::REQUEST_BYPASS_TO_SERVER], bypass_body("")].concat(),
    );
    assert_uncharged(&mut world, FloodAction::ServerBypass);
}

/// `RequestPetUseItem` without a pet returns ahead of `canUseItem`.
#[test]
fn a_pet_item_request_without_a_pet_does_not_charge_the_item_window() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorUseItemInterval = 6000\n");
    let _rx = ingame_player(&mut world, 1, 5002, 0, 0, 0);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::REQUEST_PET_USE_ITEM],
            1234i32.to_le_bytes().to_vec(),
        ]
        .concat(),
    );
    assert_uncharged(&mut world, FloodAction::UseItem);
}

/// `RequestPackageSend` to a character of another account returns ahead of
/// `canPerformTransaction`.
#[test]
fn a_freight_to_a_stranger_does_not_charge_the_transaction_window() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    let _rx = ingame_player(&mut world, 1, 5003, 0, 0, 0);
    let mut w = PacketWriter::new();
    w.write_i32(777_777); // not one of the account's characters
    w.write_i32(1);
    w.write_i32(9_000_001);
    w.write_i64(1);
    on_packet(
        &mut world,
        1,
        [vec![cop::REQUEST_PACKAGE_SEND], w.into_bytes()].concat(),
    );
    assert_uncharged(&mut world, FloodAction::Transaction);
}

/// The three post-attachment packets return while mail is off, ahead of
/// `canPerformTransaction`.
#[test]
fn a_post_attachment_with_mail_off_does_not_charge_the_transaction_window() {
    let (mut world, ..) = test_world();
    set_flood_config(&mut world, "FloodProtectorTransactionInterval = 6000\n");
    world.cfg.general.allow_mail = false;
    let _rx = ingame_player(&mut world, 1, 5004, 0, 0, 0);
    for sub in [
        exop::REQUEST_POST_ATTACHMENT,
        exop::REQUEST_REJECT_POST_ATTACHMENT,
        exop::REQUEST_CANCEL_POST_ATTACHMENT,
    ] {
        on_packet(
            &mut world,
            1,
            [
                vec![cop::EX_PACKET],
                sub.to_le_bytes().to_vec(),
                1i32.to_le_bytes().to_vec(),
            ]
            .concat(),
        );
    }
    assert_uncharged(&mut world, FloodAction::Transaction);
}

/// `checkIfDoorsBetween` skips a dead instance copy, even once it is shut
/// again.
#[test]
fn a_dead_instance_door_copy_no_longer_blocks() {
    let (mut world, ..) = test_world();
    std::sync::Arc::get_mut(&mut world.geo)
        .unwrap()
        .doors
        .register(
            42,
            [495, 505, 505, 495],
            [-300, -300, 300, 300],
            -100,
            300,
            true,
        );
    let doors = &world.geo.doors;
    let (from, to) = ((0, 0, 0), (1000, 0, 0));
    doors.set_open_in(7, 42, false);
    assert!(
        doors.check_doors_between(7, from, to, false),
        "the closed copy blocks"
    );
    doors.set_dead_in(7, 42, true);
    assert!(
        !doors.check_doors_between(7, from, to, false),
        "a dead copy does not"
    );
    doors.set_open_in(7, 42, true);
    doors.set_open_in(7, 42, false);
    assert!(
        !doors.check_doors_between(7, from, to, false),
        "shut again, it is still dead"
    );
    assert!(
        !doors.check_doors_between(0, from, to, false),
        "the world's door is open and alive"
    );
}

/// `checkIfFenceBetween` reads the start region's fences only: a fence two
/// regions or more from where the way starts is not seen.
#[test]
fn a_fence_counts_only_near_the_start_of_the_way() {
    let (world, ..) = test_world();
    // Centre (10000, 1000): region (4, 0); regions are 2048 wide.
    world.geo.fences.close(geo::fences::FenceShape {
        object_id: 1,
        instance: 0,
        min: (9950, 700),
        max: (10050, 1300),
        z: 0,
    });
    assert!(
        world
            .geo
            .fences
            .check_between(0, (7000, 1000, 0), (13000, 1000, 0)),
        "from region 3, next to the fence's"
    );
    assert!(
        !world
            .geo
            .fences
            .check_between(0, (5000, 1000, 0), (13000, 1000, 0)),
        "from region 2, the fence is not in the start region's list"
    );
}

/// `StringUtil.isAlphaNumeric`: letters and decimal digits of any script, in
/// the Basic Multilingual Plane; not Roman numerals or superscripts.
#[test]
fn clan_and_alliance_names_take_letters_and_decimal_digits_only() {
    use commons::util::is_alpha_numeric;
    assert!(is_alpha_numeric("Knights2"));
    assert!(is_alpha_numeric("名前"));
    assert!(is_alpha_numeric("١٢٣"), "Arabic-Indic digits are Nd");
    assert!(!is_alpha_numeric(""));
    assert!(!is_alpha_numeric("Ⅻ"), "a Roman numeral is Nl");
    assert!(!is_alpha_numeric("x²"), "a superscript is No");
    assert!(!is_alpha_numeric("a b"));
    assert!(!is_alpha_numeric("𠀀"), "two surrogates in Java");
}

/// `despawn_group` calls off the group's pending respawns without touching
/// the timer queue: the armed task is stale and does nothing when it fires,
/// and a respawn armed afterwards is live.
#[test]
fn a_despawned_group_s_respawns_go_stale_without_a_queue_rebuild() {
    let (mut world, ..) = test_world();
    crate::game_loop::npc::death::schedule_line_respawn(&mut world, (3, 1, 0), (5, 5), None);
    let queued = world.scheduler.len();
    crate::game_loop::npc::spawn_scripts::despawn_group(&mut world, 3, 1);
    assert_eq!(world.scheduler.len(), queued, "the queue is left alone");
    let epochs: Vec<u32> = world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .filter_map(|t| match t {
            crate::game_loop::scheduler::ScheduledTask::NpcRespawn {
                spawn_idx: 3,
                group_idx: 1,
                epoch,
                ..
            } => Some(epoch),
            _ => None,
        })
        .collect();
    assert_eq!(epochs, vec![0]);
    assert_eq!(world.respawn_epochs.get(&(3, 1)), Some(&1), "now stale");

    crate::game_loop::npc::death::schedule_line_respawn(&mut world, (3, 1, 0), (5, 5), None);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(
                t,
                crate::game_loop::scheduler::ScheduledTask::NpcRespawn { epoch: 1, .. }
            )),
        "a later respawn carries the new generation"
    );
}

/// The offline traders are the boot stream's last event, and only they
/// release the login link (`LoginServerThread.start()` closes the boot).
#[test]
fn the_offline_traders_release_the_login_link() {
    let (mut world, ..) = test_world();
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    world.login.ready = Some(tx);
    handle_db_event(
        &mut world,
        DbEvent::OfflineTradersLoaded {
            traders: Vec::new(),
        },
    );
    assert!(rx.try_recv().is_ok(), "released");
}
