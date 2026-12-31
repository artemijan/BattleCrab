use super::*;

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const GUARD_ID: i32 = 41100;
const ORC_A_ID: i32 = 41101;
const ORC_B_ID: i32 = 41102;
const LONER_ID: i32 = 41103;
const GUARD_OID: i32 = NPC_OID;
const MATE_OID: i32 = NPC_OID + 1;

fn register_guard(world: &mut World) {
    register_npc_with(world, GUARD_ID, "Guard", 20, 500.0, |t| {
        t.is_aggressive = true;
        t.aggro_range = 450;
        t.collision_radius = 10.0;
    });
}

fn register_clan_mob(world: &mut World, id: i32, clan: &str) {
    register_npc_with(world, id, "Monster", 10, 200.0, |t| {
        t.clan_help_range = 300;
        t.collision_radius = 10.0;
        t.clans = vec![clan.to_string()];
    });
}

fn guard_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    register_guard(&mut world);
    register_clan_mob(&mut world, ORC_A_ID, "ORC");
    register_clan_mob(&mut world, ORC_B_ID, "ORC");
    register_clan_mob(&mut world, LONER_ID, "LIZARDMAN");
    (world, db, l)
}

fn calm_over(world: &mut World, oid: i32) {
    world.comp_mut::<NpcAi>(oid).global_aggro = 0;
}

fn set_reputation(world: &mut World, oid: i32, rep: i32) {
    world.player_mut(oid).reputation = rep;
}

#[test]
fn a_guard_hunts_pks_within_500_and_nobody_else() {
    for (label, npc_id, npc_type, distance, reputation, hunted) in [
        ("a PK in range", GUARD_ID, "Guard", 300, -500, true),
        ("a PK past aggroRange", GUARD_ID, "Guard", 480, -500, true),
        ("a PK out of range", GUARD_ID, "Guard", 700, -500, false),
        ("a lawful player", GUARD_ID, "Guard", 300, 0, false),
        ("the same point blank", GUARD_ID, "Guard", 40, 0, false),
        ("a PK by a monster", LONER_ID, "Monster", 300, -500, false),
    ] {
        let (mut world, _db, _l) = guard_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        add_test_npc(&mut world, GUARD_OID, npc_id, npc_type, 20, distance, 0, 0);
        set_reputation(&mut world, PLAYER, reputation);
        calm_over(&mut world, GUARD_OID);

        advance_world(&mut world, 20);

        assert_eq!(
            hate_on(&world, GUARD_OID, PLAYER) > 0.0,
            hunted,
            "{label}, {distance} away"
        );
    }
}

#[test]
fn a_freshly_spawned_guard_waits_out_its_calm() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    set_reputation(&mut world, PLAYER, -500);

    ai::npc_ai_tick(&mut world);

    assert_eq!(hate_on(&world, GUARD_OID, PLAYER), 0.0);
}

#[test]
fn a_pk_puts_ten_hate_on_the_guards_around() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    add_test_npc(&mut world, MATE_OID, GUARD_ID, "Guard", 20, 400, 0, 0);
    set_reputation(&mut world, PLAYER, -500);
    calm_over(&mut world, GUARD_OID);

    ai::npc_ai_tick(&mut world);

    assert_eq!(
        hate_on(&world, GUARD_OID, PLAYER),
        1.0,
        "the scanner seeds 1"
    );
    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        10.0,
        "its neighbour takes 10"
    );
}

#[test]
fn a_guard_joins_a_guard_swinging_at_a_player() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    add_test_npc(&mut world, MATE_OID, GUARD_ID, "Guard", 20, 200, 0, 0);
    set_reputation(&mut world, PLAYER, 0);
    calm_over(&mut world, GUARD_OID);
    add_hate(&mut world, MATE_OID, PLAYER, 50.0, 0.0);
    let swing_until = world.tick + 10;
    world.objects.add_components(
        &MATE_OID,
        data::model::components::combat::AttackState {
            attack_end_tick: swing_until,
            ..Default::default()
        },
    );

    ai::npc_ai_tick(&mut world);

    assert!(
        hate_on(&world, GUARD_OID, PLAYER) >= 10.0,
        "the guard joins its swinging neighbour"
    );
}

fn engaged_pair(world: &mut World, mate_npc_id: i32, mate_x: i32, damage: f64) {
    add_test_npc(world, GUARD_OID, ORC_A_ID, "Monster", 10, 100, 0, 0);
    add_test_npc(world, MATE_OID, mate_npc_id, "Monster", 10, mate_x, 0, 0);
    add_hate(world, GUARD_OID, PLAYER, 50.0, damage);
    ai_intention_test(world, GUARD_OID, NpcIntention::Attack);
}

fn strike(world: &mut World, attacker: i32) {
    combat::npc_receive_damage(world, GUARD_OID, attacker, 1.0, combat::DamageHit::SKILL);
}

/// A generic `ALL` faction counts on the caller's side only: an `ALL` neighbour
/// does not answer an ORC's call.
#[test]
fn a_struck_mob_calls_its_clan_within_the_help_range() {
    for (label, caller, mate, ignores_caller, mate_x, called) in [
        ("a clan-mate", "ORC", "ORC", false, 200, true),
        ("another faction", "ORC", "LIZARDMAN", false, 200, false),
        ("out of clanHelpRange", "ORC", "ORC", false, 1000, false),
        ("ignoreNpcId", "ORC", "ORC", true, 200, false),
        ("an ALL caller", "ALL", "LIZARDMAN", false, 200, true),
        ("an ALL neighbour", "ORC", "ALL", false, 200, false),
    ] {
        let (mut world, _db, _l) = guard_world();
        register_clan_mob(&mut world, ORC_B_ID, mate);
        if ignores_caller {
            edit_npc(&mut world, ORC_B_ID, |t| {
                t.ignore_clan_npc_ids.push(ORC_A_ID);
            });
        }
        register_clan_mob(&mut world, ORC_A_ID, caller);
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        engaged_pair(&mut world, ORC_B_ID, mate_x, 100.0);
        strike(&mut world, PLAYER);

        advance_world(&mut world, 20);

        assert_eq!(hate_on(&world, MATE_OID, PLAYER) > 0.0, called, "{label}");
        assert_eq!(
            intention(&world, MATE_OID) == NpcIntention::Attack,
            called,
            "{label}: the recruit switches to the attack loop"
        );
    }
}

#[test]
fn a_recruited_clan_mate_runs_rather_than_walks() {
    let (mut world, _db, _l) = guard_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    assert!(
        !world.comp::<Speeds>(MATE_OID).running,
        "an idle mob starts out walking"
    );
    drain(&mut out);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert!(
        world.comp::<Speeds>(MATE_OID).running,
        "the recruit must be running"
    );
    let packets = drain(&mut out);
    assert!(
        packets.iter().any(|p| {
            p.first() == Some(&server_packets::opcodes::CHANGE_MOVE_TYPE)
                && p.get(1..5) == Some(&MATE_OID.to_le_bytes()[..])
        }),
        "ChangeMoveType must reach the client or the recruit still animates as walking"
    );
}

#[test]
fn a_clan_mate_already_fighting_is_left_alone() {
    // An Attack intention with no target falls back to Active on the next
    // think, so the mate needs a real fight of its own.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    strike(&mut world, PLAYER);
    add_hate(&mut world, MATE_OID, PLAYER, 5.0, 10.0);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MATE_OID) {
        ai.intention = NpcIntention::Attack;
        ai.attack_timeout_tick = u64::MAX;
    }

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        5.0,
        "a clan-mate already in the fight must not have the call's hate stacked on top"
    );
}

#[track_caller]
fn mate_answers_only_the_next_blow(world: &mut World, ticks: u64, label: &str) {
    advance_world(world, ticks);
    assert_eq!(
        hate_on(world, MATE_OID, PLAYER),
        0.0,
        "{label} calls nobody"
    );
    strike(world, PLAYER);
    assert!(
        hate_on(world, MATE_OID, PLAYER) > 0.0,
        "{label}: the next blow calls the clan-mate"
    );
}

#[test]
fn the_faction_is_called_on_a_blow_not_on_a_think() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);

    mate_answers_only_the_next_blow(&mut world, 30, "thinking in the fight");
}

/// Only damage puts an attacker on the attack-by list that lets a mob call its
/// clan; hate alone does not.
#[test]
fn the_first_blow_calls_nobody_the_second_does() {
    for noticed in [false, true] {
        let (mut world, _db, _l) = guard_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        if noticed {
            engaged_pair(&mut world, ORC_B_ID, 200, 0.0);
        } else {
            add_test_npc(&mut world, GUARD_OID, ORC_A_ID, "Monster", 10, 100, 0, 0);
            add_test_npc(&mut world, MATE_OID, ORC_B_ID, "Monster", 10, 200, 0, 0);
        }

        strike(&mut world, PLAYER);
        let label = format!("first blow, noticed = {noticed}");
        mate_answers_only_the_next_blow(&mut world, 20, &label);
    }
}

#[test]
fn the_call_names_the_striker_not_the_most_hated() {
    const OTHER: i32 = 2002;
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _out2 = ingame_caster(&mut world, 2, OTHER, 50, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    add_hate(&mut world, GUARD_OID, OTHER, 1.0, 10.0);

    strike(&mut world, OTHER);

    assert!(
        hate_on(&world, MATE_OID, OTHER) > 0.0,
        "the striker is called"
    );
    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "the most-hated player is not"
    );
}

fn one_shot_kill(world: &mut World, mate_npc_id: i32, mate_x: i32, killer: i32) {
    add_test_npc(world, GUARD_OID, ORC_A_ID, "Monster", 10, 100, 0, 0);
    add_test_npc(world, MATE_OID, mate_npc_id, "Monster", 10, mate_x, 0, 0);
    crate::game_loop::npc::death::npc_do_die(world, GUARD_OID, killer);
}

/// The call on death uses `clanHelpRange` without the collision radii that a
/// blow's call adds, so 310 is out of the 300.
#[test]
fn a_one_shot_mob_still_calls_its_clan_on_a_player() {
    const KILLER_NPC: i32 = NPC_OID + 5;
    for (label, mate_id, mate_x, killer, access_level, called) in [
        ("a clan-mate", ORC_B_ID, 200, PLAYER, 0, true),
        ("another faction", LONER_ID, 200, PLAYER, 0, false),
        ("310 from the corpse", ORC_B_ID, 410, PLAYER, 0, false),
        ("a GM's kill", ORC_B_ID, 200, PLAYER, 70, false),
        ("an NPC's kill", ORC_B_ID, 200, KILLER_NPC, 0, false),
    ] {
        let (mut world, _db, _l) = guard_world();
        world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        world.player_mut(PLAYER).access_level = access_level;
        assert_eq!(
            world.player(PLAYER).is_gm(&world.data),
            access_level == 70,
            "fixture precondition: access level 70 is a GM"
        );
        add_test_npc(&mut world, KILLER_NPC, LONER_ID, "Monster", 10, 120, 0, 0);
        one_shot_kill(&mut world, mate_id, mate_x, killer);

        assert_eq!(hate_on(&world, MATE_OID, killer) > 0.0, called, "{label}");
        assert_eq!(
            intention(&world, MATE_OID) == NpcIntention::Attack,
            called,
            "{label}: the recruit switches to the attack loop"
        );
    }
}
