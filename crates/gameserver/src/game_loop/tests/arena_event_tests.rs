//! Krateis' Cube, the Underground Coliseum and the Ceremony of Chaos (R21).

use super::*;
use crate::game_loop::combat::death::{die_options, player_do_die};
use crate::game_loop::combat::target::attackable::is_auto_attackable;
use crate::game_loop::events::{self, ceremony_of_chaos, krateis_cube, underground_coliseum};
use crate::game_loop::helpers::{is_dead, player_var_int};
use crate::game_loop::npc::{death::npc_do_die, spawn::spawn_npc_at};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::upkeep::global_vars;
use commons::number::ToNumber;
use data::model::components::player::LastFolkNpc;
use data::model::event::{
    CeremonyPhase, CeremonyStep, Challenger, ColiseumFighter, ColiseumStep, KrateisClock,
    KrateisStep,
};
use network::server_packets::{opcodes, sm_ids};

pub(super) type Rx = UnboundedReceiver<bytes::Bytes>;

fn setup() -> (World, db::CmdRx) {
    let (mut world, db_rx, _) = quest_test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4700_0000..0x4700_1000;
    (world, db_rx)
}

/// `count` players of `level` around a place, object ids from 8500.
fn people(
    world: &mut World,
    count: i32,
    level: i32,
    class_id: i32,
    (x, y, z): (i32, i32, i32),
) -> (Vec<i32>, Vec<Rx>) {
    let exp = world.data.experience.exp_for_level(level);
    (0..count)
        .map(|nth| {
            let oid = 8500 + nth;
            let client = 1 + nth.cast_unsigned();
            let rx = ingame_player(world, client, oid, x + nth * 10, y, z);
            let player = world.player_mut(oid);
            player.level = level;
            player.exp = exp;
            player.class_id = class_id;
            (oid, rx)
        })
        .unzip()
}

/// A button of an NPC right beside the player.
fn press(world: &mut World, client_id: u32, player: i32, npc: i32, command: &str) {
    world.objects.add_components(&player, LastFolkNpc(npc));
    game_loop::space::position::set_position(world, player, pos_of(world, npc).unwrap());
    bypass(world, client_id, &format!("npc_{npc}_{command}"));
}

/// The player's client says its teleport has landed (`Appearing`).
fn land_client(world: &mut World, player: i32) {
    let client = game_loop::helpers::client_for_player(world, player).unwrap();
    game_loop::death::handle_appearing(world, client);
}

fn level_up(world: &mut World, player: i32, level: i32) {
    let exp = world.data.experience.exp_for_level(level);
    let p = world.player_mut(player);
    p.level = level;
    p.exp = exp;
}

fn flags(world: &World, player: i32) -> (bool, bool) {
    let p = world.player(player);
    (p.registered_on_event, p.on_event)
}

// --- Krateis' Cube -----------------------------------------------------------

const CUBE: (i32, i32, i32) = (-70_596, -71_064, -1416);

pub(super) fn cube(n: i32) -> (World, i32, Vec<i32>, Vec<Rx>) {
    let (mut world, _) = setup();
    let geo = std::sync::Arc::get_mut(&mut world.geo).unwrap();
    for t in &world.data.door_data.doors {
        let (z_min, z_max) = (t.z_min(), t.z_max());
        geo.doors
            .register(t.id, t.node_x, t.node_y, z_min, z_max, t.open_by_default);
    }
    crate::game_loop::npc::doors::spawn_doors(&mut world);
    let manager = spawn_npc_at(&mut world, 32503, CUBE.0, CUBE.1, CUBE.2, 0).unwrap();
    // On the hour: 27 minutes to the close, whatever the wall clock says (CI
    // once ran this seconds before :27 and the window shut under the test).
    world.forced_now_millis = Some(0);
    krateis_cube::start(&mut world);
    let (who, mut rx) = people(&mut world, n, 72, 88, CUBE);
    for (i, &oid) in who.iter().enumerate() {
        press(&mut world, 1 + i.to_u32(), oid, manager, "Register 1");
        drain(&mut rx[i]);
    }
    (world, manager, who, rx)
}

pub(super) fn clock(world: &mut World, what: KrateisClock) {
    let seq = world.events.krateis.clock;
    krateis_cube::on_clock(world, seq, what);
}

#[test]
fn the_cube_closes_three_minutes_before_the_half_hour() {
    let minute = 60_000;
    assert_eq!(krateis_cube::until_close(0), 27 * minute);
    assert_eq!(krateis_cube::until_close(26 * minute), minute);
    assert_eq!(krateis_cube::until_close(27 * minute), 30 * minute);
    assert_eq!(krateis_cube::until_close(58 * minute), 29 * minute);
}

#[test]
fn the_cube_takes_its_own_levels_and_lets_go_of_who_cancels() {
    let (mut world, manager, who, mut rx) = cube(2);
    let me = who[0];
    assert_eq!(world.events.krateis.arenas[0].queue, who);
    assert!(flags(&world, me).0);

    // Twice is once.
    press(&mut world, 1, me, manager, "Register 1");
    assert_eq!(world.events.krateis.arenas[0].queue.len(), 2);
    press(&mut world, 1, me, manager, "Cancel");
    assert!(!flags(&world, me).0);
    press(&mut world, 1, me, manager, "Register 2");
    commons::assert_empty!(world.events.krateis.arenas[1].queue);

    // Nobody registers once it is closed.
    clock(&mut world, KrateisClock::Close);
    press(&mut world, 1, me, manager, "Register 1");
    assert_eq!(world.events.krateis.arenas[0].queue, [who[1]]);

    // A cursed weapon stays outside.
    world.events.krateis.registering = true;
    world.player_mut(me).cursed_weapon_equipped_id = 8190;
    drain(&mut rx[0]);
    press(&mut world, 1, me, manager, "Register 1");
    assert!(has_sm(
        &drain(&mut rx[0]),
        sm_ids::YOU_CANNOT_REGISTER_WHILE_IN_POSSESSION_OF_A_CURSED_WEAPON
    ));
    assert_eq!(world.events.krateis.arenas[0].queue, [who[1]]);
}

#[test]
fn a_cube_match_from_the_manager_and_back() {
    let (mut world, _, who, mut rx) = cube(3);
    let (a, b, far) = (who[0], who[1], who[2]);
    game_loop::space::position::set_position(&mut world, far, (0, 0, 0));
    clock(&mut world, KrateisClock::Close);
    clock(&mut world, KrateisClock::Prepare);
    // Who is not there is off the list; the others wait in the cube.
    assert!(!flags(&world, far).0);
    assert_eq!(world.events.krateis.arenas[0].players, [(a, 0), (b, 0)]);
    assert!(pos_of(&world, a).unwrap().2 < -8000);

    advance_ticks(&mut world, 111);
    assert!(world.events.krateis.arenas[0].active);
    let watchers = world.events.krateis.arenas[0].watchers.clone();
    assert_ne!(watchers, [] as [i32; 0]);
    let out = drain(&mut rx[0]);
    assert!(has_sm(&out, sm_ids::THE_MATCH_WILL_START_IN_S1_SEC));
    assert!(out.iter().any(|p| is_ex(p, opcodes::EX_PVP_MATCH_CCRECORD)));
    let door = world.data.arena_events.krateis[0].doors_b[0];
    let is_open = |world: &World| world.geo.doors.is_open(door);
    let first = is_open(&world);

    // Three for a player, one for a monster.
    player_do_die(&mut world, b, a);
    assert!(!die_options(&world, b).to_village);
    krateis_cube::on_monster_kill(&mut world, a);
    assert_eq!(world.events.krateis.arenas[0].players[0], (a, 4));
    assert!(is_dead(&world, b));
    advance_ticks(&mut world, 102);
    // The revive waits for the teleport to land (`onTeleported`).
    land_client(&mut world, b);
    assert!(!is_dead(&world, b), "up in the waiting room after 10 s");
    advance_ticks(&mut world, 150);
    assert!(first && !is_open(&world), "the doors turn");
    advance_ticks(&mut world, 50);
    assert_ne!(world.events.krateis.arenas[0].watchers, watchers);

    // Ten points are paid, four are not.
    for _ in 0..8 {
        krateis_cube::on_monster_kill(&mut world, a);
    }
    player_do_die(&mut world, b, a);
    let coins = |world: &World, who: i32| world.bag(who).count_of(13067);
    let exp = world.player(b).exp;
    advance_ticks(&mut world, 12_000);
    let arena = &world.events.krateis.arenas[0];
    assert!(!arena.active && arena.players.is_empty() && arena.watchers.is_empty());
    assert_eq!(coins(&world, b), 0);
    assert_eq!(world.player(b).exp, exp);
    for who in [a, b] {
        assert!(!flags(&world, who).0 && !is_dead(&world, who));
        let at = pos_of(&world, who).unwrap();
        assert!((at.0 + 70_381).abs() < 200 && (at.1 + 70_937).abs() < 200);
    }
    // The doors stand still now.
    let game = world.events.krateis.arenas[0].game;
    krateis_cube::on_step(&mut world, 0, game - 1, KrateisStep::Doors);
    assert!(!world.events.krateis.arenas[0].active);
}

#[test]
fn an_escape_leaves_the_cube_and_registering_again_is_free() {
    let (mut world, manager, who, _rx) = cube(2);
    clock(&mut world, KrateisClock::Close);
    clock(&mut world, KrateisClock::Prepare);
    advance_ticks(&mut world, 111);
    assert!(events::may_teleport_away(&mut world, who[0]));
    assert!(krateis_cube::match_of(&world, who[0]).is_none());
    // The next match's registration runs beside this one.
    advance_ticks(&mut world, 1800);
    assert!(world.events.krateis.registering);
    press(&mut world, 1, who[0], manager, "Register 1");
    assert_eq!(world.events.krateis.arenas[0].queue, [who[0]]);
    advance_ticks(&mut world, 12_000 - 1800);
    assert!(
        flags(&world, who[0]).0,
        "the end of a match leaves the list of the next alone"
    );
    krateis_cube::on_logout(&mut world, who[0]);
    commons::assert_empty!(world.events.krateis.arenas[0].queue);
}

// --- the Underground Coliseum ------------------------------------------------

const CURATOR: (i32, i32, i32) = (-84_527, -45_519, -10_728);

/// Two parties of two, registered at the first arena, in the countdown.
pub(super) fn coliseum() -> (World, db::CmdRx, Vec<i32>, Vec<Rx>, i32) {
    let (mut world, db_rx) = setup();
    world.cfg.underground_coliseum.party_size = 2;
    let curator = spawn_npc_at(&mut world, 32513, CURATOR.0, CURATOR.1, CURATOR.2, 0).unwrap();
    let now = commons::util::now_millis();
    global_vars::set(&mut world, "UC_START_TIME", &(now - 1000));
    global_vars::set(&mut world, "UC_STOP_TIME", &(now + 7_200_000));
    underground_coliseum::start(&mut world);
    assert!(world.events.underground_coliseum.open);
    let (who, rx) = people(&mut world, 4, 45, 2, CURATOR);
    make_party(&mut world, &who[..2], LootRule::FindersKeepers);
    make_party(&mut world, &who[2..], LootRule::FindersKeepers);
    (world, db_rx, who, rx, curator)
}

pub(super) fn fight(world: &mut World, who: &[i32], curator: i32) {
    press(world, 1, who[0], curator, "register 1");
    press(world, 3, who[2], curator, "register 1");
    advance_ticks(world, 2);
    assert!(world.events.underground_coliseum.arenas[0].busy);
    advance_ticks(world, 600);
    assert!(world.events.underground_coliseum.arenas[0].fighting);
}

fn fame(world: &World, player: i32) -> i32 {
    world.player(player).fame
}

#[test]
fn the_coliseum_takes_the_leaders_of_whole_parties() {
    let (mut world, _, who, _rx, curator) = coliseum();
    press(&mut world, 2, who[1], curator, "register 1");
    let waiting = |world: &World| world.events.underground_coliseum.arenas[0].waiting.len();
    assert_eq!(waiting(&world), 0, "not the leader");
    level_up(&mut world, who[1], 55);
    press(&mut world, 1, who[0], curator, "register 1");
    assert_eq!(waiting(&world), 0, "one member too high");
    level_up(&mut world, who[1], 45);
    press(&mut world, 1, who[0], curator, "register 1");
    press(&mut world, 1, who[0], curator, "register 1");
    assert_eq!(waiting(&world), 1);
    press(&mut world, 1, who[0], curator, "cancel");
    assert_eq!(waiting(&world), 0);
    underground_coliseum::switch(&mut world, false);
    press(&mut world, 1, who[0], curator, "register 1");
    assert_eq!(waiting(&world), 0, "closed");
}

#[test]
fn too_far_from_the_manager_cancels_the_match() {
    let (mut world, _, who, mut rx, curator) = coliseum();
    press(&mut world, 1, who[0], curator, "register 1");
    press(&mut world, 3, who[2], curator, "register 1");
    game_loop::space::position::set_position(&mut world, who[3], (0, 0, 0));
    drain(&mut rx[0]);
    advance_ticks(&mut world, 605);
    let arena = &world.events.underground_coliseum.arenas[0];
    assert!(!arena.fighting && !arena.busy && arena.teams[0].party.is_none());
    assert!(!underground_coliseum::is_fighting(&world, who[0]));
}

#[test]
fn the_fallen_get_up_while_their_tower_stands() {
    let (mut world, _db_rx, who, _rx, curator) = coliseum();
    fight(&mut world, &who, curator);
    let room = |world: &World, who: i32| world.comp::<ColiseumFighter>(who).room;
    assert_eq!(room(&world, who[0]), Some(0));
    assert_eq!(room(&world, who[1]), Some(1));
    let team = |who: i32| world.player(who).team;
    assert_eq!((team(who[0]), team(who[2])), (1, 2));
    assert!(!events::may_teleport_away(&mut world, who[0]));

    // The tower is the enemy's to fell: `UCTower.isAutoAttackable` is open
    // to anyone, and its own team's hits come to nothing.
    let red_tower = world.events.underground_coliseum.arenas[0].teams[1]
        .tower
        .unwrap();
    for (case, hitter, refused) in [("an enemy", who[0], false), ("its own", who[2], true)] {
        assert!(is_auto_attackable(&world, hitter, red_tower), "{case}");
        assert_eq!(
            underground_coliseum::tower_refuses_hit(&world, red_tower, hitter),
            refused,
            "{case}"
        );
    }

    // While it stands, the fallen get up beside it. The room is open then.
    player_do_die(&mut world, who[2], who[0]);
    assert_eq!(
        world.events.underground_coliseum.arenas[0].teams[0].kills,
        1
    );
    assert_eq!(room(&world, who[0]), None);
    assert_eq!(room(&world, who[1]), Some(1));
    assert!(!die_options(&world, who[2]).to_village);
    advance_ticks(&mut world, 101);
    land_client(&mut world, who[2]);
    assert!(!is_dead(&world, who[2]));
}

#[test]
fn a_wiped_team_without_a_tower_loses_the_coliseum() {
    let (mut world, _db_rx, who, mut rx, curator) = coliseum();
    fight(&mut world, &who, curator);
    let red_tower = world.events.underground_coliseum.arenas[0].teams[1].tower;
    npc_do_die(&mut world, red_tower.unwrap(), who[0]);
    assert!(
        world.events.underground_coliseum.arenas[0].teams[1]
            .tower
            .is_none()
    );
    player_do_die(&mut world, who[2], who[0]);
    advance_ticks(&mut world, 2);
    assert!(
        world.events.underground_coliseum.arenas[0].fighting,
        "one of the two still stands"
    );
    // Not by a player's hand counts too.
    let before = fame(&world, who[0]);
    drain(&mut rx[0]);
    player_do_die(&mut world, who[3], who[3]);
    advance_ticks(&mut world, 2);
    let arena = &world.events.underground_coliseum.arenas[0];
    assert!(!arena.fighting && !arena.busy);
    let out = drain(&mut rx[0]);
    assert!(has_sm(&out, sm_ids::THE_BLUE_TEAM_IS_VICTORIOUS));
    assert!(got(&out, opcodes::EX_PVP_MATCH_RECORD));
    assert_eq!(fame(&world, who[0]) - before, 20);
    assert_eq!(fame(&world, who[2]), 0);
    // The fallen get up once their teleport out lands (`onTeleported`).
    for &oid in &who {
        land_client(&mut world, oid);
    }
    for &oid in &who {
        assert!(!underground_coliseum::is_fighting(&world, oid), "{oid}");
        assert!(!is_dead(&world, oid), "{oid}");
        assert!((at(&world, oid).2 + 10_728).abs() < 50, "{oid}: back");
        assert_eq!(world.player(oid).team, 0, "{oid}");
    }
    assert!(world.events.underground_coliseum.best_teams.is_empty());
}

#[test]
fn the_winner_stays_and_its_second_win_is_the_best_team() {
    let (mut world, mut db_rx, who, _rx, curator) = coliseum();
    fight(&mut world, &who, curator);
    // Nobody killed: the first registered wins when the time is up. The loser
    // is back in line before that? Not while it fights.
    press(&mut world, 3, who[2], curator, "register 1");
    commons::assert_empty!(world.events.underground_coliseum.arenas[0].waiting);
    let party = |world: &World, who: i32| world.comp::<model::components::social::PartyRef>(who).0;
    let red = party(&world, who[2]);
    world.events.underground_coliseum.arenas[0]
        .waiting
        .push(model::event::ColiseumEntry {
            party: red,
            since: 0,
        });
    let before = fame(&world, who[0]);
    advance_ticks(&mut world, 6001);
    let arena = &world.events.underground_coliseum.arenas[0];
    assert!(arena.busy && !arena.fighting);
    assert_eq!(arena.teams[0].wins, 1);
    assert_eq!(arena.teams[0].kills, 0);
    assert_eq!(arena.teams[1].party.unwrap().party, red);
    assert_eq!(fame(&world, who[0]) - before, 20);

    advance_ticks(&mut world, 602);
    assert!(world.events.underground_coliseum.arenas[0].fighting);
    // Logging out takes a fighter out, back where they stood.
    underground_coliseum::on_logout(&mut world, who[1]);
    assert!((pos_of(&world, who[1]).unwrap().2 + 10_728).abs() < 50);
    let blue_tower = world.events.underground_coliseum.arenas[0].teams[0].tower;
    npc_do_die(&mut world, blue_tower.unwrap(), who[2]);
    player_do_die(&mut world, who[2], who[0]);
    // The blue team wins by kills this time; the same party pays nothing.
    let seq = world.events.underground_coliseum.arenas[0].seq;
    drain_db(&mut db_rx);
    underground_coliseum::on_step(&mut world, 0, seq, ColiseumStep::Next);
    assert_eq!(fame(&world, who[0]) - before, 20);
    let name = game_loop::helpers::player_name_or_empty(&world, who[0]);
    assert_eq!(
        world.events.underground_coliseum.best_teams.get(&1),
        Some(&(name, 2))
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveUndergroundColiseum { wins: 2, .. }))
    );
}

#[test]
fn closing_the_coliseum_empties_it() {
    let (mut world, _, who, _rx, curator) = coliseum();
    fight(&mut world, &who, curator);
    underground_coliseum::switch(&mut world, false);
    let arena = &world.events.underground_coliseum.arenas[0];
    assert!(!arena.fighting && !arena.busy && arena.teams[0].party.is_none());
    assert!(!underground_coliseum::is_fighting(&world, who[0]));
    let next = global_vars::get_i64(&world, "UC_START_TIME", 0);
    assert!(next > commons::util::now_millis());
}

#[test]
fn the_coliseum_pages_and_teleports() {
    let (mut world, _, who, mut rx, curator) = coliseum();
    for (command, word) in [
        ("listTeams 1", "1. (Participating Team: Team)"),
        ("bestTeam 1", "No team currently has consecutive wins."),
        ("Chat 0", "Arena Manager"),
    ] {
        drain(&mut rx[0]);
        press(&mut world, 1, who[0], curator, command);
        let pages: Vec<String> = drain(&mut rx[0])
            .iter()
            .filter(|p| p[0] == opcodes::NPC_HTML_MESSAGE)
            .map(|p| {
                let units: Vec<u16> = p[5..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                String::from_utf16_lossy(&units)
            })
            .collect();
        assert!(
            pages
                .iter()
                .any(|p| p.contains(word) && !p.contains("missing")),
            "{command}: {pages:?}"
        );
    }
    world
        .events
        .underground_coliseum
        .best_teams
        .insert(1, ("Aces".to_string(), 7));
    press(&mut world, 1, who[0], curator, "bestTeam 1");
    let page = served_html(&mut rx[0]).unwrap();
    assert!(
        page.contains("The greatest team has 7 consecutive wins and it is called Aces."),
        "{page}"
    );
    let helper = spawn_npc_at(&mut world, 32491, -81_896, -49_589, -10_352, 0).unwrap();
    press(&mut world, 1, who[0], helper, "coliseum 4");
    assert!((pos_of(&world, who[0]).unwrap().0 + 79_250).abs() < 200);
}

// --- the Ceremony of Chaos ---------------------------------------------------

const ADEN: (i32, i32, i32) = (83_400, 148_600, -3400);
/// Sigel Phoenix Knight.
const SIXTH_CLASS: i32 = 148;

fn ceremony(n: i32) -> (World, db::CmdRx, Vec<i32>, Vec<Rx>) {
    let (mut world, db_rx) = setup();
    world.cfg.ceremony_of_chaos.competition_days = (0..7).collect();
    world.cfg.ceremony_of_chaos.start_hour = 0;
    let (who, rx) = people(&mut world, n, 90, SIXTH_CLASS, ADEN);
    let clan = 7000;
    make_clan(&mut world, clan, &who, 6);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Open);
    assert!(world.events.ceremony.registering);
    (world, db_rx, who, rx)
}

fn make_clan(world: &mut World, id: i32, members: &[i32], level: i32) {
    let mut clan = test_clan(id, members[0]);
    clan.level = level;
    world.clans.insert(id, clan);
    for m in members {
        world.player_mut(*m).clan_id = id;
    }
}

fn join(world: &mut World, n: usize) {
    for client in 1..=n.to_u32() {
        ceremony_of_chaos::handle_join(world, client);
    }
}

#[test]
fn the_ceremony_is_held_on_its_evenings() {
    let hour = 3_600_000;
    let days = [2, 3, 4];
    // 1970-01-01 was a Thursday.
    let open = |now| ceremony_of_chaos::until_open(&days, 18, now);
    assert_eq!(open(0), Some(18 * hour));
    assert_eq!(open(20 * hour), Some(0));
    assert_eq!(open(24 * hour), Some((4 * 24 + 18) * hour), "next Tuesday");
    assert_eq!(ceremony_of_chaos::until_open(&[], 18, 0), None);
}

#[test]
fn challengers_are_split_evenly() {
    use ceremony_of_chaos::split;
    assert_eq!(split(2, 18, 5), [2]);
    assert_eq!(split(19, 18, 5), [10, 9]);
    assert_eq!(split(90, 18, 5), [18; 5]);
}

#[test]
fn the_winner_is_the_last_one_standing() {
    use ceremony_of_chaos::winner_of;
    let c = |player, score, defeated| Challenger {
        player,
        score,
        defeated,
        from: (0, 0, 0),
    };
    assert_eq!(winner_of(&[c(1, 0, false), c(2, 5, true)]), Some(1));
    assert_eq!(winner_of(&[c(1, 1, false), c(2, 2, false)]), Some(2));
    assert_eq!(winner_of(&[c(1, 2, false), c(2, 2, false)]), None);
    assert_eq!(winner_of(&[c(1, 2, true), c(2, 2, true)]), None);
}

#[test]
fn the_ceremony_names_its_conditions() {
    let (mut world, _, who, mut rx) = ceremony(2);
    level_up(&mut world, who[0], 84);
    drain(&mut rx[0]);
    ceremony_of_chaos::handle_html(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx[0]),
        sm_ids::ONLY_CHARACTERS_LEVEL_85_OR_ABOVE_MAY_PARTICIPATE_IN_THE_TOURNAMENT
    ));
    level_up(&mut world, who[0], 90);
    ceremony_of_chaos::handle_html(&mut world, 1);
    assert!(
        drain(&mut rx[0])
            .iter()
            .any(|p| p[0] == opcodes::NPC_HTML_MESSAGE)
    );
    bypass(&mut world, 1, "pledgegame?command=apply");
    assert_eq!(world.events.ceremony.registered, [who[0]]);
    assert!(flags(&world, who[0]).0);
    ceremony_of_chaos::handle_join(&mut world, 1);
    assert_eq!(world.events.ceremony.registered.len(), 1);
    // One is too few.
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    assert!(!flags(&world, who[0]).0);
    assert!(!world.events.ceremony.registering);
    ceremony_of_chaos::handle_join(&mut world, 1);
    commons::assert_empty!(world.events.ceremony.registered);
}

#[test]
fn a_ceremony_from_the_invitation_to_the_way_home() {
    let (mut world, _, who, mut rx) = ceremony(3);
    join(&mut world, 3);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    advance_ticks(&mut world, 601);
    let m = world.events.ceremony.matches[0].clone();
    assert_eq!(m.challengers.len(), 3);
    let shown = |world: &World, who: i32| world.player(who).shown_name().to_string();
    assert_eq!(shown(&world, who[1]), "Challenger2");
    assert_eq!(flags(&world, who[0]), (false, true));
    assert_eq!(game_loop::helpers::instance_of(&world, who[0]), m.instance);
    assert_eq!(item_count(&world, who[0], 35991), 1);
    let out = drain(&mut rx[0]);
    for opcode in [
        opcodes::EX_CURIOUS_HOUSE_ENTER,
        opcodes::EX_CURIOUS_HOUSE_MEMBER_LIST,
    ] {
        assert!(out.iter().any(|p| is_ex(p, opcode)));
    }
    // Nobody is hurt before it starts.
    let hidden = |world: &World, who: i32| {
        let f = world.admin_flags(who);
        f.hidden || f.invul
    };
    assert!(hidden(&world, who[0]));
    for client in 1..=3 {
        game_loop::death::handle_appearing(&mut world, client);
    }
    advance_ticks(&mut world, 602);
    assert!(!hidden(&world, who[0]));
    assert!(is_auto_attackable(&world, who[0], who[1]));

    // Two fall to the first; the second of them gives up watching.
    player_do_die(&mut world, who[1], who[0]);
    assert!(!die_options(&world, who[1]).to_village);
    ceremony_of_chaos::handle_leave(&mut world, 2);
    assert!(!is_dead(&world, who[1]));
    assert_eq!(shown(&world, who[1]), format!("P{}", who[1]));
    assert!((pos_of(&world, who[1]).unwrap().0 - 43_201).abs() < 50);
    // Round 20: what was not drunk stays in the bag, as in Java.
    assert_eq!(item_count(&world, who[1], 35991), 1);
    drain(&mut rx[0]);
    player_do_die(&mut world, who[2], who[0]);
    advance_ticks(&mut world, 11);
    let out = drain(&mut rx[0]);
    assert!(has_sm(&out, sm_ids::CONGRATULATIONS_C1_YOU_WIN_THE_MATCH));
    let result = |out: &[Vec<u8>]| {
        out.iter()
            .find(|p| is_ex(p, opcodes::EX_CURIOUS_HOUSE_RESULT))
            .map(|p| p[7])
    };
    assert_eq!(result(&out), Some(1));
    assert_eq!(result(&drain(&mut rx[2])), Some(2));
    assert_eq!(item_count(&world, who[0], 45584), 5);
    assert_eq!(item_count(&world, who[0], 36333), 1);
    assert_eq!(item_count(&world, who[0], 35982), 1);
    assert_eq!(item_count(&world, who[2], 35982), 0);
    assert_eq!(
        player_var_int(&world, who[0], "CEREMONY_OF_CHAOS_MARKS", 0),
        5
    );
    assert_eq!(
        global_vars::get_i64(&world, "COC_TOP_MEMBER", 0),
        i64::from(who[0])
    );

    advance_ticks(&mut world, 605);
    assert!(world.events.ceremony.matches.is_empty());
    for &oid in [&who[0], &who[2]] {
        assert!(!is_dead(&world, oid) && !hidden(&world, oid));
        assert_eq!(flags(&world, oid), (false, false));
        assert_eq!(game_loop::helpers::instance_of(&world, oid), 0);
        assert!((pos_of(&world, oid).unwrap().0 - ADEN.0).abs() < 100);
    }
}

/// The match starts with its "1 second" line, and runs to the end of the
/// arena's time, a second short.
#[test]
fn the_ceremony_fights_on_the_arenas_clock() {
    let (mut world, _, _who, _rx) = ceremony(2);
    join(&mut world, 2);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    advance_ticks(&mut world, 601 + 595);
    let m = world.events.ceremony.matches[0].clone();
    assert_eq!(m.phase, CeremonyPhase::Fighting);
    let end = world.instances.get(m.instance).unwrap().end_tick.unwrap();
    assert_eq!(m.ends_at_tick, end - 10);
}

/// A tie pays no best killer.
#[test]
fn a_tied_ceremony_pays_no_best_killer() {
    const BEST_KILLER_REWARD: i32 = 35982;
    let (mut world, _, who, mut rx) = ceremony(4);
    join(&mut world, 4);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    advance_ticks(&mut world, 601 + 602);
    player_do_die(&mut world, who[2], who[0]);
    player_do_die(&mut world, who[3], who[1]);
    drain(&mut rx[0]);
    advance_ticks(&mut world, 5410);
    assert!(has_sm(
        &drain(&mut rx[0]),
        sm_ids::THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE
    ));
    for &oid in &who {
        assert_eq!(item_count(&world, oid, BEST_KILLER_REWARD), 0);
    }
}

#[test]
fn a_ceremony_ends_when_its_time_is_up() {
    let (mut world, _, who, mut rx) = ceremony(2);
    join(&mut world, 2);
    ceremony_of_chaos::on_step(&mut world, CeremonyStep::Close);
    advance_ticks(&mut world, 601 + 602);
    drain(&mut rx[0]);
    // Round 20: the fight runs to the end of the arena's ten minutes, a
    // second short, not five minutes.
    advance_ticks(&mut world, 5370);
    assert_eq!(world.events.ceremony.matches.len(), 1);
    advance_ticks(&mut world, 40);
    assert!(has_sm(
        &drain(&mut rx[0]),
        sm_ids::THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE
    ));
    assert_eq!(item_count(&world, who[0], 45584), 0);
    // Who logs out now wakes up where they came from.
    ceremony_of_chaos::on_logout(&mut world, who[0]);
    assert!((pos_of(&world, who[0]).unwrap().0 - ADEN.0).abs() < 100);
    assert!(!ceremony_of_chaos::is_challenger(&world, who[0]));
}

#[test]
fn the_month_crowns_its_ruler_once() {
    let (mut world, _, who, _rx) = ceremony(2);
    global_vars::set(&mut world, "COC_TOP_MEMBER", &who[0]);
    global_vars::set(&mut world, "COC_TOP_MARKS", &15);
    ceremony_of_chaos::monthly_reset(&mut world);
    assert_eq!(global_vars::get_i64(&world, "COC_TOP_MARKS", -1), 0);
    let reputation = world.clans[&7000].reputation_score;
    for _ in 0..2 {
        ceremony_of_chaos::on_login(&mut world, who[0]);
        ceremony_of_chaos::on_login(&mut world, who[1]);
    }
    let ruler = |who: i32| world.player(who).true_hero;
    assert!(ruler(who[0]) && !ruler(who[1]));
    assert_eq!(item_count(&world, who[0], 35565), 1);
    assert_eq!(item_count(&world, who[0], 35564), 1);
    assert_eq!(fame(&world, who[0]), 5000);
    assert_eq!(world.clans[&7000].reputation_score - reputation, 150_000);
}

#[test]
fn a_ceremony_fought_counts_for_the_butler() {
    let (mut world, _, who, _rx) = ceremony(2);
    let script = world
        .quests
        .by_name("Q10748_MysteriousSuggestion1")
        .unwrap();
    let mut ctx =
        crate::game_loop::quests::QuestCtx::outside_event(&mut world, 1, who[0], script.clone());
    ctx.ensure_qs();
    ctx.start_quest();
    for expected in [1, 2, 2] {
        crate::game_loop::quests::dispatch::notify_ceremony_match_result(&mut world, who[0]);
        assert_eq!(item_count(&world, who[0], 35544), expected);
    }
    let ctx = crate::game_loop::quests::QuestCtx::outside_event(&mut world, 1, who[0], script);
    assert_eq!(ctx.cond(), 2);
}
