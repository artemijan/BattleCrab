//! The Ashen Shadow Revolutionaries (260) and the Command Post (259). F249.

use super::crystal_caverns_tests::{MATE, arrive, seven, step_to, targetable};
use super::*;
use crate::game_loop::combat::damage_message::is_invul;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::zones::{has_zone_flag, in_zone, revalidate_zone};
use crate::game_loop::testutils::story::{PLAYER, npc_here, open_chat, strike};
use commons::number::ToNumber;
use data::zone_data::ZoneKind;
use network::server_packets::ex_show_screen_message_npc_string_effect as banner;

const ASHEN: &str = "AshenShadowRevolutionaries";
const POST: &str = "CommandPost";

type Rx = UnboundedReceiver<bytes::Bytes>;

fn enter(level: i32, npc: i32, script: &str) -> (World, Vec<Rx>, i32, i32) {
    let (mut world, all) = seven(level);
    let npc = npc_here(&mut world, npc);
    event(&mut world, npc, script, "enterInstance");
    let id = arrive(&mut world);
    assert_ne!(id, 0);
    (world, all, id, npc)
}

/// Whether this very packet waits on `rx`.
fn received(rx: &mut Rx, pkt: &[u8]) -> bool {
    drain(rx).iter().any(|p| p[..] == *pkt)
}

/// Gludin with `giver` in the chest.
fn gludin(giver: i32) -> (World, Vec<Rx>, i32, i32) {
    let (mut world, all, id, neti) = enter(103, 34095, ASHEN);
    let chest = alive(&world, id, 34101)[0];
    step_to(&mut world, chest);
    open_chat(&mut world, chest);
    assert_eq!(world.instances.get(id).unwrap().npcs.len(), 1);
    // No spy but with the one asked for.
    world.clear_forced_rolls();
    world.force_rolls([giver - 34096, 9]);
    event(&mut world, chest, ASHEN, "openBox");
    world.clear_forced_rolls();
    assert_eq!(status(&world, id), 1);
    assert_eq!(alive(&world, id, giver).len(), 1, "{giver}");
    (world, all, id, neti)
}

#[test]
fn gludin_is_no_peace_zone() {
    let (mut world, _all, id, _) = enter(103, 34095, ASHEN);
    let peace = |world: &World| {
        (
            has_zone_flag(world, PLAYER, ZoneKind::Peace)
                || in_zone(world, PLAYER, ZoneKind::Peace),
            has_zone_flag(world, PLAYER, ZoneKind::Pvp) && in_zone(world, PLAYER, ZoneKind::Pvp),
        )
    };
    revalidate_zone(&mut world, PLAYER, true);
    assert_eq!(peace(&world), (false, true));
    let town = (-80826, 149_775, -3043);
    assert!(
        world
            .data
            .zone_data
            .zones_at(town.0, town.1, town.2)
            .any(|z| z.kind == ZoneKind::Peace)
    );
    stand(&mut world, PLAYER, town);
    revalidate_zone(&mut world, PLAYER, true);
    assert_eq!(peace(&world), (false, true));
    assert_eq!(instance_of(&world, PLAYER), id);

    // Out of town is back at the gate.
    stand(&mut world, PLAYER, (-60000, 152_746, -3100));
    revalidate_zone(&mut world, PLAYER, true);
    pass_with_sweeps(&mut world, 2);
    arrive(&mut world);
    assert_eq!(
        pos_of(&world, PLAYER).map(|p| (p.0, p.1)),
        Some((-77684, 155_984))
    );
}

#[test]
fn neti_refuses_the_strong() {
    let (mut world, mut all) = seven(105);
    let neti = npc_here(&mut world, 34095);
    drain(&mut all[0]);
    event(&mut world, neti, ASHEN, "enterInstance");
    assert!(any_html(&mut all[0]).contains("Only players under level 105"));
    assert_eq!(instance_of(&world, PLAYER), 0);
}

#[test]
fn the_captives_of_gludin() {
    let (mut world, mut all, id, neti) = gludin(34097);
    let chest = alive(&world, id, 34101)[0];
    drain(&mut all[0]);
    open_chat(&mut world, chest);
    assert!(any_html(&mut all[0]).contains("The box is now open"));
    let captive = alive(&world, id, 34104)[0];
    assert!(!targetable(&world, captive));

    // An elite soldier stays at its post.
    let soldier = alive(&world, id, 23652)[0];
    let post = pos_of(&world, soldier);
    pass_with_sweeps(&mut world, 60);
    assert_eq!(pos_of(&world, soldier), post);

    for wave in 1..=2 {
        assert_eq!(status(&world, id), wave);
        slay_every(&mut world, PLAYER, id, 23651);
        let commanders: Vec<i32> = (23653..=23664).flat_map(|c| alive(&world, id, c)).collect();
        assert_eq!(commanders.len(), 1);
        let x = pos_of(&world, commanders[0]).unwrap().0;
        assert_eq!(x, if wave == 1 { -81911 } else { -83028 });
        commons::assert_empty!(alive(&world, id, 34151));
        npc_do_die(&mut world, commanders[0], PLAYER);
    }
    assert_eq!(status(&world, id), 3);
    assert!(targetable(&world, captive));

    // Out and, alone, in again.
    let klaus = alive(&world, id, 34151)[0];
    let mate_client = 2;
    let at = pos_of(&world, klaus).unwrap();
    stand(&mut world, MATE, at);
    let mate_event = |world: &mut World, npc: i32, event: &str| {
        let text = format!("npc_{npc}_Script {ASHEN} {event}");
        bypass(world, mate_client, &text);
    };
    mate_event(&mut world, klaus, "exitInstance");
    arrive(&mut world);
    assert_eq!(instance_of(&world, MATE), 0);
    assert_eq!(instance_of(&world, PLAYER), id);
    let at = pos_of(&world, neti).unwrap();
    stand(&mut world, MATE, at);
    mate_event(&mut world, neti, "enterInstance");
    arrive(&mut world);
    assert_eq!(instance_of(&world, MATE), id, "F249");
}

#[test]
fn the_tasks_of_gludin() {
    let (world, _all, id, _) = gludin(34098);
    assert_eq!(alive(&world, id, 34102).len(), 33);
    let (mut world, _all, id, _) = gludin(34100);
    assert_eq!(alive(&world, id, 34103).len(), 21);
    let altar = alive(&world, id, 34103)[0];
    let at = pos_of(&world, altar);
    step_to(&mut world, altar);
    pass_with_sweeps(&mut world, 20);
    assert_eq!(pos_of(&world, altar), at);
    let (world, _all, id, _) = gludin(34096);
    assert!(alive(&world, id, 34102).is_empty() && alive(&world, id, 34103).is_empty());
    commons::assert_empty!(alive(&world, id, 23650));
}

const FIRST_GATE: (i32, i32, i32) = (-44036, 43258, -8780);
const SECOND_GATE: (i32, i32, i32) = (-44037, 45821, -8050);
const SECOND_FLOOR: i32 = -8092;

const PLAYER_AND_MATES: [i32; 7] = [
    PLAYER,
    MATE,
    MATE + 1,
    MATE + 2,
    MATE + 3,
    MATE + 4,
    MATE + 5,
];

/// A teleport sets one down five above the place.
fn height(world: &World, player: i32) -> i32 {
    pos_of(world, player).unwrap().2
}

fn clear_the_hall(world: &mut World, id: i32) {
    for npc in [23595, 23596, 23597, 23600] {
        assert_eq!(status(world, id), 1);
        slay_every(world, PLAYER, id, npc);
    }
}

const SOLDIERS: [i32; 4] = [23605, 23606, 23607, 23608];
const VANGUARD: [i32; 5] = [23590, 23591, 23592, 23593, 23594];
const PRIESTS: [i32; 5] = [23610, 23612, 23613, 23614, 23615];

fn inmates(world: &World, id: i32, ids: &[i32]) -> Vec<i32> {
    ids.iter().flat_map(|&n| alive(world, id, n)).collect()
}

/// The way from the hall to the first cell, open once everyone inside is up.
#[test]
fn the_first_gate_of_the_command_post() {
    let (mut world, mut all, id, _) = enter(103, 34089, POST);
    pass_with_sweeps(&mut world, 4);
    let geork = alive(&world, id, 26135)[0];
    assert!(is_invul(&world, geork) && !targetable(&world, geork));
    drain(&mut all[0]);
    clear_the_hall(&mut world, id);
    // These may live.
    assert_ne!(alive(&world, id, 23601), [] as [i32; 0]);
    pass_with_sweeps(&mut world, 4);
    assert!(received(
        &mut all[0],
        &banner(1_803_018, 2, 2000, true, &[])
    ));
    assert_eq!(status(&world, id), 2);

    // One has gone home; five go up, and the last one after them.
    crate::game_loop::space::instances::exit(&mut world, MATE + 5);
    arrive(&mut world);
    let first_five = [PLAYER, MATE, MATE + 1, MATE + 2, MATE + 3];
    for player in first_five {
        stand(&mut world, player, FIRST_GATE);
    }
    pass_with_sweeps(&mut world, 4);
    arrive(&mut world);
    for player in first_five {
        assert_eq!(height(&world, player), -8092);
    }
    assert_eq!(status(&world, id), 2, "one is below");
    let vanguard = inmates(&world, id, &VANGUARD);
    assert_eq!(vanguard.len(), 5);
    for npc in vanguard {
        assert!(is_invul(&world, npc) && !targetable(&world, npc));
    }
    stand(&mut world, MATE + 4, FIRST_GATE);
    pass_with_sweeps(&mut world, 7);
    arrive(&mut world);
    assert_eq!(status(&world, id), 4, "F249");
}

/// Four cells, one after another; the second one's inmates are freed.
#[test]
fn the_cells_of_the_command_post() {
    let (mut world, _all, id, _) = enter(103, 34089, POST);
    pass_with_sweeps(&mut world, 4);
    clear_the_hall(&mut world, id);
    pass_with_sweeps(&mut world, 4);
    for player in PLAYER_AND_MATES {
        stand(&mut world, player, FIRST_GATE);
    }
    pass_with_sweeps(&mut world, 4);
    arrive(&mut world);

    for (cell, ids) in [&SOLDIERS[..], &VANGUARD, &SOLDIERS, &PRIESTS]
        .into_iter()
        .enumerate()
    {
        let cell = cell.to_i32();
        assert_eq!(status(&world, id), 4 + cell, "F249");
        assert!(door_open(&world, id, 18_190_100 + 2 * cell));
        if cell < 3 {
            assert!(!door_open(&world, id, 18_190_102 + 2 * cell));
        }
        pass_with_sweeps(&mut world, 25);
        let out: Vec<i32> = inmates(&world, id, ids)
            .into_iter()
            .filter(|&n| targetable(&world, n))
            .collect();
        assert_eq!(
            out.len(),
            [7, 5, 6, 7][usize::try_from(cell).unwrap()],
            "{cell}"
        );
        assert!(out.iter().all(|&n| !is_invul(&world, n)));
        // It is the second cell's freed selves that Java counted on.
        for npc in out {
            npc_do_die(&mut world, npc, PLAYER);
        }
        pass_with_sweeps(&mut world, 4);
    }
    assert_eq!(status(&world, id), 8);
    commons::assert_empty!(alive(&world, id, 26135));
    pass_with_sweeps(&mut world, 20);
    for (freed, x) in (34090..=34094).zip([-44020, -43922, -44014, -44120, -44072]) {
        let npc = alive(&world, id, freed)[0];
        let at = pos_of(&world, npc).unwrap();
        assert_eq!((at.0, at.2), (x, -8097), "F249: {freed}");
    }
}

/// Both gates stay open for one who comes late; Burnstein waits for all.
#[test]
fn a_latecomer_joins_the_fight_with_burnstein() {
    let (mut world, mut all, id, devianne) = enter(103, 34089, POST);
    pass_with_sweeps(&mut world, 4);
    let late = MATE + 5;
    crate::game_loop::space::instances::exit(&mut world, late);
    arrive(&mut world);
    assert_eq!(instance_of(&world, late), 0);
    // The cells are empty.
    world.instances.set_status(id, 8);

    let at = pos_of(&world, devianne).unwrap();
    stand(&mut world, late, at);
    bypass(
        &mut world,
        7,
        &format!("npc_{devianne}_Script {POST} enterInstance"),
    );
    arrive(&mut world);
    assert_eq!(instance_of(&world, late), id);
    for player in PLAYER_AND_MATES.into_iter().filter(|&p| p != late) {
        stand(&mut world, player, SECOND_GATE);
    }
    pass_with_sweeps(&mut world, 4);
    arrive(&mut world);
    assert_eq!(height(&world, PLAYER), -6966);
    assert_eq!(status(&world, id), 8);
    for (gate, up) in [(FIRST_GATE, SECOND_FLOOR), (SECOND_GATE, -6966)] {
        stand(&mut world, late, gate);
        pass_with_sweeps(&mut world, 4);
        arrive(&mut world);
        assert_eq!(height(&world, late), up, "F249: the gates stay open");
    }
    pass_with_sweeps(&mut world, 4);
    assert_eq!(status(&world, id), 9);
    let boss = alive(&world, id, 26136);
    assert_eq!(boss.len(), 1);
    drain(&mut all[0]);
    strike(&mut world, boss[0], 0.5);
    npc_do_die(&mut world, boss[0], PLAYER);
    assert!(received(
        &mut all[0],
        &banner(1_803_021, 2, 10_000, true, &[])
    ));
    let end = world.instances.get(id).unwrap().end_tick.unwrap();
    assert!(end - world.tick <= 5 * 600);
}

#[test]
fn the_watch_outlives_who_began_it() {
    let (mut world, _all, id, _) = enter(103, 34089, POST);
    pass_with_sweeps(&mut world, 4);
    crate::game_loop::space::instances::exit(&mut world, PLAYER);
    arrive(&mut world);
    for oid in inmates(&world, id, &[23595, 23596, 23597, 23600]) {
        npc_do_die(&mut world, oid, MATE);
    }
    pass_with_sweeps(&mut world, 4);
    assert_eq!(status(&world, id), 2, "F249");
}
