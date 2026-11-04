//! The Balok battle (`ai/bosses/Balok`, `BattleWithBalokManager`, the
//! `balok` packets).

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::npc::bosses::balok::{self, AVAILABLE_REWARD_VAR, REMAIN_TIME_VAR};
use crate::game_loop::upkeep::global_vars;
use crate::model::components::player::PlayerVariables;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const ME: i32 = 6301;
const NOW: i64 = 1_800_000_000_000;
const REAPER: i32 = 22413;
const SCORPION: i32 = 22416;

struct Setup {
    world: World,
    rx: UnboundedReceiver<bytes::Bytes>,
}

fn setup() -> Setup {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4600_0000..0x4600_1000;
    let rx = ingame_player(&mut world, 1, ME, -18414, 180442, -3862);
    Setup { world, rx }
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn find(out: &[Vec<u8>], op: i16) -> Option<&Vec<u8>> {
    out.iter().rev().find(|p| is_ex(p, op))
}

fn sms(out: &[Vec<u8>]) -> Vec<i16> {
    out.iter()
        .filter(|p| p[0] == opcodes::SYSTEM_MESSAGE)
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect()
}

/// A kill by `ME`, the stage-1 bypass roll missed.
fn kill(world: &mut World, npc_id: i32, rolls: &[i32]) {
    world
        .forced_rolls
        .borrow_mut()
        .extend(rolls.iter().copied());
    balok::on_kill_at(world, ME, npc_id, NOW);
}

fn var(world: &World, key: &str) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&ME)
        .unwrap()
        .get_int(key, 0)
}

fn standing(world: &mut World, npc_id: i32) -> usize {
    let mut n = 0;
    world
        .objects
        .for_each_mut::<&crate::model::npc::Npc>(|npc| {
            if npc.npc_id == npc_id {
                n += 1;
            }
        });
    n
}

#[test]
fn the_day_announces_then_spawns_the_battleground() {
    let Setup { mut world, mut rx } = setup();
    drain(&mut rx);
    balok::handle_start_at(&mut world, NOW);
    assert!(world.balok.in_progress);
    let out = drain(&mut rx);
    let hud = find(&out, opcodes::EX_BALROGWAR_HUD).expect("the HUD");
    assert_eq!(
        (i32_at(hud, 3), i32_at(hud, 7), i32_at(hud, 11)),
        (1, 0, 1200)
    );
    assert_eq!(
        sms(&out),
        vec![sm_ids::THE_BOSS_EXTERMINATION_STARTS_IN_20_MIN]
    );
    assert_eq!(standing(&mut world, REAPER), 0);
    balok::handle_spawn_mobs_at(&mut world, NOW);
    assert!(world.balok.in_battle);
    assert_eq!(
        global_vars::get_i64(&world, REMAIN_TIME_VAR, 0),
        NOW + 1_800_000
    );
    let out = drain(&mut rx);
    let hud = find(&out, opcodes::EX_BALROGWAR_HUD).unwrap();
    assert_eq!((i32_at(hud, 3), i32_at(hud, 7)), (2, 1));
    assert!(standing(&mut world, REAPER) > 0, "the battleground's mobs");
    // The end: no one has 1,000 points, so the loop stops at once.
    balok::finish_and_reward(&mut world, NOW);
    assert_eq!(standing(&mut world, REAPER), 0, "the mobs go");
    assert_eq!(world.balok.reward, 91641, "the consolation reward");
    assert_eq!(var(&world, AVAILABLE_REWARD_VAR), 0);
    assert_ne!(
        world.balok.reward_task, 0,
        "the 30-minute end not cancelled"
    );
    assert_eq!(world.balok.player_points, vec![(ME, 0)], "entered with 0");
}

#[test]
fn kills_score_and_the_waves_follow_the_points() {
    let Setup { mut world, mut rx } = setup();
    balok::handle_start_at(&mut world, NOW);
    balok::handle_spawn_mobs_at(&mut world, NOW);
    kill(&mut world, REAPER, &[4999]);
    kill(&mut world, SCORPION, &[4999]);
    assert_eq!(world.balok.player_points, vec![(ME, 110)]);
    assert_eq!(world.balok.manager_points, 110);
    // Stage 2 at 250,000, the first wave at 320,000.
    world.balok.global_points = 249_990;
    kill(&mut world, REAPER, &[]);
    assert_eq!((world.balok.stage, world.balok.manager_stage), (2, 2));
    world.balok.global_points = 319_990;
    drain(&mut rx);
    kill(&mut world, REAPER, &[]);
    assert!(world.balok.mid_first_spawn);
    assert_eq!(world.balok.bosses.len(), 3);
    let out = drain(&mut rx);
    let info = find(&out, opcodes::EX_BALROGWAR_BOSSINFO).expect("the boss window");
    assert_eq!(i32_at(info, 3), 25956 + 1_000_000, "the real ids now");
    // The three die, each last hit rewarded; Prais first (Kesma first
    // would bring Lord Balok at the end).
    for (id, roll) in [(25957, 0), (25956, 10), (25958, 50)] {
        kill(&mut world, id, &[roll]);
    }
    assert_eq!(world.balok.first_kill_id, 25957);
    assert_eq!(world.balok.boss_states[..3], [2, 2, 2]);
    assert_eq!(world.balok.stage, 3);
    let inv = world.objects.get_component::<Inventory>(&ME).unwrap();
    assert_eq!(
        (inv.count_of(33809), inv.count_of(729), inv.count_of(730)),
        (1, 1, 1)
    );
    // The second wave at 800,000; both die: the final boss.
    world.balok.global_points = 799_990;
    kill(&mut world, REAPER, &[]);
    assert_eq!(world.balok.boss_states[3..], [1, 1]);
    kill(&mut world, 25960, &[50]);
    // A 60 roll: Aqua Balok.
    kill(&mut world, 25959, &[50, 60]);
    assert_eq!(world.balok.stage, 4);
    assert_eq!(world.balok.final_type, 29161);
    assert_eq!(standing(&mut world, 29161), 1);
    // Balok dies: the battle ends with a treasure chest of 97075..=97086.
    drain(&mut rx);
    kill(&mut world, 29161, &[3]);
    assert!(world.balok.balok_killed);
    assert_eq!(world.balok.reward, 97078);
    let out = drain(&mut rx);
    assert!(sms(&out).contains(&sm_ids::YOU_HAVE_WON_THE_BOSS_BATTLE));
    assert_eq!(world.balok.boss_states, [2, 2, 2, 2, 2]);
}

#[test]
fn kesma_killed_first_brings_lord_balok() {
    let Setup { mut world, .. } = setup();
    balok::handle_start_at(&mut world, NOW);
    balok::handle_spawn_mobs_at(&mut world, NOW);
    world.balok.global_points = 319_990;
    world.balok.stage = 2;
    kill(&mut world, REAPER, &[]);
    for id in [25956, 25957, 25958] {
        kill(&mut world, id, &[50]);
    }
    world.balok.global_points = 799_990;
    kill(&mut world, REAPER, &[]);
    kill(&mut world, 25960, &[50]);
    kill(&mut world, 25959, &[50]);
    assert_eq!((world.balok.stage, world.balok.final_type), (5, 29169));
    assert_eq!(standing(&mut world, 29169), 1);
    assert!(world.balok.bosses.is_empty(), "Lord Balok is not tracked");
    // The 30 minutes run out: he stays.
    balok::finish_and_reward(&mut world, NOW);
    assert_eq!(standing(&mut world, 29169), 1);
    assert_eq!(world.balok.final_status, 3);
}

#[test]
fn the_reward_goes_to_those_with_1000_points() {
    let Setup { mut world, mut rx } = setup();
    balok::handle_start_at(&mut world, NOW);
    balok::handle_spawn_mobs_at(&mut world, NOW);
    world.balok.player_points.push((ME, 1000));
    balok::finish_and_reward(&mut world, NOW);
    assert_eq!(var(&world, AVAILABLE_REWARD_VAR), 1);
    assert_eq!(world.balok.reward_task, 0, "the 30-minute end cancelled");
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_BALROGWAR_SHOW_UI, &[]));
    let out = drain(&mut rx);
    let ui = find(&out, opcodes::EX_BALROGWAR_SHOW_UI).expect("the window");
    // Rank, points, the server's points, the reward flag and item.
    assert_eq!(
        (i32_at(ui, 3), i32_at(ui, 7), i32_at(ui, 19), i32_at(ui, 23)),
        (1, 1000, 1, 91641)
    );
    on_packet(&mut world, 1, ex_packet(exop::EX_BALROGWAR_GET_REWARD, &[]));
    let out = drain(&mut rx);
    assert_eq!(find(&out, opcodes::EX_BALROGWAR_GET_REWARD).unwrap()[3], 1);
    assert_eq!(
        inventory::count_of(&world, ME, 91641),
        30,
        "30 below stage 4"
    );
    assert_eq!(var(&world, AVAILABLE_REWARD_VAR), -1);
    on_packet(&mut world, 1, ex_packet(exop::EX_BALROGWAR_GET_REWARD, &[]));
    assert!(find(&drain(&mut rx), opcodes::EX_BALROGWAR_GET_REWARD).is_none());
    // The ranking mail, 40 minutes on.
    let mails = world.mail.inbox_size(ME);
    balok::handle_ranking_reward(&mut world);
    assert_eq!(world.mail.inbox_size(ME), mails + 1);
    assert_eq!(global_vars::get_i64(&world, REMAIN_TIME_VAR, 0), 0);
}

#[test]
fn the_ranking_shows_only_in_battle_with_its_fields_swapped() {
    let Setup { mut world, mut rx } = setup();
    world.balok.player_points.push((ME, 70));
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_BALROGWAR_SHOW_RANKING, &[]),
    );
    assert!(find(&drain(&mut rx), opcodes::EX_BALROGWAR_SHOW_RANKING).is_none());
    world.balok.in_battle = true;
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_BALROGWAR_SHOW_RANKING, &[]),
    );
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_BALROGWAR_SHOW_RANKING).unwrap();
    assert_eq!(i32_at(p, 3), 1);
    assert_eq!(i32_at(p, 7), 70, "points where the rank should be");
    let name_len = u16::from_le_bytes([p[11], p[12]]) as usize;
    assert_eq!(i32_at(p, 13 + name_len * 2), 1, "the rank last");
}

#[test]
fn the_teleport_costs_50000_adena() {
    let Setup { mut world, mut rx } = setup();
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_BALROGWAR_TELEPORT, &[]));
    let out = drain(&mut rx);
    assert!(sms(&out).contains(&sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION));
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 60_000).unwrap();
    on_packet(&mut world, 1, ex_packet(exop::EX_BALROGWAR_TELEPORT, &[]));
    assert_eq!(inventory::adena(&world, ME), 10_000);
}

#[test]
fn a_login_during_the_day_gets_the_hud() {
    let Setup { mut world, mut rx } = setup();
    drain(&mut rx);
    balok::on_enter_world(&mut world, ME);
    assert!(drain(&mut rx).is_empty(), "no battle day");
    world.balok.in_progress = true;
    balok::on_enter_world(&mut world, ME);
    let out = drain(&mut rx);
    assert!(find(&out, opcodes::EX_BALROGWAR_HUD).is_some());
    let info = find(&out, opcodes::EX_BALROGWAR_BOSSINFO).unwrap();
    assert_eq!(info.len(), 3 + 40, "the placeholder window");
}
