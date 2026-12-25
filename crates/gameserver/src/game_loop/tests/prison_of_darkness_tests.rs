//! The Prison of Darkness from the cannons that earn its fragments to
//! Spezion's death, by a party of seven.

use super::ai_others_tests::first_talk;
use super::instance_script_tests::door_open;
use super::talking_island_tests::{PLAYER, npc_here, ti_world};
use super::*;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests;
use crate::game_loop::space::position::pos_of;
use data::model::components::space::Position;

const SCRIPT: &str = "PrisonOfDarkness";
const FRAGMENT: i32 = 17612;
const CANNONBALL: i32 = 17611;
const PARTY: [i32; 7] = [PLAYER, 7_801, 7_802, 7_803, 7_804, 7_805, 7_806];
const ORBIS: (i32, i32, i32) = (213242, 53235, -8213);
const LAIR: (i32, i32, i32) = (184972, 144176, -11755);

fn pass(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
        for client in 1..=7 {
            game_loop::death::handle_appearing(world, client);
        }
        quests::dispatch::handle_creature_see_sweep(world);
    }
    for client in 1..=7 {
        game_loop::death::handle_appearing(world, client);
    }
}

fn put(world: &mut World, player: i32, (x, y, z): (i32, i32, i32)) {
    game_loop::combat::death::teleport_player(world, player, x, y, z);
    let client = PARTY.iter().position(|&p| p == player).unwrap() as u32 + 1;
    game_loop::death::handle_appearing(world, client);
}

fn near(world: &World, player: i32, (x, y, _): (i32, i32, i32)) -> bool {
    let p = pos_of(world, player).unwrap();
    (p.0 - x).abs() < 50 && (p.1 - y).abs() < 50
}

fn here(world: &World, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(instance_of(world, PLAYER))
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|&o| npc_id_of(world, o) == Some(npc_id) && !game_loop::helpers::is_dead(world, o))
        .collect()
}

fn at(world: &mut World, npc_id: i32) -> i32 {
    let npc = here(world, npc_id)[0];
    let to = pos_of(world, npc).unwrap();
    put(world, PLAYER, to);
    first_talk(world, npc);
    npc
}

fn party_inside() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(92);
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    for (i, &mate) in PARTY.iter().enumerate().skip(1) {
        let _rx = ingame_player(&mut world, i as u32 + 1, mate, p.x, p.y, p.z);
        set_level(&mut world, mate, 92);
    }
    make_party(&mut world, &PARTY, LootRule::FindersKeepers);
    let headstone = npc_here(&mut world, 32945);
    for (i, &member) in PARTY.iter().enumerate() {
        event(&mut world, headstone, SCRIPT, "enterInstance");
        assert_eq!(instance_of(&world, PLAYER), 0, "{i}");
        give_item(&mut world, member, 991_000 + i as i32, FRAGMENT, 2);
    }
    give_item(&mut world, PLAYER, 991_050, CANNONBALL, 5);
    event(&mut world, headstone, SCRIPT, "enterInstance");
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    for member in PARTY {
        assert_eq!(instance_of(&world, member), id);
        assert_eq!(item_count(&world, member, FRAGMENT), 1);
    }
    pass(&mut world, 1);
    (world, rx)
}

#[test]
fn the_garden_wants_everyones_record() {
    let (mut world, mut rx) = party_inside();
    let portal = pos_of(&world, here(&world, 32944)[0]).unwrap();
    for member in PARTY {
        assert!(!near(&world, member, portal), "scattered");
    }
    assert_eq!(item_count(&world, PLAYER, CANNONBALL), 0);

    let device = here(&world, 32947)[0];
    let page = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, button: &str| {
        at(world, 32947);
        drain(rx);
        event(world, device, SCRIPT, button);
        any_html(rx)
    };
    assert!(page(&mut world, &mut rx, "leaveRecord").contains("complete"));
    assert!(page(&mut world, &mut rx, "escapeGog").contains("Not all"));
    event(&mut world, device, SCRIPT, "acceptTeleport");
    assert!(!near(&world, PLAYER, ORBIS));
    // Four leave; the two others leave their record too.
    for member in &PARTY[3..] {
        game_loop::space::instances::exit(&mut world, *member);
    }
    let spot = pos_of(&world, device).unwrap();
    for (client, member) in [(2, PARTY[1]), (3, PARTY[2])] {
        put(&mut world, member, spot);
        handle_request_bypass_to_server(
            &mut world,
            client,
            &bypass_body(&format!("npc_{device}_Script {SCRIPT} leaveRecord")),
        );
    }
    assert!(page(&mut world, &mut rx, "escapeGog").contains("Escape now"));
    // One wanders off, and goes through the portal later.
    put(&mut world, PARTY[2], (spot.0 + 5000, spot.1, spot.2));
    event(&mut world, device, SCRIPT, "acceptTeleport");
    assert!(near(&world, PLAYER, ORBIS) && near(&world, PARTY[1], ORBIS));
    assert!(!near(&world, PARTY[2], ORBIS));
    put(&mut world, PARTY[2], portal);
    pass(&mut world, 1);
    assert!(near(&world, PARTY[2], ORBIS), "the portal sees them again");
}

/// Each bomb once, its door and its guards; the Pawn's door; Spezion, and
/// with his death the end (F219).
#[test]
fn bombs_pawn_and_spezion() {
    let (mut world, mut rx) = party_inside();
    let id = instance_of(&world, PLAYER);
    let doors = |world: &World| {
        [26190001, 26190006, 26190005, 26190004].map(|door| door_open(world, id, door))
    };
    assert_eq!(doors(&world), [false; 4]);
    for (bomb, guards, open) in [
        (32951, 3, [true, false, false, false]),
        (32952, 7, [false, true, false, false]),
        (32953, 11, [false, false, true, false]),
    ] {
        assert_eq!(here(&world, bomb).len(), 1);
        let npc = at(&mut world, bomb);
        for _ in 0..2 {
            event(&mut world, npc, SCRIPT, "activateBomb");
        }
        assert_eq!(here(&world, 22983).len(), guards);
        assert_eq!(doors(&world), open);
    }
    let pawn = here(&world, 22985)[0];
    game_loop::npc::death::npc_do_die(&mut world, pawn, PLAYER);
    assert_eq!(doors(&world), [false, false, false, true]);

    let lattice = at(&mut world, 32955);
    event(&mut world, lattice, SCRIPT, "spezionTeleport");
    for member in PARTY {
        assert!(near(&world, member, LAIR));
    }
    pass(&mut world, 1);
    drain(&mut rx);
    let josephina = at(&mut world, 32956);
    assert!(any_html(&mut rx).contains("wake up Spezion"));
    event(&mut world, josephina, SCRIPT, "leaveInstance");
    assert_eq!(instance_of(&world, PLAYER), id, "not yet");
    for _ in 0..2 {
        event(&mut world, josephina, SCRIPT, "spawnSpezion");
        advance_world(&mut world, 10);
    }
    assert!(here(&world, 25779).is_empty());
    advance_world(&mut world, 360);
    let spezion = here(&world, 25779);
    assert_eq!(spezion.len(), 1);
    game_loop::npc::death::npc_do_die(&mut world, spezion[0], PLAYER);
    let now = world.now_millis();
    assert!(world.instances.instance_time(PLAYER, 159, now).0.is_some());
    drain(&mut rx);
    let josephina = at(&mut world, 32956);
    assert!(any_html(&mut rx).contains("Escape the Prison"));
    event(&mut world, josephina, SCRIPT, "leaveInstance");
    assert_eq!(instance_of(&world, PLAYER), 0);
}

/// A lizard's spell sends its target elsewhere in the garden.
#[test]
fn the_lizards_teleport() {
    let (mut world, _rx) = party_inside();
    let lizard = here(&world, 19018)[0];
    let spot = pos_of(&world, lizard).unwrap();
    for (skill, sent) in [(4412, false), (14139, true)] {
        put(&mut world, PLAYER, spot);
        quests::dispatch::notify_spell_finished(&mut world, lizard, 19018, skill, PLAYER);
        assert_eq!(!near(&world, PLAYER, spot), sent);
    }
}

/// The light makes an escort of a phantom, for twenty seconds; slain in that
/// time it leaves both fragments.
#[test]
fn the_cannons_light() {
    let (mut world, mut rx) = ti_world(92);
    let cannon = npc_here(&mut world, 32939);
    let (line, light) = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .find_map(|(t, s)| {
            s.groups.iter().enumerate().find_map(|(g, group)| {
                let l = group.npcs.iter().position(|n| n.npc_id == 32939)?;
                let p = |k: &str| group.npcs[l].parameters[k].parse::<i32>().unwrap();
                let light = (
                    p("LIGHT_ZONE_POS_X"),
                    p("LIGHT_ZONE_POS_Y"),
                    p("LIGHT_ZONE_POS_Z"),
                );
                Some(((t, g, l), light))
            })
        })
        .unwrap();
    let npc = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&cannon)
        .unwrap();
    npc.spawn_ref = line;
    let loc = world.data.spawn_data.spawns[line.0].groups[line.1].npcs[line.2]
        .loc
        .as_ref()
        .map(|l| (l.x, l.y))
        .unwrap();
    let npc = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&cannon)
        .unwrap();
    (npc.spawn_loc.0, npc.spawn_loc.1) = loc;

    let mut use_ball = |world: &mut World| {
        drain(&mut rx);
        event(world, cannon, "Cannon", "useCannonBall");
        any_html(&mut rx)
    };
    assert!(use_ball(&mut world).contains("Preparing"));
    advance_world(&mut world, 11);
    assert!(use_ball(&mut world).contains("do not have"));
    give_item(&mut world, PLAYER, 991_060, CANNONBALL, 2);
    for (dx, id) in [(100, 22965), (200, 22966), (5000, 22967)] {
        game_loop::npc::spawn::spawn_npc_at(&mut world, id, light.0 + dx, light.1, light.2, 0)
            .unwrap();
    }
    use_ball(&mut world);
    assert!(use_ball(&mut world).contains("Preparing"));
    assert_eq!(item_count(&world, PLAYER, CANNONBALL), 1);
    advance_world(&mut world, 35);
    let counts = |world: &mut World| {
        [22965, 22966, 22967, 22979, 22980, 22981].map(|id| npc_count(world, id))
    };
    assert_eq!(counts(&mut world), [0, 0, 1, 1, 1, 0]);
    let ground = |world: &mut World, item: i32| {
        let mut count = 0;
        world
            .objects
            .for_each_mut::<&model::components::commerce::GroundItem>(|g| {
                if g.item_id == item {
                    count += g.count;
                }
            });
        count
    };
    let escort = npcs_of(&mut world, 22979)[0];
    game_loop::npc::death::npc_do_die(&mut world, escort, PLAYER);
    assert_eq!(
        (ground(&mut world, FRAGMENT), ground(&mut world, 17613)),
        (1, 1)
    );
    advance_world(&mut world, 220);
    assert_eq!(counts(&mut world)[4], 0, "its time is up");

    for (roll, balls) in [(1, 0), (0, 1)] {
        let phantom = npcs_of(&mut world, 22967)[0];
        world.force_rolls([roll]);
        quests::notify_kill(&mut world, PLAYER, phantom, 22967, false);
        world.clear_forced_rolls();
        assert_eq!(ground(&mut world, CANNONBALL), balls);
    }
}
