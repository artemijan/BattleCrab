//! Round 24 backlog: bosses and instances.

use super::clan_hall_tests::mk_clan;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::upkeep::global_vars;
use crate::scripts::ai::areas::rune::rune_castle::venom;
use data::model::components::summons::ServitorOf;

fn alive(world: &World, id: i32) -> Vec<i32> {
    let all = world.npcs_with_id(id).iter().copied();
    all.filter(|&oid| !is_dead(world, oid)).collect()
}

const GATEKEEPER: i32 = 35506;

/// With Venom dead the gatekeeper is deleted as he spawns, and stays away —
/// no respawn every 60 s — until the siege's end brings Venom and him back.
#[test]
fn venoms_gatekeeper_stays_away_until_venom_lives() {
    let (mut world, _rx) = ti_world(80);
    world.sieges.insert(8, data::model::siege::Siege::new(8));
    global_vars::set(&mut world, "VenomStatus", 1);
    let line = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .find_map(|(s, t)| {
            t.groups.iter().enumerate().find_map(|(g, grp)| {
                grp.npcs
                    .iter()
                    .position(|d| d.npc_id == GATEKEEPER)
                    .map(|n| (s, g, n))
            })
        })
        .expect("the gatekeeper's spawn line");
    game_loop::npc::spawn::spawn_one(&mut world, line.0, line.1, line.2).expect("spawned");
    advance_world(&mut world, 2);
    assert!(alive(&world, GATEKEEPER).is_empty(), "deleted");
    advance_world(&mut world, 700);
    assert!(alive(&world, GATEKEEPER).is_empty(), "not back after 70 s");

    venom::on_siege_finish(&mut world, 8);
    assert_eq!(alive(&world, GATEKEEPER).len(), 1, "back with Venom");
    advance_world(&mut world, 2);
    assert_eq!(alive(&world, GATEKEEPER).len(), 1, "and he stays");
}

fn make_servitor(world: &mut World, npc: i32, owner: i32) {
    world.set_summon_owner(
        npc,
        ServitorOf {
            owner_object_id: owner,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
}

/// A summon walking into Apherus' shut prison is sent to town, as a player
/// is; a monster put there stays.
#[test]
fn a_summon_cannot_enter_the_shut_apherus_prison() {
    let (mut world, _rx) = ti_world(92);
    let inside = (213_715, 115_261, -867);
    let summon = npc_here(&mut world, 20_001);
    make_servitor(&mut world, summon, PLAYER);
    game_loop::npc::relocate_npc(&mut world, summon, inside.0, inside.1, inside.2, 0);
    let at = game_loop::space::position::pos_of(&world, summon).unwrap();
    assert_ne!(at, inside, "sent to town");

    let monster = npc_here(&mut world, 20_001);
    game_loop::npc::relocate_npc(&mut world, monster, inside.0, inside.1, inside.2, 0);
    // teleToLocation's z + 5.
    assert_eq!(
        game_loop::space::position::pos_of(&world, monster),
        Some((inside.0, inside.1, inside.2 + 5))
    );
}

/// Any creature on a Seed of Annihilation way goes to its end, not only a
/// player.
#[test]
fn a_monster_on_a_seed_of_annihilation_way_goes_to_its_end() {
    let (mut world, _rx) = ti_world(85);
    let monster = npc_here(&mut world, 20_001);
    game_loop::npc::relocate_npc(&mut world, monster, -182_488, 186_655, -10_550, 0);
    assert_eq!(
        game_loop::space::position::pos_of(&world, monster),
        Some((-213_175, 182_648, -10_987))
    );
}

/// The fire going out sends every idle squad leader within 600 home, at
/// the fire or not, and leaves their sleep/eat sign up. One who is fighting,
/// or further away, does not mind it.
#[test]
fn a_campfire_going_out_sends_every_idle_leader_home() {
    let (mut world, _rx) = ti_world(85);
    let fire = npc_here(&mut world, 18_927);
    let mut leader_at = |x: i32| {
        let oid = game_loop::npc::spawn::spawn_npc_at(&mut world, 22_786, x, SPOT.1, SPOT.2, 0)
            .expect("spawned");
        let n = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&oid)
            .unwrap();
        n.display_effect = 2;
        n.vars.insert("dines".to_string(), 1);
        oid
    };
    let idle = leader_at(SPOT.0 + 250);
    let busy = leader_at(SPOT.0 - 200);
    let far = leader_at(SPOT.0 + 900);
    // Off his post by 100, so that home is somewhere to go.
    game_loop::npc::relocate_npc(&mut world, idle, SPOT.0 + 350, SPOT.1, SPOT.2, 0);
    // The fire's first beat, 1 s after its spawn: 30 s + 0, then 1 of 2 or 4
    // — it goes out. The rolls are pinned for that tick alone.
    advance_world(&mut world, 9);
    world
        .objects
        .get_component_mut::<NpcAi>(&busy)
        .unwrap()
        .intention = NpcIntention::Attack;
    world.force_rolls([0, 1]);
    advance_world(&mut world, 1);
    world.clear_forced_rolls();
    assert!(!is_dead(&world, fire));
    let dines = |oid: i32| {
        let n = world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .unwrap();
        (n.vars.get("dines").copied().unwrap_or(0), n.display_effect)
    };
    assert_eq!(dines(idle), (0, 2), "not dining; the sign stays up");
    assert_eq!(dines(busy).0, 1, "the fighting one is left alone");
    assert_eq!(dines(far).0, 1, "and so is the one beyond 600");

    // Three seconds later he walks back to his post.
    advance_world(&mut world, 31);
    let walk = world.objects.get_component::<Movement>(&idle);
    assert_eq!(
        walk.map(|m| (m.0.dest_x, m.0.dest_y)),
        Some((SPOT.0 + 250, SPOT.1)),
        "on his way home"
    );
}

/// A clan dissolving leaves the castle sieges it signed up for.
#[test]
fn a_dissolved_clan_leaves_its_siege_registrations() {
    let (mut world, _db, _l) = combat_test_world();
    world.clans.insert(10, mk_clan(10, 5));
    let mut siege = data::model::siege::Siege::new(3);
    siege.add_clan(10, data::model::siege::SiegeClanType::Attacker);
    world.sieges.insert(3, siege);

    crate::game_loop::clans::destroy_clan(&mut world, 10);

    assert!(!world.sieges[&3].is_registered(10));
}
