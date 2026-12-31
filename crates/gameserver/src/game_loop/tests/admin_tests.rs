//! GM command tests, split to mirror the `game_loop::admin` modules they
//! exercise; the helpers more than one area needs live here.

mod castle;
mod character;
mod cursed_weapons;
mod effects;
mod gm_tools;
mod guard;
mod items;
mod skills;
mod spawn;
mod teleport;
mod transforms;
mod world;

use super::admin_player_commands_tests::{gm_answer, gm_cmd_confirmed, no_teleport_scatter};
use super::npc_tests::assert_shows;
use super::packet_gap_tests::found_clan;
use super::shift_click_tests::target_of;
use super::*;
use crate::game_loop;
use crate::game_loop::admin;
use crate::game_loop::character::inventory;
use crate::game_loop::space::position::set_position;

/// What a GM (7005) alone in the world is sent for `command`.
fn gm_told(command: &str) -> Vec<Vec<u8>> {
    let (mut world, mut gm_rx) = gm_with_pages(7005);
    gm(&mut world, 1, command);
    drain(&mut gm_rx)
}

/// `oid` enters as a GM (access 100) on client 1; nothing waits in the queue.
fn gm_enters(world: &mut World, oid: i32) -> UnboundedReceiver<bytes::Bytes> {
    let mut gm_rx = ingame_player_access(world, 1, oid, 100);
    drain(&mut gm_rx);
    gm_rx
}

/// A GM (access 100) alone in a world on the datapack's pages; nothing waits
/// in the queue.
fn gm_with_pages(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, mut gm_rx) = player_with_pages(oid, 100);
    drain(&mut gm_rx);
    (world, gm_rx)
}

/// [`with_gm_and_other`] on the datapack's pages.
fn gm_and_other_with_pages(
    gm: i32,
    other: i32,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, gm_rx, other_rx) = with_gm_and_other(gm, other);
    world.data.root = data::DIST_GAME.to_string();
    (world, gm_rx, other_rx)
}

/// An [`admin_world`] with `players`, as `(object id, access level)`, on the
/// clients from 1 up; nothing waits in any queue.
fn admin_world_with<const N: usize>(
    players: [(i32, i32); N],
) -> (World, [UnboundedReceiver<bytes::Bytes>; N]) {
    let (mut world, ..) = admin_world();
    let queues = enter_with_access(&mut world, players);
    (world, queues)
}

/// The window the GM's `command` opens; fails when it opens none.
#[track_caller]
fn window_of(
    world: &mut World,
    gm_rx: &mut UnboundedReceiver<bytes::Bytes>,
    command: &str,
) -> String {
    gm(world, 1, command);
    let window = last_admin_html(&drain(gm_rx));
    window.unwrap_or_else(|| panic!("//{command} opens a window"))
}

/// What the level window reads of a player.
fn set_progress(world: &mut World, oid: i32, level: i32, exp: i64, sp: i64) {
    let p = world.player_mut(oid);
    (p.level, p.exp, p.sp) = (level, exp, sp);
}

/// The html body of the most recent `NpcHtmlMessage` in `packets`, if any.
fn last_admin_html(packets: &[Vec<u8>]) -> Option<String> {
    let pkt = packets
        .iter()
        .rev()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)?;
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    r.read_i32()?; // object id (0 for admin pages)
    r.read_string()
}

fn scan_npc(world: &mut World, oid: i32, gm: i32, dx: i32, dy: i32, dz: i32) {
    const SCAN_MOB: i32 = 47000;
    if world.data.npc_data.get(SCAN_MOB).is_none() {
        let mut t = data::npc_data::default_template(SCAN_MOB);
        t.type_name = "Monster".into();
        t.name = "Scan Target".into();
        world.data.npc_data.insert_for_test(t);
    }
    let pos = world
        .objects
        .get_component::<Position>(&gm)
        .copied()
        .unwrap();
    add_test_npc(
        world,
        oid,
        SCAN_MOB,
        "Monster",
        20,
        pos.x + dx,
        pos.y + dy,
        pos.z + dz,
    );
}

fn has_admin_html(pkts: &[Vec<u8>]) -> bool {
    pkts.iter()
        .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
}
