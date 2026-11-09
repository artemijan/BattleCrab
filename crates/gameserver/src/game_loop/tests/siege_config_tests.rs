//! Siege.ini: the relic, the HUD info (siege start, enter world, the hour
//! before), and the attacker respawn delay.

use super::*;

use crate::model::siege::{Siege, SiegeClanType};
use crate::scheduler::ScheduledTask;

const HUD: i16 = server_packets::opcodes::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_HUD_INFO;

/// The HUD's four ints after the opcode.
fn hud_fields(p: &[u8]) -> [i32; 4] {
    let at = |i: usize| i32::from_le_bytes(p[3 + i * 4..7 + i * 4].try_into().unwrap());
    [at(0), at(1), at(2), at(3)]
}

fn huds(out: &[Vec<u8>]) -> Vec<[i32; 4]> {
    out.iter()
        .filter(|p| is_ex(p, HUD))
        .map(|p| hud_fields(p))
        .collect()
}

/// Giran (3) with clan 500 owning it and clan 700 attacking.
fn giran_world() -> (World, UnboundedReceiver<db::DbCommand>) {
    let (mut world, _db_tx, db_rx, _link) = test_world();
    world.castles = vec![castle_row(3, "Giran")];
    let mut siege = Siege::new(3);
    siege.add_clan(500, SiegeClanType::Owner);
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(3, siege);
    world.clans.insert(
        500,
        Clan {
            castle_id: 3,
            ..test_clan(500, 8002)
        },
    );
    world.clans.insert(700, test_clan(700, 8003));
    (world, db_rx)
}

/// `startSiege` spawns Giran's `Siege.ini` relic (36792) and sends every
/// player the HUD: running, and the seconds to the start date plus
/// `SiegeLength` (60 in the dist).
#[test]
fn a_siege_start_spawns_the_relic_and_sends_the_hud() {
    let (mut world, _db) = giran_world();
    world.cfg.siege = crate::config::SiegeConfig::load_from(crate::data::DIST_GAME);
    register_npc_kind(&mut world, 36792, "Npc");
    let now = commons::util::now_millis();
    world.castles[0].siege_date = now + 5_000;
    let mut rx = ingame_player(&mut world, 1, 9001, 0, 0, 0);
    drain(&mut rx);

    crate::game_loop::siege::start_siege(&mut world, 3);

    let relic = world.sieges[&3]
        .spawned_npcs
        .iter()
        .find(|&&oid| crate::game_loop::npc::npc_id_of(&world, oid) == Some(36792))
        .copied()
        .expect("the relic spawned");
    let pos = world.objects.get_component::<Position>(&relic).unwrap();
    assert_eq!((pos.x, pos.y, pos.z), (117_723, 145_089, -2_645));
    assert_eq!(world.sieges[&3].siege_date_at_start, now + 5_000);

    let hud = huds(&drain(&mut rx));
    assert_eq!(hud.len(), 1, "{hud:?}");
    let [castle, running, zero, secs] = hud[0];
    assert_eq!((castle, running, zero), (3, 1, 0));
    let expected = world.cfg.siege.siege_length * 60 + 5;
    assert!(
        (expected - 2..=expected).contains(&secs),
        "{secs} vs {expected}"
    );
}

/// `sendSiegeInfo(player)`: only castles whose siege starts within a day,
/// or runs.
#[test]
fn the_enter_world_hud_lists_sieges_within_a_day_or_running() {
    let (mut world, _db) = giran_world();
    world.castles.push(castle_row(1, "Gludio"));
    world.castles.push(castle_row(2, "Dion"));
    world.sieges.insert(1, Siege::new(1));
    world.sieges.insert(2, Siege::new(2));
    let now = commons::util::now_millis();
    world.castles[0].siege_date = now + 2 * 3_600_000; // Giran: in 2 h
    world.castles[1].siege_date = now + 2 * 86_400_000; // Gludio: in 2 days
    world.castles[2].siege_date = now + 3 * 86_400_000; // Dion: running
    world.sieges.get_mut(&2).unwrap().in_progress = true;
    world.sieges.get_mut(&2).unwrap().siege_date_at_start = now - 600_000;

    let hud: Vec<[i32; 4]> = crate::game_loop::siege::castle_war::siege_hud_infos(&world, now)
        .iter()
        .map(|p| hud_fields(p))
        .collect();
    let length = world.cfg.siege.siege_length * 60;
    assert_eq!(hud, vec![[3, 0, 0, 7_200], [2, 1, 0, length - 600]]);
}

/// `startInfoTask`: armed for an hour before the siege; re-arming
/// supersedes the earlier task, which then fires as a no-op.
#[test]
fn the_info_task_fires_an_hour_before_and_re_arming_cancels_the_old_one() {
    let (mut world, _db) = giran_world();
    let now = commons::util::now_millis();
    world.castles[0].siege_date = now + 3 * 3_600_000;
    let mut rx = ingame_player(&mut world, 1, 9001, 0, 0, 0);
    drain(&mut rx);

    crate::game_loop::siege::start_info_task(&mut world, 3, now);
    crate::game_loop::siege::start_info_task(&mut world, 3, now);
    let seqs: Vec<u64> = world
        .scheduler
        .pending_tasks_for_test()
        .iter()
        .filter_map(|t| match t {
            ScheduledTask::SiegeInfo { castle_id: 3, seq } => Some(*seq),
            _ => None,
        })
        .collect();
    assert_eq!(seqs, vec![1, 2]);

    crate::game_loop::siege::on_siege_info_task(&mut world, 3, 1);
    assert!(huds(&drain(&mut rx)).is_empty(), "the superseded task");
    crate::game_loop::siege::on_siege_info_task(&mut world, 3, 2);
    let hud = huds(&drain(&mut rx));
    assert_eq!(hud.len(), 1);
    assert_eq!(hud[0][..3], [3, 0, 0]);
}

/// A dead attacker of a running siege waits `AttackerRespawn` before the
/// restart, told so; a defender restarts at once.
#[test]
fn a_siege_attacker_waits_the_respawn_delay() {
    let (mut world, _db) = giran_world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.sieges.get_mut(&3).unwrap().in_progress = true;
    world.cfg.siege.attacker_respawn_delay = 5_000;
    let mut attacker_rx = ingame_player(&mut world, 1, 9001, 0, 0, 0);
    let _defender_rx = ingame_player(&mut world, 2, 9002, 10, 10, 0);
    for (oid, clan) in [(9001, 700), (9002, 500)] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = clan;
        world
            .objects
            .get_component_mut::<Vitals>(&oid)
            .unwrap()
            .dead = true;
    }
    refresh_zone_masks(&mut world);
    drain(&mut attacker_rx);
    // Jailed (after the zone pass, which would send them to jail), so
    // `portPlayer` lands on the fixed jail spot (type 27).
    for oid in [9001, 9002] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .jailed = true;
    }
    let pending = |w: &World, oid: i32| {
        w.objects
            .get_component::<Player>(&oid)
            .unwrap()
            .pending_revive
    };

    handle_request_restart_point(&mut world, 1, &0i32.to_le_bytes());
    handle_request_restart_point(&mut world, 2, &0i32.to_le_bytes());
    assert!(!pending(&world, 9001), "the attacker waits");
    assert!(pending(&world, 9002), "the defender restarts");
    let out = drain(&mut attacker_rx);
    assert!(
        out.iter()
            .any(|p| sysmsg_text(p).as_deref() == Some("You will be re-spawned in 5 seconds")),
        "the notice"
    );

    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(5_000u64) + 1);
    assert!(
        pending(&world, 9001),
        "the attacker restarts after the delay"
    );
}
