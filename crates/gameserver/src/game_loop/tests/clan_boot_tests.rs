use super::*;

use data::model::clan::{CREST_TYPE_ALLY, CREST_TYPE_PLEDGE, CREST_TYPE_PLEDGE_LARGE, Crest};
use data::model::clan_entry::PledgeRecruitInfo;

fn crest(id: i32, kind: i32) -> Crest {
    Crest {
        id,
        data: vec![1, 2, 3],
        kind,
    }
}

#[test]
fn boot_drops_unused_crests_and_clears_missing_ones() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    let mut c1 = test_clan(1, 3001);
    c1.crest_id = 5;
    c1.crest_large_id = 7; // no such row
    let mut c2 = test_clan(2, 3002);
    c2.ally_crest_id = 6; // a row of an unknown type
    world.clans.insert(1, c1);
    world.clans.insert(2, c2);
    drain_db(&mut db_rx);

    crate::game_loop::clans::crests::load_crests(
        &mut world,
        vec![
            crest(9, CREST_TYPE_ALLY),
            crest(6, 9),
            crest(5, CREST_TYPE_PLEDGE),
            crest(3, CREST_TYPE_PLEDGE_LARGE),
        ],
    );

    let mut kept: Vec<i32> = world.crests.keys().copied().collect();
    kept.sort_unstable();
    assert_eq!(kept, vec![5, 9], "the used crest and the newest id stay");
    assert_eq!(world.next_crest_id, 10);
    assert_eq!(world.clans[&1].crest_id, 5);
    assert_eq!(
        world.clans[&1].crest_large_id, 0,
        "missing large crest cleared"
    );
    assert_eq!(
        world.clans[&2].ally_crest_id, 0,
        "unknown-type crest cleared"
    );

    let cmds = drain_db(&mut db_rx);
    let deleted: Vec<i32> = cmds
        .iter()
        .filter_map(|c| match c {
            db::DbCommand::DeleteCrest { id } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(deleted, vec![3], "only the unused, not-newest row goes");
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanCrestLarge {
            clan_id: 1,
            crest_large_id: 0
        }
    )));
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::UpdateClanAllyCrestSelf {
            clan_id: 2,
            ally_crest_id: 0
        }
    )));
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::UpdateClanCrest { .. })),
        "the small crest exists and is left alone"
    );
}

#[test]
fn boot_deletes_recruit_rows_of_missing_clans() {
    let (mut world, mut db_rx, _l) = quest_test_world();
    world.clans.insert(1, test_clan(1, 3001));
    drain_db(&mut db_rx);
    let row = |clan_id| PledgeRecruitInfo {
        clan_id,
        karma: 0,
        information: String::new(),
        detailed_information: String::new(),
        application_type: 0,
        recruit_type: 0,
    };

    crate::game_loop::clans::recruit::load_recruit_clans(&mut world, vec![row(1), row(77)]);

    assert!(world.recruit_clans.contains_key(&1));
    assert!(!world.recruit_clans.contains_key(&77));
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::DeletePledgeRecruit { clan_id: 77 }))
    );
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeletePledgeRecruit { clan_id: 1 }))
    );
}

const A: i32 = 2001;
const B: i32 = 2002;
const A_CID: u32 = 1;
const B_CID: u32 = 2;

#[test]
fn a_duellists_bars_reach_the_opponent() {
    let (mut world, _db, _l) = cast_test_world();
    let mut oa = ingame_caster(&mut world, A_CID, A, 0, 0);
    let mut ob = ingame_caster(&mut world, B_CID, B, 100, 0);
    heal_up(&mut world, &[A, B]);
    accepted_challenge(&mut world, B, B_CID, false);
    drain(&mut ob);

    // During the countdown the player is not in the duel yet.
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(
        !drain(&mut ob)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_UPDATE_USER_INFO)),
        "nothing during the countdown"
    );

    advance_ticks(&mut world, 260);
    assert!(
        world.duels.values().all(|d| d.countdown <= 0),
        "duel is live"
    );
    drain(&mut oa);
    drain(&mut ob);

    // The duel panel follows a CP or HP move, not an MP-only one.
    world.vitals_mut(A).cur_hp -= 10.0;
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(
        drain(&mut ob)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_UPDATE_USER_INFO)),
        "the opponent sees the update"
    );
    assert!(
        !drain(&mut oa)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_UPDATE_USER_INFO)),
        "the duellist does not get its own"
    );
}

#[test]
fn the_half_hour_save_stores_the_olympiad_in_its_period() {
    use crate::game_loop::scheduler::ScheduledTask;
    use crate::game_loop::upkeep::daily_tasks;
    let (mut world, mut db_rx, _l) = quest_test_world();
    drain_db(&mut db_rx);

    world.olympiad.in_comp_period = false;
    daily_tasks::handle_save(&mut world);
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveOlympiad { .. })),
        "outside the period nothing is written"
    );

    world.olympiad.in_comp_period = true;
    daily_tasks::handle_save(&mut world);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveOlympiad { .. })),
        "in the period the status and nobles are saved"
    );
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::DailyResetSave)),
        "the save re-arms itself"
    );
}

#[test]
fn a_hall_lease_check_waits_for_the_clans() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.clan_halls = data::clan_hall_data::load_clan_halls(data::DIST_GAME).into();
    let lease_checks = |world: &World| {
        world
            .scheduler
            .pending_tasks_for_test()
            .into_iter()
            .filter(|t| {
                matches!(
                    t,
                    crate::game_loop::scheduler::ScheduledTask::ClanHallLeaseCheck { hall_id: 27 }
                )
            })
            .count()
    };
    handle_db_event(
        &mut world,
        DbEvent::ClanHallsLoaded {
            rows: vec![db::ClanHallRow {
                id: 27,
                owner_id: 500,
                paid_until: 1,
            }],
        },
    );
    assert_eq!(lease_checks(&world), 0, "not with the halls");
    handle_db_event(
        &mut world,
        DbEvent::ClansLoaded {
            clans: vec![],
            wars: vec![],
            crests: vec![],
            recruit_clans: vec![],
            recruit_waiting: vec![],
            recruit_applicants: vec![],
            notices: vec![],
        },
    );
    assert_eq!(lease_checks(&world), 1, "armed with the clans");
}
