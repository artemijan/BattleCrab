//! Round 28 backlog, combat/AI slice. Deterministic:
//! no roll is left unpinned, no wall clock.

use super::*;
use crate::game_loop::space::position;
use data::model::components::combat::ItemTargetRef;
use data::model::components::commerce::GroundItem;
use data::model::components::space::PathWait;
use data::model::components::space::Position;
use data::model::npc::{AggroList, Npc, NpcAi, NpcIntention};
use geo::worker::PathEvent;

const ME: i32 = 28_101;
const MOB: i32 = 28_301;
const MOB_ID: i32 = 92_801;

fn hate_count(world: &World, oid: i32) -> usize {
    world
        .objects
        .get_component::<AggroList>(&oid)
        .map_or(0, |a| a.0.len())
}

/// A wounded monster at `x` fighting `ME`, spawned at the origin: past the
/// 1500 leash once `x` is.
fn dragged_mob(world: &mut World, x: i32) {
    add_test_npc(world, MOB, MOB_ID, "Monster", 20, x, 0, 0);
    world
        .objects
        .get_component_mut::<Npc>(&MOB)
        .unwrap()
        .spawn_loc = (0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&MOB)
        .unwrap()
        .cur_hp = 10.0;
    add_hate(world, MOB, ME, 100.0, 100.0);
    let tick = world.tick;
    let ai = world.objects.get_component_mut::<NpcAi>(&MOB).unwrap();
    ai.intention = NpcIntention::Attack;
    ai.global_aggro = 0;
    ai.attack_timeout_tick = tick + 10_000;
}

// --- §2: the leash walks the mob home (MOVE_TO the spawn) --------------------

/// `AttackableAI.thinkAttack`'s leash: `setIntention(MOVE_TO, spawn)`. The
/// mob walks the whole way (no teleport), the 1 s think leaves it alone on
/// the way, and the arrival (`onEvtArrived`) sets ACTIVE on the spawn point.
#[test]
fn a_leashed_mob_walks_to_its_spawn_and_arrives_active() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 1700, 0);
    dragged_mob(&mut world, 1600);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);
    assert_eq!(intention(&world, MOB), NpcIntention::MoveTo);
    assert_eq!(hate_count(&world, MOB), 0);
    let hp = world.objects.get_component::<Vitals>(&MOB).unwrap();
    assert_eq!(hp.cur_hp, hp.max_hp as f64, "restored once, when it fires");

    let mut halfway = None;
    for _ in 0..600 {
        advance_world(&mut world, 1);
        let x = position::pos_of(&world, MOB).unwrap().0;
        if halfway.is_none() && x < 800 {
            halfway = Some(intention(&world, MOB));
        }
        if intention(&world, MOB) != NpcIntention::MoveTo {
            break;
        }
    }
    assert_eq!(
        halfway,
        Some(NpcIntention::MoveTo),
        "still walking home halfway there"
    );
    let (x, y, _) = position::pos_of(&world, MOB).unwrap();
    assert!(
        x.abs() <= 1 && y.abs() <= 1,
        "arrived on its spawn point, at ({x}, {y})"
    );
    assert_ne!(intention(&world, MOB), NpcIntention::MoveTo);
}

/// On the way home the mob still answers a hit: `onActionAttacked` sets
/// ATTACK whatever the intention was.
#[test]
fn a_hit_on_the_way_home_turns_the_mob_back() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 1700, 0);
    dragged_mob(&mut world, 1600);
    drain(&mut rx);
    ai::npc_ai_tick(&mut world);
    assert_eq!(intention(&world, MOB), NpcIntention::MoveTo);
    // Struck past the leash range, `onEvtAttacked`'s think would only send it
    // home again (Java's `thinkAttack` leash runs first); let it walk back
    // inside the range, then strike.
    for _ in 0..600 {
        if world
            .objects
            .get_component::<data::model::components::space::Position>(&MOB)
            .is_some_and(|p| p.x < 1400)
        {
            break;
        }
        advance_world(&mut world, 1);
    }
    assert_eq!(
        intention(&world, MOB),
        NpcIntention::MoveTo,
        "still on the way"
    );

    combat::npc_receive_damage(&mut world, MOB, ME, 1.0, combat::DamageHit::default());

    assert_eq!(intention(&world, MOB), NpcIntention::Attack);
    assert!(hate_count(&world, MOB) > 0, "the attacker is hated again");
}

// --- §5: AttackRequest on an unselected target only selects it ---------------

/// `if (player.getTarget() != target) target.onAction(player)`: the first
/// request selects, the second attacks.
#[test]
fn an_attack_request_selects_first_and_attacks_second() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 20, 0, 0);
    drain(&mut rx);

    handle_attack_request(&mut world, 1, &attack_request_body(MOB));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&ME).unwrap().0,
        Some(MOB)
    );
    assert!(!world.objects.has_component::<Intent>(&ME), "no attack yet");
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::MY_TARGET_SELECTED
    ));

    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(MOB));
    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(model::PlayerIntent::Attack { .. }))
    ));
}

/// A request on a ground item the player does not hold is the item's click
/// (`ItemAction`): the walk to pick it up, not an attack.
#[test]
fn an_attack_request_on_a_ground_item_walks_to_pick_it_up() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        5,
        0,
        200,
        0,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    assert!(!world.objects.has_component::<ItemTargetRef>(&ME));

    handle_attack_request(&mut world, 1, &attack_request_body(item));

    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(model::PlayerIntent::PickUp { .. }))
    ));
}

// --- §3: a routed plain chase is not range-tested between its thinks ---------

/// A pick-up chase walking its own geodata route: a player who comes within
/// reach mid-route (here, put there) walks on — Java's think only looks at
/// the 2 s revalidate and the route's end.
#[test]
fn a_routed_pick_up_chase_does_not_stop_in_reach_mid_route() {
    let (mut world, ..) = test_world();
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(20, 18, geo::synthetic_region(geo::fence_column));
    let (tx, paths) = std::sync::mpsc::channel();
    world.path = tx;
    let _rx = ingame_player(&mut world, 1, ME, 8, 16_008, 0);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        3,
        0,
        400,
        16_008,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    combat::start_pickup_intent(&mut world, ME, item);
    let to = paths.try_recv().expect("the fence: a search").to;
    let seq = world.objects.get_component::<PathWait>(&ME).unwrap().seq;
    let path = vec![(8, 16_200, 0), (390, 16_200, 0), (to.0, to.1, 0)];
    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: ME,
            to,
            path: Some(path),
        },
    );
    assert!(world.objects.has_component::<Movement>(&ME));

    // Mid-route, inside the 36 pick-up reach of the item.
    world.objects.get_component_mut::<Position>(&ME).unwrap().x = 390;
    world.objects.get_component_mut::<Position>(&ME).unwrap().y = 16_020;
    combat::player_combat_tick(&mut world);

    assert!(
        world.objects.has_component::<GroundItem>(&item),
        "not picked up between think moments"
    );
    assert!(world.objects.has_component::<Movement>(&ME), "walks on");
}

// --- §4: a plain NPC move under one unit arrives at once ----------------------

/// `moveToLocation`'s first gate: `distance < 1` → `notifyAction(ARRIVED)`,
/// off the geodata too. MOVE_TO becomes ACTIVE with no leg.
#[test]
fn an_npc_move_under_one_unit_arrives_at_once() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);

    ai::set_move_to_intention(&mut world, MOB, 300, 0, 0);

    assert_eq!(intention(&world, MOB), NpcIntention::Active);
    assert!(!world.objects.has_component::<Movement>(&MOB));
}

// --- §1: a pet's weapon is its stat base -------------------------------------

const PET_FANG: i32 = 3903;

/// `calcWeaponBaseValue`'s pet branch: the weapon's P./M.Atk, P.Atk speed,
/// critical rate, range and random damage add to the pet's bases. Mithril
/// Canine carries no `mAtkSpd`, and the port adds nothing for it (J, fixed:
/// Java adds the base again).
#[test]
fn a_pet_weapon_adds_to_the_pet_bases() {
    use super::servitor_tests::{CID, OWNER, servitor_world, summoned_pet};
    use data::model::components::stats::CombatStats;
    use data::model::inventory::PetInventory;

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = PET_FANG;
    t.name = "Mithril Canine".into();
    t.kind = data::item_data::kinds::ItemKind::Weapon;
    t.body_part = data::item_data::SLOT_R_HAND;
    t.for_npc = true;
    world.data.item_data.insert_for_test(t);
    world.data.item_data.set_item_stats_for_test(
        PET_FANG,
        data::item_data::template::ItemStats {
            bonuses: vec![
                (Stat::PhysicalAttack, 16.0),
                (Stat::MagicalAttack, 14.0),
                (Stat::CriticalRate, 8.0),
                (Stat::PhysicalAttackSpeed, 277.0),
            ],
            atk_range: Some(40),
            random_damage: Some(10),
            ..Default::default()
        },
    );
    let pet = summoned_pet(&mut world);
    let fang = {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<PetInventory>(&OWNER)
            .unwrap()
            .0
            .add_item(&data.item_data, 7_600_101, PET_FANG, 1)
    };
    let before = world
        .objects
        .get_component::<CombatStats>(&pet)
        .copied()
        .unwrap();

    crate::game_loop::servitor::equip_pet_item(&mut world, OWNER, pet, fang);

    let after = world
        .objects
        .get_component::<CombatStats>(&pet)
        .copied()
        .unwrap();
    assert_eq!(
        crate::game_loop::combat::attack::active_weapon_id(&world, pet),
        PET_FANG
    );
    // The bases go through the finalizers: `(level + 89) / 100` is 0.9 at
    // level 1, M.Atk takes its 2.2072nd power, and the critical rate is ×10.
    let near = |got: f64, want: f64| (got - want).abs() < 1e-6;
    assert!(
        near(after.p_atk - before.p_atk, 16.0 * 0.9),
        "P.Atk base + 16"
    );
    assert!(
        near(after.m_atk - before.m_atk, 14.0 * 0.9f64.powf(2.2072)),
        "M.Atk base + 14"
    );
    assert_eq!(after.p_atk_spd, before.p_atk_spd + 277);
    assert!(
        near(after.crit_hit - before.crit_hit, 80.0),
        "critical rate base + 8"
    );
    assert_eq!(after.atk_range, before.atk_range + 40);
    assert_eq!(after.random_dmg, before.random_dmg + 10);
    assert_eq!(
        after.m_atk_spd, before.m_atk_spd,
        "no mAtkSpd, nothing added"
    );
}
