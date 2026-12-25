//! Round 20 parity: the Talking Island folk, the walkers and the small
//! shouters elsewhere (El, the Mystic Tavern employees).

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{SPOT, npc_here, ti_world};

use super::*;
use crate::game_loop::space::position::pos_of;
use data::model::npc::{Npc, Talkable};

const TAVERN_LINES: [i32; 14] = [
    1_803_227, 1_803_228, 1_803_229, 1_803_230, 1_803_231, 1_803_232, 1_803_233, 1_803_234,
    1_803_235, 1_803_236, 1_803_256, 1_803_257, 1_803_258, 1_803_259,
];

fn first_of(world: &mut World, npc_id: i32) -> Option<i32> {
    let mut found = None;
    world.objects.for_each_mut::<&Npc>(|npc| {
        if npc.npc_id == npc_id && found.is_none() {
            found = Some(npc.object_id);
        }
    });
    found
}

/// El of the Keucereus base had no port at all: every ten seconds she points
/// out the jump board to those within 1000.
#[test]
fn el_points_out_the_jump_board() {
    let (mut world, mut rx) = ti_world(20);
    npc_here(&mut world, 32_556);
    drain(&mut rx);
    pass(&mut world, 11);
    assert!(says(&drain(&mut rx), 1_802_461));
}

/// The tavern employees cannot be talked to, and they call out to every
/// player who knows of them, not only those within 1250.
#[test]
fn the_tavern_employees_call_to_all_who_see_them() {
    let (mut world, mut rx) = ti_world(20);
    let near = npc_here(&mut world, 34_202);
    assert!(matches!(
        world.objects.get_component::<Talkable>(&near),
        Some(Talkable(false))
    ));
    drain(&mut rx);
    first_talk(&mut world, near);
    assert!(any_html(&mut rx).is_empty(), "no chat window");
    game_loop::npc::death::despawn_npc_by_oid(&mut world, near);

    game_loop::npc::spawn::spawn_npc_at(&mut world, 34_202, SPOT.0 + 1500, SPOT.1, SPOT.2, 0)
        .expect("spawned");
    drain(&mut rx);
    pass(&mut world, 18);
    let heard = drain(&mut rx);
    assert!(
        TAVERN_LINES.iter().any(|&line| says(&heard, line)),
        "heard from 1500 away"
    );
}

/// Rotina is put down 20 above Mei (Allada beside Rinne, level with her),
/// and a companion sets off after its leader at once, not a second later.
#[test]
fn the_companions_start_out_at_once() {
    let (mut world, _rx) = ti_world(20);
    let mei = npc_here(&mut world, 33_280);
    let (mx, my, mz) = pos_of(&world, mei).unwrap();
    advance_world(&mut world, 2);
    let rotina = first_of(&mut world, 33_027).expect("Rotina came");
    let spawn = world
        .objects
        .get_component::<Npc>(&rotina)
        .unwrap()
        .spawn_loc;
    assert_eq!(spawn.2, mz + 20);
    assert!((spawn.0 - mx - 10).abs() < 50 && (spawn.1 - my - 10).abs() < 50);
    advance_world(&mut world, 5);
    let (rx, ry, _) = pos_of(&world, rotina).unwrap();
    let moved = f64::from(rx - spawn.0).hypot(f64::from(ry - spawn.1));
    assert!(
        moved > 5.0,
        "still at the spawn after half a second: {moved}"
    );

    let rinne = npc_here(&mut world, 33_234);
    let (_, _, rz) = pos_of(&world, rinne).unwrap();
    advance_world(&mut world, 2);
    let allada = first_of(&mut world, 33_220).expect("Allada came");
    let spawn = world
        .objects
        .get_component::<Npc>(&allada)
        .unwrap()
        .spawn_loc;
    assert_eq!(spawn.2, rz);
}
