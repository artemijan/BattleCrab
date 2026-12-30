//! Round 16: castles and fortresses (`Castle`, `Tower`, `Defender`,
//! `FortCommander`, `FortLogistics`).

use super::*;
use crate::game_loop::siege::treasury;
use data::model::castle::{CastleFunc, CastleSide};

const CID: u32 = 1;
const PLAYER: i32 = 2001;
const OTHER_CID: u32 = 2;
const OTHER: i32 = 2002;
const CASTLE: i32 = 3;

fn put_in_clan(world: &mut World, oid: i32, clan_id: i32, leader: bool) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.clan_id = clan_id;
        p.clan_leader = leader;
    }
}

/// `Castle.giveResidentialSkills`: the leader gets the knight title and the
/// protection of the castle's side, a plain member the protection only; a
/// Dark castle gives the Darkness pair. `removeResidentialSkills` takes all
/// four.
#[test]
fn castle_owners_get_the_side_titles() {
    let (mut world, _tx, _db, _l) = test_world();
    world.castles = vec![castle_row(CASTLE, "Giran")];
    let _a = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let _b = ingame_player(&mut world, OTHER_CID, OTHER, 0, 0, 0);
    world.clans.insert(500, test_clan(500, PLAYER));
    put_in_clan(&mut world, PLAYER, 500, true);
    put_in_clan(&mut world, OTHER, 500, false);

    for oid in [PLAYER, OTHER] {
        crate::game_loop::clans::give_residential_skills(&mut world, oid, CASTLE, 500);
    }
    assert!(has_clan_skill(&world, PLAYER, 32117), "Knight of Splendor");
    assert!(has_clan_skill(&world, PLAYER, 32119), "Protection of Light");
    assert!(
        !has_clan_skill(&world, OTHER, 32117),
        "no title for a member"
    );
    assert!(has_clan_skill(&world, OTHER, 32119));

    for oid in [PLAYER, OTHER] {
        crate::game_loop::clans::remove_residential_skills(&mut world, oid, CASTLE);
    }
    for id in [32117, 32119, 32120, 32122] {
        assert!(!has_clan_skill(&world, PLAYER, id));
        assert!(!has_clan_skill(&world, OTHER, id));
    }

    world.castles[0].side = CastleSide::Dark;
    crate::game_loop::clans::give_residential_skills(&mut world, PLAYER, CASTLE, 500);
    assert!(has_clan_skill(&world, PLAYER, 32120), "Knight of Darkness");
    assert!(
        has_clan_skill(&world, PLAYER, 32122),
        "Protection of Darkness"
    );
    assert!(!has_clan_skill(&world, PLAYER, 32117));

    // A fortress gives no side titles.
    crate::game_loop::clans::give_residential_skills(&mut world, OTHER, 101, 500);
    assert!(!has_clan_skill(&world, OTHER, 32122));
}

/// `CastleFunction.dbSave` / `Castle.removeFunction`: a rented function is
/// written to `castle_functions` and deleted with it; `loadFunctions` puts it
/// back at boot with its renewal armed.
#[test]
fn castle_functions_are_saved_and_come_back_after_a_restart() {
    let (mut world, _tx, mut db, _l) = test_world();
    treasury::update_castle_function(&mut world, CASTLE, 2, 300, 12_000, 86_400_000);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::SaveCastleFunction {
            castle_id: CASTLE,
            func_type: 2,
            func: CastleFunc { level: 300, .. },
        }
    )));
    treasury::remove_castle_function(&mut world, CASTLE, 2);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteCastleFunction {
            castle_id: CASTLE,
            func_type: 2,
        }
    )));

    let func = CastleFunc {
        level: 40,
        lease: 1000,
        rate_ms: 86_400_000,
        end_time: commons::util::now_millis() + 3_600_000,
    };
    treasury::store_castle_functions(&mut world, vec![(CASTLE, 3, func)]);
    treasury::arm_castle_function_renewals(&mut world);
    assert_eq!(
        treasury::castle_function(&world, CASTLE, 3).map(|f| f.level),
        Some(40)
    );
    assert!(
        world.scheduler.pending_tasks_for_test().contains(
            &crate::game_loop::scheduler::ScheduledTask::CastleFunctionRenew {
                castle_id: CASTLE,
                func_type: 3,
                charge_warehouse: true,
                due: func.end_time,
            }
        ),
        "the restored function's renewal is armed for its stored end"
    );
}

/// A renewal armed for a period that a costlier level replaced does nothing:
/// the clan pays once per period (J, fixed: Java's old `FunctionTask` keeps
/// charging).
#[test]
fn a_replaced_castle_function_period_is_not_charged() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut clan = test_clan(500, PLAYER);
    clan.castle_id = CASTLE;
    world.clans.insert(500, clan);
    world.clans.get_mut(&500).unwrap().warehouse.0.add_item(
        &world.data.item_data,
        9_000_001,
        data::item_data::ADENA_ID,
        50_000,
    );
    treasury::update_castle_function(&mut world, CASTLE, 2, 300, 12_000, 86_400_000);
    treasury::handle_function_renew(&mut world, CASTLE, 2, false, 0);
    let old_due = treasury::castle_function(&world, CASTLE, 2)
        .unwrap()
        .end_time;
    assert!(old_due > 0);

    // A costlier level starts a new period; the old period's run is stale.
    treasury::update_castle_function(&mut world, CASTLE, 2, 400, 20_000, 86_400_000);
    treasury::handle_function_renew(&mut world, CASTLE, 2, true, old_due);
    let adena = |w: &World| {
        w.clans[&500]
            .warehouse
            .0
            .count_of(data::item_data::ADENA_ID)
    };
    assert_eq!(adena(&world), 50_000, "the replaced period charges nothing");
    assert_eq!(
        treasury::castle_function(&world, CASTLE, 2).map(|f| (f.level, f.end_time)),
        Some((400, -1))
    );
}

fn tower_world() -> (World, db::CmdRx, i32) {
    let (mut world, _tx, db, _l) = test_world();
    insert_siege_zone(&mut world, CASTLE, 0, 1000, -1000, 1000);
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    let mut t = data::npc_data::default_template(13002);
    t.type_name = "ControlTower".into();
    t.base_hp_max = 100.0;
    world.data.npc_data.insert_for_test(t);
    world.data.siege_towers.insert(
        CASTLE,
        vec![model::siege::SiegeSpawn {
            npc_id: 13002,
            x: 100,
            y: 0,
            z: 0,
            heading: 0,
        }],
    );
    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);
    let tower = *world.sieges[&CASTLE]
        .spawned_npcs
        .last()
        .expect("tower spawned");
    (world, db, tower)
}

/// `Tower.isAutoAttackable`: only a player of a registered attacker clan may
/// attack a control tower; the defenders and the unregistered may not.
#[test]
fn only_a_registered_attacker_may_attack_a_control_tower() {
    let (mut world, _db, tower) = tower_world();
    let _a = ingame_player(&mut world, CID, PLAYER, 50, 0, 0);
    let _b = ingame_player(&mut world, OTHER_CID, OTHER, 60, 0, 0);
    put_in_clan(&mut world, PLAYER, SIEGE_FIXTURE_ATTACKER, false);
    assert!(
        crate::game_loop::combat::target::attackable::is_auto_attackable(&world, PLAYER, tower)
    );
    assert!(
        !crate::game_loop::combat::target::attackable::is_auto_attackable(&world, OTHER, tower),
        "a clanless player"
    );
    world.clans.insert(600, test_clan(600, OTHER));
    world
        .sieges
        .get_mut(&CASTLE)
        .unwrap()
        .add_clan(600, model::siege::SiegeClanType::Defender);
    put_in_clan(&mut world, OTHER, 600, true);
    assert!(
        !crate::game_loop::combat::target::attackable::is_auto_attackable(&world, OTHER, tower),
        "a defender"
    );
}

const GUARD_ID: i32 = 43100;
const GUARD_OID: i32 = NPC_OID;

/// `Defender.addDamage`: the other `Defender`s within 500 take 10 hate on the
/// attacker; one 800 away does not.
#[test]
fn a_struck_siege_guard_brings_the_guards_around_it() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Defender", 20, 100, 0, 0);
    add_test_npc(
        &mut world,
        GUARD_OID + 1,
        GUARD_ID,
        "Defender",
        20,
        400,
        0,
        0,
    );
    add_test_npc(
        &mut world,
        GUARD_OID + 2,
        GUARD_ID,
        "Defender",
        20,
        900,
        0,
        0,
    );

    crate::game_loop::combat::npc_receive_damage(
        &mut world,
        GUARD_OID,
        PLAYER,
        1.0,
        crate::game_loop::combat::DamageHit::SKILL,
    );

    assert_eq!(hate_on(&world, GUARD_OID + 1, PLAYER), 10.0, "300 away");
    assert_eq!(hate_on(&world, GUARD_OID + 2, PLAYER), 0.0, "800 away");
}

/// `hasRandomAnimation()` is false for `Defender`, `FortCommander` and
/// `FortLogistics`.
#[test]
fn siege_guards_and_fortress_officers_never_idle_animate() {
    let (mut world, _db, _l) = combat_test_world();
    for (i, kind) in ["Defender", "FortCommander", "FortLogistics", "Folk"]
        .into_iter()
        .enumerate()
    {
        let mut t = data::npc_data::default_template(GUARD_ID + 1 + i as i32);
        t.type_name = kind.into();
        t.random_animation = true;
        world.data.npc_data.insert_for_test(t);
        let oid = GUARD_OID + 10 + i as i32;
        add_test_npc(&mut world, oid, GUARD_ID + 1 + i as i32, kind, 20, 0, 0, 0);
        let animates = world
            .objects
            .get_component::<model::npc::Npc>(&oid)
            .unwrap()
            .random_animation(&world.data);
        assert_eq!(animates, kind == "Folk", "{kind}");
    }
}

/// `Defender.isAutoAttackable`: a monster never opens on a siege guard.
#[test]
fn a_monster_cannot_open_on_a_siege_guard() {
    let (mut world, _db, _l) = combat_test_world();
    insert_siege_zone(&mut world, CASTLE, 0, 1000, -1000, 1000);
    let mut siege = siege_with_attacker(CASTLE);
    siege.in_progress = true;
    world.sieges.insert(CASTLE, siege);
    let _out = ingame_player(&mut world, CID, PLAYER, 50, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Defender", 20, 100, 0, 0);
    add_test_npc(&mut world, GUARD_OID + 1, 43150, "Monster", 20, 120, 0, 0);
    assert!(crate::game_loop::siege::attackable_siege_guard(
        &world, GUARD_OID, PLAYER
    ));
    assert!(!crate::game_loop::siege::attackable_siege_guard(
        &world,
        GUARD_OID,
        GUARD_OID + 1
    ));
}

/// `Castle.spawnDoor` revives a broken gate at `getMaxHp()`, which carries
/// the castle's door upgrade.
#[test]
fn an_upgraded_gate_comes_back_upgraded() {
    use data::door_data::DoorOpenMethod;
    use model::door::Door;
    let (mut world, _tx, _db, _l) = test_world();
    insert_siege_zone(&mut world, CASTLE, 0, 1000, -1000, 1000);
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    treasury::set_door_upgrade(&mut world, 24190001, 2);
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 0;

    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);
    assert_eq!(
        world
            .objects
            .get_component::<Door>(&door)
            .unwrap()
            .current_hp,
        2000
    );
}
