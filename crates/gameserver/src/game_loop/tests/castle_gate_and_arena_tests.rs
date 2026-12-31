//! The gates of a castle under siege, the circlet of its owners, the
//! Broadcasting Tower's pages, and the last counts of Krateis' Cube and the
//! Underground Coliseum.

use super::arena_event_tests::{Rx, clock, coliseum, cube, fight};
use super::*;
use crate::game_loop::combat::death::player_do_die;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::siege::treasury;
use data::door_data::DoorOpenMethod;
use data::model::door::Door;
use data::model::event::{ColiseumFighter, KrateisClock};
use network::server_packets::sm_ids;

const CASTLE: i32 = 3;
const PLAYER: i32 = 2001;
const OWNER: i32 = 2002;
const GATE: i32 = 24_190_001;

/// A castle whose siege is running over x 0..1000, a gate of it at x = 100
/// (`test_door`: a thin wall across the x axis) and a player beside it.
fn besieged_gate(show_hp: bool) -> (World, i32, Rx) {
    let (mut world, _tx, _db, _l) = test_world();
    insert_siege_zone(&mut world, CASTLE, 0, 1000, -1000, 1000);
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    let mut t = test_door(GATE, DoorOpenMethod::None);
    t.show_hp = show_hp;
    let door = crate::game_loop::npc::doors::spawn_door_for_test(&mut world, t);
    let rx = ingame_player(&mut world, 1, PLAYER, 50, 0, -100);
    crate::game_loop::siege::start_siege(&mut world, CASTLE, 0);
    (world, door, rx)
}

fn gate_hp(world: &World, door: i32) -> i32 {
    world.comp::<Door>(door).current_hp
}

/// `DoorStat.getMaxHp` carries the castle upgrade into every reader: the
/// packets, the HP percentage, the target window.
#[test]
fn an_upgraded_gate_shows_its_upgraded_maximum() {
    let (mut world, door, mut rx) = besieged_gate(true);
    treasury::set_door_upgrade(&mut world, GATE, 2);
    assert_eq!(
        crate::game_loop::npc::doors::door_max_hp_of(&world, door),
        2000
    );
    world.comp_mut::<Door>(door).current_hp = 1000;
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
    let (world, door, _rx) = besieged_gate(false);
    assert!(!crate::game_loop::siege::attackable_door(
        &world, PLAYER, door
    ));

    let (mut world2, door2, _rx2) = besieged_gate(true);
    assert!(crate::game_loop::siege::attackable_door(
        &world2, PLAYER, door2
    ));
    let _o = ingame_player(&mut world2, 2, OWNER, 60, 0, -100);
    let mut clan = test_clan(500, OWNER);
    clan.castle_id = CASTLE;
    world2.clans.insert(500, clan);
    world2.player_mut(OWNER).clan_id = 500;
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
    let (mut world, door, mut rx) = besieged_gate(true);
    let blocked = |world: &World| {
        world
            .geo
            .doors
            .check_doors_between(0, (90, 0, -50), (110, 0, -50), false)
    };
    assert!(blocked(&world));
    drain(&mut rx);
    crate::game_loop::siege::damage_door(&mut world, door, i32::MAX);
    assert_eq!(gate_hp(&world, door), 0);
    assert!(!world.geo.doors.is_open(GATE), "not swung open");
    assert!(!blocked(&world), "a dead door does not block");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_CASTLE_GATE_HAS_BEEN_DESTROYED
    ));

    crate::game_loop::siege::end_siege(&mut world, CASTLE);
    assert_eq!(gate_hp(&world, door), 1000);
    assert!(blocked(&world), "raised, it blocks again");
}

/// `CastleManager.removeCirclet`: a member who is not logged in loses the
/// circlet from the database, as Java's offline branch does.
#[test]
fn an_offline_members_circlet_is_deleted_from_the_database() {
    const OFFLINE: i32 = 0x1000_0042;
    let (mut world, _tx, mut db, _l) = test_world();
    treasury::remove_circlet(&mut world, OFFLINE, 1);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteOwnerItemsByItemId {
            owner_id: OFFLINE,
            item_id: 6838,
        }
    )));
    // No castle, no circlet, nothing sent.
    treasury::remove_circlet(&mut world, OFFLINE, 0);
    assert!(drain_db(&mut db).is_empty());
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

/// A cube of two under way in which one has just killed the other, who is
/// returned.
pub(super) fn fallen_in_the_cube() -> (World, i32) {
    let (mut world, _, who, _rx) = cube(2);
    clock(&mut world, KrateisClock::Close);
    clock(&mut world, KrateisClock::Prepare);
    advance_ticks(&mut world, 111);
    let (a, b) = (who[0], who[1]);
    player_do_die(&mut world, b, a);
    (world, b)
}

/// `player`'s client reports that it has loaded where they were sent.
pub(super) fn arrive(world: &mut World, player: i32) {
    let client = crate::game_loop::helpers::client_for_player(world, player).unwrap();
    crate::game_loop::death::handle_appearing(world, client);
}

/// `RespawnTask`: the run that says "1" raises the fallen — nine seconds
/// after the death, not ten.
#[test]
fn the_cube_raises_the_fallen_with_its_last_count() {
    let (mut world, b) = fallen_in_the_cube();
    advance_ticks(&mut world, 85);
    arrive(&mut world, b);
    assert!(is_dead(&world, b), "still counting");
    advance_ticks(&mut world, 7);
    arrive(&mut world, b);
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
    let team = |world: &World, npc: i32| world.comp::<data::model::npc::Npc>(npc).team;
    assert_eq!((team(&world, teams[0]), team(&world, teams[1])), (1, 2));

    let fighter = |world: &World, oid: i32| *world.comp::<ColiseumFighter>(oid);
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
