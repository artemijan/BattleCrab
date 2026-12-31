use super::*;

use crate::game_loop::character::vitality;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::upkeep::daily_tasks;
use data::model::{MAX_VITALITY_POINTS, Player};
use db::DbCommand;

#[test]
fn the_vitality_refill_tops_up_online_pools_and_offline_rows() {
    const MAX: i32 = MAX_VITALITY_POINTS;
    let (mut world, _tx, mut db_rx, _link) = test_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    for (enabled, weekly, start, end, why) in [
        (true, false, 50_000, 50_000 + MAX / 4, "daily: a quarter"),
        (true, false, MAX - 1000, MAX, "daily: capped"),
        (true, true, 1_000, MAX, "weekly: full"),
        (false, false, 10_000, 10_000, "vitality off"),
    ] {
        world.cfg.character.enable_vitality = enabled;
        set_vitality(&mut world, 3001, start);
        drain_db(&mut db_rx);

        vitality::reset_vitality(&mut world, weekly);

        assert_eq!(vitality_of(&world, 3001), end, "{why}");
        let cmds = drain_db(&mut db_rx);
        if enabled {
            assert!(
                cmds.iter()
                    .any(|c| matches!(c, DbCommand::ResetVitality { weekly: w } if *w == weekly)),
                "{why}: the offline reset is queued"
            );
        } else {
            assert!(cmds.is_empty(), "{why}: no DB reset");
        }
    }
}

#[test]
fn the_daily_reset_runs_both_sub_resets_and_reschedules_itself() {
    let (mut world, _tx, mut db_rx, _link) = test_world();
    world.cfg.character.enable_vitality = true;
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    set_vitality(&mut world, 3001, 20_000);
    drain_db(&mut db_rx);

    daily_tasks::handle_daily_reset(&mut world);

    assert!(vitality_of(&world, 3001) > 20_000, "vitality refilled");
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, DbCommand::ResetVitality { .. }))
    );
    assert!(cmds.iter().any(|c| matches!(c, DbCommand::ResetRecommends)));
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::DailyReset))
    );
}

#[test]
fn a_pending_clan_leader_transfer_applies_on_the_weekly_reset() {
    let (mut world, _tx, _db_rx, _link) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let clan_id = pending_transfer_clan(&mut world, 3001, 3002);

    daily_tasks::run_reset(&mut world, false);
    assert_eq!(world.clans[&clan_id].leader_id, 3001, "daily reset: no-op");
    assert_eq!(world.clans[&clan_id].new_leader_id, 3002, "stamp survives");

    daily_tasks::run_reset(&mut world, true);
    assert_eq!(world.clans[&clan_id].leader_id, 3002, "leadership moved");
    assert_eq!(world.clans[&clan_id].new_leader_id, 0, "stamp cleared");
    assert!(
        world.player(3002).clan_leader,
        "the new leader's flag is set"
    );
}

#[test]
fn a_transfer_to_a_departed_member_is_skipped_not_cleared() {
    let (mut world, _tx, _db_rx, _link) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let clan_id = pending_transfer_clan(&mut world, 3001, 3002);
    world
        .clans
        .get_mut(&clan_id)
        .unwrap()
        .members
        .retain(|m| m.char_id != 3002);

    daily_tasks::run_reset(&mut world, true);

    assert_eq!(
        world.clans[&clan_id].leader_id, 3001,
        "leadership unchanged"
    );
    assert_eq!(
        world.clans[&clan_id].new_leader_id, 3002,
        "the stamp is left in place, exactly as Java's `continue` leaves it"
    );
}

fn pending_transfer_clan(world: &mut World, leader: i32, nominee: i32) -> i32 {
    let clan_id = 0x4100_0001;
    world.clans.insert(
        clan_id,
        Clan {
            members: vec![clan_member_p(leader), clan_member_p(nominee)],
            new_leader_id: nominee,
            ..test_clan(clan_id, leader)
        },
    );
    for oid in [leader, nominee] {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.clan_id = clan_id;
            p.clan_leader = oid == leader;
        }
    }
    clan_id
}
