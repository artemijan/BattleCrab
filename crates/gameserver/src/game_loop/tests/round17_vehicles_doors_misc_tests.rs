//! Round 17: vehicles, doors, minigames and the remaining player tasks
//! (`Door`, `DoorStat`, `RaceManager`, `BroadcastingTower`, Krateis' Cube,
//! the Underground Coliseum, `IllegalPlayerActionTask`).

use super::arena_event_tests::{Rx, clock, coliseum, cube, fight};
use super::*;
use crate::game_loop::activities::monster_race;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::DamageHit;
use crate::game_loop::combat::death::player_do_die;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::siege::treasury;
use data::door_data::DoorOpenMethod;
use data::model::door::Door;
use data::model::event::{ColiseumFighter, KrateisClock};
use data::model::inventory::Inventory;
use data::model::monster_race::{HistoryInfo, RaceState};
use network::server_packets::sm_ids;

const CASTLE: i32 = 3;
const PLAYER: i32 = 2001;
const OWNER: i32 = 2002;
const GATE: i32 = 24190001;

/// A castle whose siege is running over x 0..1000, a gate of it at x = 100
/// (`test_door`: a thin wall across the x axis) and a player beside it.
fn besieged_gate(show_hp: bool, wall: bool) -> (World, i32, Rx) {
    let (mut world, _tx, _db, _l) = test_world();
    insert_siege_zone(&mut world, CASTLE, 0, 1000, -1000, 1000);
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    let mut t = test_door(GATE, DoorOpenMethod::None);
    t.show_hp = show_hp;
    t.is_wall = wall;
    let door = crate::game_loop::npc::doors::spawn_door_for_test(&mut world, t);
    let rx = ingame_player(&mut world, 1, PLAYER, 50, 0, -100);
    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);
    (world, door, rx)
}

fn hp(world: &World, door: i32) -> i32 {
    world
        .objects
        .get_component::<Door>(&door)
        .unwrap()
        .current_hp
}

/// `DoorStat.getMaxHp` carries the castle upgrade into every reader: the
/// packets, the HP percentage, the target window.
#[test]
fn an_upgraded_gate_shows_its_upgraded_maximum() {
    let (mut world, door, mut rx) = besieged_gate(true, false);
    treasury::set_door_upgrade(&mut world, GATE, 2);
    assert_eq!(
        crate::game_loop::npc::doors::door_max_hp_of(&world, door),
        2000
    );
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 1000;
    assert_eq!(
        crate::game_loop::helpers::current_hp_percent(&world, door),
        50
    );
    drain(&mut rx);
    crate::game_loop::npc::doors::broadcast_status(&world, door);
    let status = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::DOOR_STATUS_UPDATE)
        .expect("DoorStatusUpdate");
    let int_at = |o: usize| i32::from_le_bytes(status[o..o + 4].try_into().unwrap());
    assert_eq!((int_at(21), int_at(25)), (1000, 2000), "current, max");
    assert_eq!(int_at(9), 3, "6 - ceil(1000 / 2000 * 6)");
}

/// `Door.isAutoAttackable`: a door that hides its HP is never attackable,
/// the owning clan may not strike its own gate, and an NPC never.
#[test]
fn only_a_gate_that_shows_its_hp_and_not_its_owners() {
    let (world, door, _rx) = besieged_gate(false, false);
    assert!(!crate::game_loop::siege::attackable_door(
        &world, PLAYER, door
    ));

    let (mut world2, door2, _rx2) = besieged_gate(true, false);
    assert!(crate::game_loop::siege::attackable_door(
        &world2, PLAYER, door2
    ));
    let _o = ingame_player(&mut world2, 2, OWNER, 60, 0, -100);
    let mut clan = test_clan(500, OWNER);
    clan.castle_id = CASTLE;
    world2.clans.insert(500, clan);
    world2
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .clan_id = 500;
    assert!(!crate::game_loop::siege::attackable_door(
        &world2, OWNER, door2
    ));
    add_test_npc(&mut world2, 0x5000_0001, 20001, "Monster", 10, 70, 0, -100);
    assert!(!crate::game_loop::siege::attackable_door(
        &world2,
        0x5000_0001,
        door2
    ));
}

/// `Door.doDie` during a siege: the gate stays shut and broken (passable),
/// the area hears system message 288, and the end of the siege raises it.
#[test]
fn a_gate_broken_in_a_siege_stays_shut_and_lets_everyone_through() {
    let (mut world, door, mut rx) = besieged_gate(true, false);
    let blocked = |world: &World| {
        world
            .geo
            .doors
            .check_doors_between(0, (90, 0, -50), (110, 0, -50), false)
    };
    assert!(blocked(&world));
    drain(&mut rx);
    crate::game_loop::siege::damage_door(&mut world, door, i32::MAX);
    assert_eq!(hp(&world, door), 0);
    assert!(!world.geo.doors.is_open(GATE), "not swung open");
    assert!(!blocked(&world), "a dead door does not block");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_CASTLE_GATE_HAS_BEEN_DESTROYED
    ));

    crate::game_loop::siege::end_siege(&mut world, CASTLE);
    assert_eq!(hp(&world, door), 1000);
    assert!(blocked(&world), "raised, it blocks again");
}

/// `Door.reduceCurrentHp`: a wall takes no damage from a player.
#[test]
fn a_player_cannot_break_a_wall() {
    let (mut world, door, _rx) = besieged_gate(true, true);
    crate::game_loop::combat::apply_door_damage(
        &mut world,
        PLAYER,
        door,
        300,
        DamageHit::default(),
    );
    assert_eq!(hp(&world, door), 1000);
}

/// `getNewBoat(..., heading)`: a ferry is put at its dock facing the harbor's
/// way, and whoever stands there is shown it so (they all used to face 0,
/// east, until they first sailed).
#[test]
fn a_ferry_is_shown_facing_its_harbors_way() {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.general.allow_boat = true;
    // On the Gludin dock.
    let mut rx = ingame_player(&mut world, 1, 100, -95_686, 150_700, -3610);
    drain(&mut rx);
    crate::game_loop::space::boats::spawn_boats(&mut world);

    let shown: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == server_packets::opcodes::VEHICLE_INFO)
        .collect();
    assert_eq!(shown.len(), 1, "the one ferry of this dock");
    // Object id, x, y, z, heading.
    let int = |at: usize| i32::from_le_bytes(shown[0][at..at + 4].try_into().unwrap());
    let (oid, heading) = (int(1), int(17));
    assert_ne!(heading, 0);
    assert_eq!(
        world
            .objects
            .get_component::<data::model::boat::Boat>(&oid)
            .unwrap()
            .heading,
        heading
    );
    assert_eq!(
        world
            .objects
            .get_component::<Position>(&oid)
            .unwrap()
            .heading,
        heading
    );
}

fn race() -> (World, Rx) {
    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 2;
    world.id_pool = 0x8000_0000..0x8000_0100;
    insert_adena_template(&mut world);
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    (world, rx)
}

fn race_ticket(world: &mut World, race_id: i32, lane: i32) -> i32 {
    let oid = inventory::add_inventory_item(world, 100, 4443, 1).unwrap()[0];
    world
        .objects
        .get_component_mut::<Inventory>(&100)
        .unwrap()
        .set_ticket_fields(oid, lane, race_id, 5);
    oid
}

fn has_item(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&100)
        .unwrap()
        .items()
        .iter()
        .any(|i| i.object_id == oid)
}

/// `CalculateWin`: "$s1 disappeared.", "You have earned $s1 adena.", and the
/// first page again; a ticket of the race still running is not cashed.
#[test]
fn cashing_a_ticket_speaks_and_a_running_races_ticket_is_kept() {
    let (mut world, mut rx) = race();
    world.monster_race.history.push(HistoryInfo {
        race_id: 1,
        first: 3,
        second: 5,
        odd_rate: 2.0,
    });
    world.monster_race.history.push(HistoryInfo {
        race_id: 2,
        ..Default::default()
    });
    let live = race_ticket(&mut world, 2, 1);
    monster_race::race_bypass(&mut world, 1, 100, 600, &format!("CalculateWin {live}"));
    assert!(has_item(&world, live), "the running race's ticket stays");

    let won = race_ticket(&mut world, 1, 3);
    drain(&mut rx);
    monster_race::race_bypass(&mut world, 1, 100, 600, &format!("CalculateWin {won}"));
    assert!(!has_item(&world, won));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S1_DISAPPEARED));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
    );
}

/// Lanes are 1–8 and prices 11–18 (Java takes 9 and overruns at 19); and the
/// verbs belong to the Race Manager only.
#[test]
fn a_ticket_names_a_real_lane_at_the_race_manager_only() {
    let (mut world, _rx) = race();
    world.monster_race.state = RaceState::AcceptingBets;
    inventory::add_inventory_item(&mut world, 100, 57, 10_000);
    let ticket = |world: &World| {
        world
            .objects
            .get_component::<data::model::components::player::RaceTicket>(&100)
            .map_or([0, 0], |t| t.0)
    };
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 9");
    assert_eq!(ticket(&world), [0, 0]);
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 3");
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 19");
    assert_eq!(ticket(&world), [0, 0], "19 starts over");

    add_test_npc(&mut world, 601, 30001, "Merchant", 70, 0, 0, 0);
    monster_race::race_bypass(&mut world, 1, 100, 601, "BuyTicket 3");
    assert_eq!(ticket(&world), [0, 0], "not at a merchant");
}

/// `BroadcastingTower.showChatWindow`: the tower's own pages, the Oracle set
/// at the four Oracle spots.
#[test]
fn a_broadcasting_tower_shows_its_observation_pages() {
    let (mut world, _tx, _db, _l) = test_world();
    add_test_npc(&mut world, 700, 31031, "BroadcastingTower", 70, 0, 0, 0);
    add_test_npc(
        &mut world,
        701,
        31031,
        "BroadcastingTower",
        70,
        -79_880,
        86_530,
        0,
    );
    let page = crate::game_loop::space::observation::tower_page;
    assert_eq!(page(&world, 700, 31031, 0), "observation/31031.htm");
    assert_eq!(page(&world, 700, 31031, 1), "observation/31031-1.htm");
    assert_eq!(page(&world, 701, 31031, 0), "observation/31031-Oracle.htm");
    assert_eq!(
        page(&world, 701, 31031, 2),
        "observation/31031-Oracle-2.htm"
    );
}

/// `RespawnTask`: the run that says "1" raises the fallen — nine seconds
/// after the death, not ten.
#[test]
fn the_cube_raises_the_fallen_with_its_last_count() {
    let (mut world, _, who, _rx) = cube(2);
    clock(&mut world, KrateisClock::Close);
    clock(&mut world, KrateisClock::Prepare);
    advance_ticks(&mut world, 111);
    let (a, b) = (who[0], who[1]);
    player_do_die(&mut world, b, a);
    let land = |world: &mut World| {
        let client = crate::game_loop::helpers::client_for_player(world, b).unwrap();
        crate::game_loop::death::handle_appearing(world, client);
    };
    advance_ticks(&mut world, 85);
    land(&mut world);
    assert!(is_dead(&world, b), "still counting");
    advance_ticks(&mut world, 7);
    land(&mut world);
    assert!(!is_dead(&world, b), "up with the 1");
}

/// `UCTower.getTeam()` gives the towers their team circles, and only a kill
/// by the other team counts a death and opens the room (`UCTeam.onKill`).
#[test]
fn coliseum_towers_wear_their_team_and_a_fall_is_no_kill() {
    let (mut world, _db, who, _rx, curator) = coliseum();
    fight(&mut world, &who, curator);
    let teams = [0, 1].map(|t| {
        world.events.underground_coliseum.arenas[0].teams[t]
            .tower
            .unwrap()
    });
    let team = |world: &World, npc: i32| {
        world
            .objects
            .get_component::<data::model::npc::Npc>(&npc)
            .unwrap()
            .team
    };
    assert_eq!((team(&world, teams[0]), team(&world, teams[1])), (1, 2));

    let fighter = |world: &World, oid: i32| {
        *world
            .objects
            .get_component::<ColiseumFighter>(&oid)
            .unwrap()
    };
    let room = fighter(&world, who[2]).room;
    assert!(room.is_some());
    player_do_die(&mut world, who[2], who[2]);
    assert_eq!(fighter(&world, who[2]).deaths, 0);
    assert_eq!(fighter(&world, who[2]).room, room, "the room stays shut");
}

/// `IllegalPlayerActionTask` holds the `Player`: a GM who logs out in the five
/// seconds is still a GM, and is not jailed.
#[test]
fn a_gm_who_logs_out_is_not_punished_for_an_illegal_action() {
    use data::model::punishment::{IllegalActionPunishment, PunishmentAffect, PunishmentType};
    let (mut world, _tx, _db, _l) = test_world();
    crate::game_loop::moderation::punishment::on_illegal_action_punish(
        &mut world,
        PLAYER,
        "test",
        IllegalActionPunishment::Jail,
        &("Gm".to_string(), "gm".to_string(), true),
    );
    assert!(!world.punishments.has_punishment(
        &PLAYER.to_string(),
        PunishmentAffect::Character,
        PunishmentType::Jail
    ));
}
