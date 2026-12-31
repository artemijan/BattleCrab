use super::*;

use crate::game_loop::npc::bosses::core_boss::{self, CORE};
use crate::game_loop::npc::bosses::grand_boss::{ALIVE, DEAD};

const DEATH_KNIGHT: i32 = 29007;
const CORE_OID: i32 = NPC_OID + 80;

fn core_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, kind) in [
        (CORE, "GrandBoss"),
        (29007, "Monster"),
        (29008, "Monster"),
        (29011, "Monster"),
    ] {
        register_npc_hp(&mut world, id, kind, 50, 10_000.0);
    }
    world.grand_bosses.insert(
        CORE,
        model::grand_boss::GrandBoss {
            loc_x: 17726,
            loc_y: 108_299,
            loc_z: -6488,
            status: ALIVE,
            ..test_grand_boss(CORE)
        },
    );
    (world, db, l)
}

fn total_minions(world: &mut World) -> usize {
    npc_oids_where(world, |n| core_boss::is_core_minion(n.npc_id)).len()
}

#[test]
fn core_spawns_all_nineteen_minions() {
    let (mut world, _db, _l) = core_world();
    core_boss::on_core_spawned(&mut world, CORE_OID);

    assert_eq!(total_minions(&mut world), 19);
    for (id, n) in [(29007, 10), (29008, 5), (29011, 4)] {
        assert_eq!(npc_count(&mut world, id), n, "npc {id}");
    }
}

#[test]
fn core_is_immobilized_but_can_still_act() {
    let (mut world, _db, _l) = core_world();
    add_test_npc(&mut world, CORE_OID, CORE, "GrandBoss", 50, 0, 0, 0);
    core_boss::on_core_spawned(&mut world, CORE_OID);

    assert!(
        abnormal::is_movement_disabled(&world, CORE_OID),
        "Core is rooted to its spawn"
    );
    assert!(
        !abnormal::is_control_blocked(&world, CORE_OID),
        "but it can still fight"
    );
}

#[test]
fn a_minion_killed_while_core_lives_respawns_where_it_fell() {
    let (mut world, _db, _l) = core_world();
    core_boss::on_core_spawned(&mut world, CORE_OID);
    let knight = npcs_of(&mut world, DEATH_KNIGHT)[0];
    crate::game_loop::space::position::set_position(&mut world, knight, (17500, 109_900, -6600));

    core_boss::on_minion_killed(&mut world, knight, DEATH_KNIGHT);
    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, knight);
    assert_eq!(npc_count(&mut world, DEATH_KNIGHT), 9);
    advance_ticks(&mut world, 600);

    assert_eq!(
        npc_count(&mut world, DEATH_KNIGHT),
        10,
        "a replacement was placed"
    );
    let back = npcs_of(&mut world, DEATH_KNIGHT);
    assert!(
        back.iter().any(
            |&oid| crate::game_loop::space::position::pos_of(&world, oid)
                == Some((17500, 109_900, -6600))
        ),
        "at the spot where the knight fell"
    );
}

#[test]
fn minions_do_not_respawn_once_core_is_dead() {
    let (mut world, _db, _l) = core_world();
    core_boss::on_core_spawned(&mut world, CORE_OID);
    let knight = npcs_of(&mut world, DEATH_KNIGHT)[0];
    world.grand_bosses.get_mut(&CORE).unwrap().status = DEAD;

    let before = npc_count(&mut world, DEATH_KNIGHT);
    core_boss::on_minion_killed(&mut world, knight, DEATH_KNIGHT);
    core_boss::handle_minion_respawn(&mut world, DEATH_KNIGHT, (0, 0, 0));

    assert_eq!(
        npc_count(&mut world, DEATH_KNIGHT),
        before,
        "no repopulating an empty lair"
    );
}

#[test]
fn core_dying_despawns_its_minions_after_twenty_seconds() {
    let (mut world, _db, _l) = core_world();
    add_test_npc(&mut world, CORE_OID, CORE, "GrandBoss", 50, 0, 0, 0);
    core_boss::on_core_spawned(&mut world, CORE_OID);

    crate::game_loop::npc::death::npc_do_die(&mut world, CORE_OID, 0);
    advance_ticks(&mut world, 199);
    assert_eq!(total_minions(&mut world), 19, "standing for 20 s yet");

    advance_ticks(&mut world, 1);
    assert_eq!(total_minions(&mut world), 0, "then the lair is cleared");
}

#[test]
fn an_unrelated_npc_is_not_a_core_minion() {
    const GREMLIN: i32 = 40001;
    let (mut world, _db, _l) = core_world();
    core_boss::on_core_spawned(&mut world, CORE_OID);
    let knight = npcs_of(&mut world, DEATH_KNIGHT)[0];
    let gremlin = CORE_OID + 1;
    add_test_npc(
        &mut world, gremlin, GREMLIN, "Monster", 5, 17_500, 109_900, -6_600,
    );

    for oid in [knight, gremlin] {
        crate::game_loop::npc::death::npc_do_die(&mut world, oid, 0);
    }
    advance_ticks(&mut world, 599);
    assert_eq!(npc_count(&mut world, DEATH_KNIGHT), 9, "its corpse is gone");
    advance_ticks(&mut world, 1);

    assert_eq!(npc_count(&mut world, DEATH_KNIGHT), 10, "it is back");
    assert_eq!(npc_count(&mut world, GREMLIN), 0, "the other is not");
}

#[test]
fn core_says_its_intro_once_per_life_and_taunts_rarely() {
    let (mut world, _db, _l) = core_world();
    let mut rx = ingame_caster(&mut world, 1, 9980, 0, 0);
    add_test_npc(&mut world, CORE_OID, CORE, "GrandBoss", 50, 20, 0, 0);
    drain(&mut rx);

    let mut lines_when_hit = |world: &mut World| {
        core_boss::on_core_attacked(world, CORE_OID);
        drain_count(&mut rx, server_packets::opcodes::NPC_SAY)
    };
    assert_eq!(lines_when_hit(&mut world), 2, "both lines on the first hit");
    for (roll, lines, why) in [
        (7, 0, "the intro does not replay"),
        (0, 1, "the 1-in-100 taunt"),
        (50, 0, "silent"),
    ] {
        world.force_roll(roll);
        assert_eq!(lines_when_hit(&mut world), lines, "roll {roll}: {why}");
    }

    core_boss::on_core_killed(&mut world);
    assert_eq!(lines_when_hit(&mut world), 2, "the intro plays next life");
}

#[test]
fn core_says_its_death_lines() {
    let (mut world, _db, _l) = core_world();
    let mut rx = ingame_caster(&mut world, 1, 9980, 0, 0);
    add_test_npc(&mut world, CORE_OID, CORE, "GrandBoss", 50, 20, 0, 0);
    drain(&mut rx);

    crate::game_loop::npc::death::npc_do_die(&mut world, CORE_OID, 9980);

    let mut said = drain(&mut rx);
    said.retain(|p| p[0] == server_packets::opcodes::NPC_SAY);
    assert_eq!(said.len(), 3);
    for (pkt, line) in said.iter().zip([1_000_004, 1_000_005, 18_568]) {
        assert!(says(std::slice::from_ref(pkt), line), "NpcString {line}");
    }
}

#[test]
fn core_leaves_two_exit_cubes_that_lead_out() {
    let (mut world, _db, _l) = core_world();
    register_npc_kind(&mut world, core_boss::TELEPORT_CUBE, "Teleporter");
    core_boss::on_core_killed(&mut world);
    assert_eq!(npc_count(&mut world, core_boss::TELEPORT_CUBE), 2);

    let _rx = ingame_caster(&mut world, 1, 9980, 0, 0);
    assert!(core_boss::cube_teleport(&mut world, 9980, Some(1)));
    let p = crate::game_loop::space::position::pos_of(&world, 9980).unwrap();
    assert_eq!((p.0, p.1), (17253, 114_232), "above ground");
    assert!(!core_boss::cube_teleport(&mut world, 9980, Some(2)));

    advance_ticks(&mut world, 9000);
    assert_eq!(
        npc_count(&mut world, core_boss::TELEPORT_CUBE),
        0,
        "gone after fifteen minutes"
    );
}

use crate::game_loop::upkeep::global_vars;

#[test]
fn the_first_attack_stores_core_attacked_and_death_clears_it() {
    let (mut world, mut db_rx, _l) = core_world();
    add_test_npc(&mut world, CORE_OID, CORE, "GrandBoss", 50, 0, 0, 0);
    drain_db(&mut db_rx);
    let stored = |world: &World| global_vars::get_bool(world, core_boss::CORE_ATTACKED_VAR, false);

    core_boss::on_core_attacked(&mut world, CORE_OID);
    assert!(stored(&world), "the flag is set in memory");
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::SaveGlobalVariable { var, value }
                if var == core_boss::CORE_ATTACKED_VAR && value == "true"
        )),
        "and written through to global_variables"
    );

    core_boss::on_core_killed(&mut world);
    assert!(
        !stored(&world),
        "the stored flag is cleared, not just the in-memory one"
    );
}

#[test]
fn spawning_restores_core_attacked_from_the_stored_variable() {
    let (mut world, _db, _l) = core_world();
    global_vars::set(&mut world, core_boss::CORE_ATTACKED_VAR, &true);
    add_test_npc(&mut world, CORE_OID, CORE, "GrandBoss", 50, 0, 0, 0);

    core_boss::on_core_spawned(&mut world, CORE_OID);

    assert!(
        world
            .objects
            .get_component::<core_boss::CoreState>(&CORE_OID)
            .is_some_and(|s| s.first_attacked),
        "a Core that was already provoked stays provoked across a restart"
    );
}
