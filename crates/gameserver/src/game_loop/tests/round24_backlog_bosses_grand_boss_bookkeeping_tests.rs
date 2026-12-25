//! Round 24: the grand-boss respawn bookkeeping on kill, against
//! `GrandBossManager.setStatSet`/`updateDb` and the scripts' `*_UNLOCK` timers.

use super::*;

use crate::game_loop::npc::bosses::grand_boss::{ALIVE, DEAD};
use crate::game_loop::scheduler::ScheduledTask;

const QUEEN: i32 = 29001;
const QUEEN_OID: i32 = NPC_OID + 60;

fn boss_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    register_npc_hp(&mut world, QUEEN, "GrandBoss", 40, 100_000.0);
    world.grand_bosses.insert(
        QUEEN,
        model::grand_boss::GrandBoss {
            boss_id: QUEEN,
            loc_x: -21610,
            loc_y: 181594,
            loc_z: -5734,
            heading: 0,
            respawn_time: 0,
            current_hp: 4_000.0,
            current_mp: 10.0,
            status: ALIVE,
        },
    );
    (world, db, l)
}

fn respawn_timers(world: &World) -> usize {
    world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter(
            |(_, t)| matches!(t, ScheduledTask::GrandBossRespawn { boss_id } if *boss_id == QUEEN),
        )
        .count()
}

/// `setStatSet` writes the whole row from the registered boss: where its
/// corpse lies, and — `boss.isDead()` — its max HP/MP, not zero.
#[test]
fn the_kill_stores_the_corpse_place_and_full_vitals() {
    let (mut world, _db, _l) = boss_world();
    add_test_npc(
        &mut world,
        QUEEN_OID,
        QUEEN,
        "GrandBoss",
        40,
        -21000,
        181000,
        -5700,
    );
    let (max_hp, max_mp) = world
        .objects
        .get_component::<Vitals>(&QUEEN_OID)
        .map(|v| (f64::from(v.max_hp), f64::from(v.max_mp)))
        .unwrap();
    world.force_roll(0);

    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, QUEEN);

    let b = world.grand_bosses.get(&QUEEN).unwrap();
    assert_eq!(b.status, DEAD);
    assert_eq!((b.loc_x, b.loc_y, b.loc_z), (-21000, 181000, -5700));
    assert_eq!((b.current_hp, b.current_mp), (max_hp, max_mp));
}

/// An administrator's respawn cancels the armed unlock (`cancelQuestTimer`):
/// left armed, it would bring the boss back early after his next death.
#[test]
fn a_respawn_cancels_the_armed_unlock_timer() {
    let (mut world, _db, _l) = boss_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    world.force_roll(0);
    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, QUEEN);
    assert_eq!(respawn_timers(&world), 1);

    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);

    assert_eq!(world.grand_bosses.get(&QUEEN).unwrap().status, ALIVE);
    assert_eq!(respawn_timers(&world), 0, "no stale unlock left behind");
}

/// Boot resolution run again (`//respawnall`) on a dead boss arms one timer,
/// not a second beside the first.
#[test]
fn resolving_a_dead_boss_twice_keeps_one_timer() {
    let (mut world, _db, _l) = boss_world();
    {
        let b = world.grand_bosses.get_mut(&QUEEN).unwrap();
        b.status = DEAD;
        b.respawn_time = commons::util::now_millis() + 3_600_000;
    }
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    assert_eq!(respawn_timers(&world), 1);
}
