//! The Orc Fortress battle: the schedule, the countdown, the start, the
//! Greg sentries, the end and the login HUD.

use super::*;
use crate::game_loop::siege::orc_fortress::{self, ORC_FORTRESS};
use crate::model::Player;
use crate::model::fort::Fort;
use crate::model::npc::Npc;
use crate::network::server_packets::{opcodes, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use commons::network::PacketReader;

const PLAYER: i32 = 4601;
const DAY: i64 = 86_400_000;
/// Inside the battlefield.
const FIELD: (i32, i32, i32) = (111000, -15500, -1000);

fn fort_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_4000;
    world.cfg.orc_fortress.hour = 10;
    world.cfg.orc_fortress.minute = 54;
    world.orc_fortress = Some(Fort {
        id: ORC_FORTRESS,
        name: "OrcFortess".into(),
        ..Default::default()
    });
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn fort(world: &World) -> &Fort {
    world.orc_fortress.as_ref().unwrap()
}

/// `HH:MM` on day 20,000.
fn at(hour: i64, minute: i64) -> i64 {
    20_000 * DAY + hour * 3_600_000 + minute * 60_000
}

/// The live NPCs of every group named `name`.
fn in_group(world: &mut World, name: &str) -> Vec<i32> {
    let groups: Vec<(usize, usize)> = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .flat_map(|(s, t)| {
            t.groups
                .iter()
                .enumerate()
                .filter(|(_, g)| g.name.as_deref() == Some(name))
                .map(move |(g, _)| (s, g))
        })
        .collect();
    let mut out = Vec::new();
    world.objects.for_each_mut::<&Npc>(|npc| {
        if groups.contains(&(npc.spawn_ref.0, npc.spawn_ref.1)) {
            out.push(npc.object_id);
        }
    });
    out
}

fn preparation_npcs(world: &mut World) -> usize {
    let World { objects, data, .. } = world;
    let mut n = 0;
    objects.for_each_mut::<&Npc>(|npc| {
        if data.spawn_data.spawns[npc.spawn_ref.0].name.as_deref()
            == Some("orc_fortress_preparation_npcs")
        {
            n += 1;
        }
    });
    n
}

fn countdowns(world: &World) -> Vec<(u64, i32)> {
    world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter_map(|(tick, t)| match t {
            ScheduledTask::OrcFortressCountdown { time } => Some((tick, time)),
            _ => None,
        })
        .collect()
}

fn huds(out: &[Vec<u8>]) -> Vec<(i32, i32, i32, i32)> {
    out.iter()
        .filter(|p| is_ex(p, opcodes::EX_ADEN_FORTRESS_SIEGE_HUD_INFO))
        .map(|p| {
            let mut r = PacketReader::new(&p[3..]);
            (
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
            )
        })
        .collect()
}

fn move_to(world: &mut World, (x, y, z): (i32, i32, i32)) {
    let p = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&PLAYER)
        .unwrap();
    (p.x, p.y, p.z) = (x, y, z);
}

#[test]
fn the_load_sets_the_battle_for_the_next_time_and_spawns_the_preparation() {
    let (mut world, _rx) = fort_world();
    orc_fortress::check_auto_task(&mut world, at(10, 0));
    assert_eq!(fort(&world).siege_date, at(10, 54));
    assert!(!fort(&world).in_preparation);
    assert!(preparation_npcs(&mut world) > 0);
    // 54 minutes off: the 20-minute step, 34 minutes on.
    assert_eq!(
        countdowns(&world),
        [(world.tick + ms_to_ticks(34 * 60_000i64), 1200)]
    );

    // Past the time: tomorrow's.
    let (mut world, _rx) = fort_world();
    orc_fortress::check_auto_task(&mut world, at(11, 0));
    assert_eq!(fort(&world).siege_date, at(10, 54) + DAY);
}

#[test]
fn a_load_inside_the_last_20_minutes_starts_the_preparation() {
    let (mut world, mut rx) = fort_world();
    let now = at(10, 47);
    orc_fortress::check_auto_task(&mut world, now);
    assert!(fort(&world).in_preparation);
    assert_eq!(
        huds(&drain(&mut rx)),
        [(ORC_FORTRESS, 0, (now as i32) / 1000, 420)]
    );
    // Seven minutes: the five-minute step, two minutes on.
    assert_eq!(
        countdowns(&world),
        [(world.tick + ms_to_ticks(120_000i64), 300)]
    );
}

#[test]
fn the_countdown_reaches_the_owner_clan_and_the_hud_everyone() {
    let (mut world, mut rx) = fort_world();
    const CLAN: i32 = 77;
    let mut clan = test_clan(CLAN, PLAYER);
    clan.members.push(clan_member(PLAYER, "P"));
    world.clans.insert(CLAN, clan);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .clan_id = CLAN;
    world.orc_fortress.as_mut().unwrap().owner_clan_id = CLAN;
    orc_fortress::handle_countdown(&mut world, 1200);
    assert!(fort(&world).in_preparation);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_MIN));
    assert_eq!(huds(&out).len(), 1);
    assert_eq!(countdowns(&world)[0].1, 600);
    orc_fortress::handle_countdown(&mut world, 30);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_FORTRESS_BATTLE_STARTS_IN_S1_SEC
    ));
    // Not the owner's: nothing but the HUD.
    world.orc_fortress.as_mut().unwrap().owner_clan_id = 0;
    orc_fortress::handle_countdown(&mut world, 600);
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn the_battle_fills_the_fortress_and_makes_it_a_combat_zone() {
    let (mut world, mut rx) = fort_world();
    move_to(&mut world, FIELD);
    assert!(!crate::game_loop::combat::pvp::in_pvp_zone(&world, PLAYER));
    orc_fortress::handle_countdown(&mut world, 0);
    assert!(fort(&world).in_progress);
    assert!(!fort(&world).in_preparation);
    assert_eq!(fort(&world).siege_date, 0);
    let monsters = in_group(&mut world, "orc_fortress");
    assert!(!monsters.is_empty());
    let npc = world.objects.get_component::<Npc>(&monsters[0]).unwrap();
    assert_eq!((npc.respawn_secs, npc.respawn_random_secs), (5, 0));
    let runner = in_group(&mut world, "orc_runners")[0];
    let npc = world.objects.get_component::<Npc>(&runner).unwrap();
    assert_eq!((npc.respawn_secs, npc.respawn_random_secs), (8, 7));
    assert!(!in_group(&mut world, "orc_fortress_inside").is_empty());
    assert!(!in_group(&mut world, "orc_fortress_jeras_guards").is_empty());
    let out = drain(&mut rx);
    assert_eq!(huds(&out), [(ORC_FORTRESS, 1, 0, 1800)]);
    assert!(has_sm(
        &out,
        sm_ids::SEAL_THE_SEAL_TOWER_AND_CONQUER_ORC_FORTRESS
    ));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE));
    assert!(crate::game_loop::combat::pvp::in_pvp_zone(&world, PLAYER));
    // Greg at 20 minutes, the end at 30.
    let seq = fort(&world).seq;
    let pending = world.scheduler.pending_for_test();
    assert!(pending.contains(&(
        world.tick + ms_to_ticks(20 * 60_000i64),
        ScheduledTask::OrcFortressGregSpawn { seq }
    )));
    assert!(pending.contains(&(
        world.tick + ms_to_ticks(30 * 60_000i64),
        ScheduledTask::OrcFortressSiegeEnd { seq }
    )));
}

#[test]
fn the_flag_sentries_come_once_without_respawn() {
    let (mut world, _rx) = fort_world();
    orc_fortress::start_siege(&mut world, at(10, 54));
    let seq = fort(&world).seq;
    orc_fortress::handle_greg_spawn(&mut world, seq + 1);
    assert!(in_group(&mut world, "orc_fortress_greg_upper_left").is_empty());
    orc_fortress::handle_greg_spawn(&mut world, seq);
    for group in [
        "orc_fortress_greg_upper_left",
        "orc_fortress_greg_upper_right",
        "orc_fortress_greg_bottom_right",
    ] {
        let gregs = in_group(&mut world, group);
        assert_eq!(gregs.len(), 1, "{group}");
        let npc = world.objects.get_component::<Npc>(&gregs[0]).unwrap();
        assert_eq!(npc.respawn_secs, 0);
    }
}

#[test]
fn the_end_clears_the_fortress_and_sends_strangers_to_town() {
    let (mut world, mut rx) = fort_world();
    orc_fortress::check_auto_task(&mut world, at(10, 0));
    orc_fortress::start_siege(&mut world, at(10, 54));
    let seq = fort(&world).seq;
    orc_fortress::handle_greg_spawn(&mut world, seq);
    move_to(&mut world, FIELD);
    drain(&mut rx);
    let now = at(11, 24);
    orc_fortress::end_siege(&mut world, now);
    assert!(!fort(&world).in_progress);
    assert!(!fort(&world).preparation_spawned);
    assert_eq!(fort(&world).siege_date, now + 180 * 60_000);
    for group in [
        "orc_fortress",
        "orc_runners",
        "orc_fortress_inside",
        "orc_fortress_jeras_guards",
        "orc_fortress_greg_upper_left",
    ] {
        assert!(in_group(&mut world, group).is_empty(), "{group}");
    }
    assert_eq!(preparation_npcs(&mut world), 0);
    assert!(!in_group(&mut world, "orc_fortress_owner_npcs").is_empty());
    let pos = crate::game_loop::space::position::pos_of(&world, PLAYER).unwrap();
    assert_ne!(pos, FIELD);
    assert!(!crate::game_loop::combat::pvp::in_pvp_zone(&world, PLAYER));
    assert_eq!(huds(&drain(&mut rx)), [(ORC_FORTRESS, 0, 0, 0)]);
    // A stale end, and the next one, do nothing.
    orc_fortress::handle_siege_end(&mut world, seq);
    orc_fortress::end_siege(&mut world, now);
    assert!(!fort(&world).in_progress);
    // A monster's pending respawn stays down.
    let (s, g) = world
        .spawn_respawn_overrides
        .iter()
        .find(|(_, v)| **v == (0, 0))
        .map(|(k, _)| *k)
        .unwrap();
    crate::game_loop::npc::handle_npc_respawn(&mut world, s, g, 0);
    let mut back = false;
    world.objects.for_each_mut::<&Npc>(|npc| {
        back |= (npc.spawn_ref.0, npc.spawn_ref.1) == (s, g);
    });
    assert!(!back);
}

#[test]
fn a_login_shows_the_countdown_or_the_battle() {
    let (mut world, mut rx) = fort_world();
    orc_fortress::on_enter_world(&mut world, PLAYER, at(10, 40));
    assert!(huds(&drain(&mut rx)).is_empty());
    let f = world.orc_fortress.as_mut().unwrap();
    f.in_preparation = true;
    f.siege_date = at(10, 54);
    orc_fortress::on_enter_world(&mut world, PLAYER, at(10, 44));
    assert_eq!(
        huds(&drain(&mut rx)),
        [(ORC_FORTRESS, 0, (at(10, 44) as i32) / 1000, 600)]
    );
    let f = world.orc_fortress.as_mut().unwrap();
    f.in_preparation = false;
    f.in_progress = true;
    f.siege_end = at(11, 24);
    orc_fortress::on_enter_world(&mut world, PLAYER, at(11, 4));
    assert_eq!(
        huds(&drain(&mut rx)),
        [(ORC_FORTRESS, 1, (at(11, 4) as i32) / 1000, 1200)]
    );
}

#[test]
fn off_the_battle_is_never_set() {
    let (mut world, _rx) = fort_world();
    world.cfg.orc_fortress.enabled = false;
    world.orc_fortress.as_mut().unwrap().siege_date = at(9, 0);
    orc_fortress::check_auto_task(&mut world, at(10, 0));
    assert_eq!(fort(&world).siege_date, 0);
    assert!(countdowns(&world).is_empty());
    assert_eq!(preparation_npcs(&mut world), 0);
}
