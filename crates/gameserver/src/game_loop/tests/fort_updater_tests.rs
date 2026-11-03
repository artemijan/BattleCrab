//! The Orc Fortress owner's timers (`FortUpdater`) and the fortress's NPC
//! scripts: the gatekeeper and supply officer's first talk, and the orcs
//! sent at the Flag of Aden and at players.

use super::*;
use crate::db::DbCommand;
use crate::game_loop::siege::orc_fortress::{self, ORC_FORTRESS};
use crate::game_loop::siege::{fort_capture, fort_updater};
use crate::model::Player;
use crate::model::fort::Fort;
use crate::scheduler::{ScheduledTask, ms_to_ticks};

const PLAYER: i32 = 4901;
const OTHER: i32 = 4902;
const FAR: i32 = 4903;
const CLAN: i32 = 91;
const NOW: i64 = 20_000 * 86_400_000;
const HOUR: i64 = 3_600_000;

fn updater_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, db_rx, _) = test_world();
    world.data = dist::game_data_owned();
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::orc_fortress::GateKeeper),
        Arc::new(crate::scripts::orc_fortress::LogisticOfficer),
        Arc::new(crate::scripts::orc_fortress::RunnersOrcs),
    ]));
    world.orc_fortress = Some(Fort {
        id: ORC_FORTRESS,
        name: "OrcFortess".into(),
        ..Default::default()
    });
    let rx = ingame_player(&mut world, 1, PLAYER, 111000, -8300, -2349);
    let mut clan = test_clan(CLAN, PLAYER);
    clan.level = 5;
    clan.members.push(clan_member(PLAYER, "M"));
    world.clans.insert(CLAN, clan);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .clan_id = CLAN;
    (world, db_rx, rx)
}

fn owned_since(world: &mut World, since: i64) {
    let f = world.orc_fortress.as_mut().unwrap();
    f.owner_clan_id = CLAN;
    f.last_owned_time = since;
}

fn fort_tasks(world: &World) -> Vec<(u64, ScheduledTask)> {
    world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter(|(_, t)| {
            matches!(
                t,
                ScheduledTask::FortPeriodicUpdate { .. } | ScheduledTask::FortMaxOwnTime { .. }
            )
        })
        .collect()
}

#[test]
fn the_load_resumes_the_period_where_it_was() {
    let (mut world, ..) = updater_world();
    // Held 13 hours: two 6-hour updates gone, the third 5 hours away.
    owned_since(&mut world, NOW - 13 * HOUR);
    fort_updater::schedule_at_load(&mut world, NOW);
    let seq = world.orc_fortress.as_ref().unwrap().updater_seq;
    let tasks = fort_tasks(&world);
    assert!(tasks.contains(&(
        world.tick + ms_to_ticks(5 * HOUR),
        ScheduledTask::FortPeriodicUpdate { clan_id: CLAN, seq }
    )));
    assert!(tasks.contains(&(
        world.tick + ms_to_ticks(HOUR),
        ScheduledTask::FortMaxOwnTime {
            clan_id: CLAN,
            seq,
            repeat: true
        }
    )));
}

#[test]
fn an_owner_past_the_limit_is_removed_a_minute_after_the_load() {
    let (mut world, ..) = updater_world();
    owned_since(&mut world, NOW - 169 * HOUR);
    fort_updater::schedule_at_load(&mut world, NOW);
    let seq = world.orc_fortress.as_ref().unwrap().updater_seq;
    assert_eq!(
        fort_tasks(&world),
        vec![(
            world.tick + ms_to_ticks(60_000i64),
            ScheduledTask::FortMaxOwnTime {
                clan_id: CLAN,
                seq,
                repeat: false
            }
        )]
    );
    fort_updater::handle_max_own_time_at(&mut world, CLAN, seq, false, NOW + 60_000);
    assert_eq!(orc_fortress::owner_clan_id(&world), 0);
    assert_eq!(world.orc_fortress.as_ref().unwrap().last_owned_time, 0);
}

#[test]
fn the_hourly_check_keeps_an_owner_within_the_limit() {
    let (mut world, ..) = updater_world();
    owned_since(&mut world, NOW - 100 * HOUR);
    fort_updater::schedule_at_load(&mut world, NOW);
    let seq = world.orc_fortress.as_ref().unwrap().updater_seq;
    fort_updater::handle_max_own_time_at(&mut world, CLAN, seq, true, NOW + HOUR);
    assert_eq!(orc_fortress::owner_clan_id(&world), CLAN);
    // At 168 hours and a second, it goes.
    fort_updater::handle_max_own_time_at(&mut world, CLAN, seq, true, NOW + 68 * HOUR + 1000);
    assert_eq!(orc_fortress::owner_clan_id(&world), 0);
}

#[test]
fn the_periodic_update_pays_the_owner_until_it_is_gone() {
    let (mut world, mut db_rx, _rx) = updater_world();
    owned_since(&mut world, NOW);
    fort_updater::schedule_for_new_owner(&mut world, CLAN);
    let seq = world.orc_fortress.as_ref().unwrap().updater_seq;
    while db_rx.try_recv().is_ok() {}
    fort_updater::handle_periodic(&mut world, CLAN, seq);
    let count = world.cfg.feature.fortress_blood_oath_count;
    let mut paid = false;
    while let Ok(c) = db_rx.try_recv() {
        if let DbCommand::AddClanBloodOath { clan_id, count: n } = c {
            paid = clan_id == CLAN && n == count;
        }
    }
    assert!(paid);
    // Losing the fortress cancels both timers.
    fort_capture::remove_owner(&mut world);
    let before = fort_tasks(&world).len();
    fort_updater::handle_periodic(&mut world, CLAN, seq);
    fort_updater::handle_max_own_time_at(&mut world, CLAN, seq, true, NOW);
    assert_eq!(fort_tasks(&world).len(), before);
    while let Ok(c) = db_rx.try_recv() {
        assert!(!matches!(c, DbCommand::AddClanBloodOath { .. }));
    }
}

#[test]
fn only_the_owning_clan_may_talk_to_the_gatekeeper_and_officer() {
    let (mut world, _db, mut rx) = updater_world();
    for (oid, npc_id) in [(0x6000_0001, 34146), (0x6000_0002, 34148)] {
        add_test_npc(&mut world, oid, npc_id, "Folk", 80, 111000, -8300, -2349);
        drain(&mut rx);
        assert!(crate::game_loop::quests::dispatch::notify_first_talk(
            &mut world, 1, PLAYER, oid, npc_id
        ));
        let html = served_html(&mut rx).expect("not the owner: noclan.html");
        assert!(html.contains("You do not own this fortress."));
        // The owner's member gets no window at all.
        owned_since(&mut world, NOW);
        drain(&mut rx);
        crate::game_loop::quests::dispatch::notify_first_talk(&mut world, 1, PLAYER, oid, npc_id);
        assert_eq!(served_html(&mut rx), None);
        world.orc_fortress.as_mut().unwrap().owner_clan_id = 0;
    }
}

#[test]
fn a_spawning_runner_goes_for_the_flag_of_aden() {
    let (mut world, ..) = updater_world();
    let (flag, orc) = (0x6000_0010, 0x6000_0011);
    add_test_npc(&mut world, flag, 18397, "Monster", 80, 111074, -8179, -2349);
    add_test_npc(&mut world, orc, 22175, "Monster", 80, 111300, -8900, -2349);
    crate::game_loop::quests::dispatch::notify_spawn(&mut world, orc, 22175);
    assert!(hate_on(&world, orc, flag) > 0.0);
}

#[test]
fn an_orc_seeing_a_player_turns_on_every_player_within_800() {
    let (mut world, ..) = updater_world();
    let _o = ingame_player(&mut world, 2, OTHER, 111600, -8300, -2349);
    let _f = ingame_player(&mut world, 3, FAR, 111000, -9250, -2349);
    let orc = 0x6000_0020;
    add_test_npc(&mut world, orc, 22164, "Monster", 85, 111000, -8400, -2349);
    crate::game_loop::quests::dispatch::handle_creature_see_sweep(&mut world);
    assert!(hate_on(&world, orc, PLAYER) > 0.0);
    assert!(hate_on(&world, orc, OTHER) > 0.0);
    assert_eq!(hate_on(&world, orc, FAR), 0.0);
}
