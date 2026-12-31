//! Anais and his furnaces; Queen Shyeed, her return and what she leaves.

use super::*;
use crate::game_loop::npc::{death::npc_do_die, death::on_decay};
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{PLAYER, casts, npc_here, raid, strike};
use crate::game_loop::upkeep::global_vars;
use crate::scripts::ai::bosses::queen_shyeed::{self, BLESSING_ZONE, CRY_ZONE, SHYEED};
use data::model::components::combat::CoreAiDisabled;

const ANAIS: i32 = 25701;
const FURNACE: i32 = 18915;
const WARD: i32 = 18929;
const NOVA: i32 = 6326;

/// The furnaces' states, 1 lit and 2 out, as the player sees them change.
fn changes(rx: &mut UnboundedReceiver<bytes::Bytes>, furnaces: &[i32]) -> Vec<(usize, i32)> {
    let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    drain(rx)
        .iter()
        .filter(|p| p.len() == 11 && p[0] == 0xFE)
        .filter_map(|p| {
            let which = furnaces.iter().position(|&f| f == int(p, 3))?;
            Some((which, int(p, 7)))
        })
        .collect()
}

#[test]
fn anais_lights_his_furnaces() {
    let (mut world, mut rx, _) = raid();
    for _ in 0..4 {
        npc_here(&mut world, FURNACE);
    }
    let furnaces = world.npcs_with_id(FURNACE).to_vec();
    // The second of them has his furnaces as well: F243.
    for _ in 0..2 {
        let anais = npc_here(&mut world, ANAIS);
        world.objects.add_components(&anais, CoreAiDisabled);
        drain(&mut rx);
        strike(&mut world, anais, 1.0);
        strike(&mut world, anais, 0.7);
        assert_eq!(changes(&mut rx, &furnaces), [(0, 1)], "one at a time");
        commons::assert_empty!(living(&world, WARD));
        pass(&mut world, 4);
        let first = living(&world, WARD)[0];
        strike(&mut world, anais, 0.7);
        strike(&mut world, anais, 0.7);
        assert_eq!(changes(&mut rx, &furnaces), [(1, 1)]);
        // It bursts beside them, and goes out with its own furnace.
        let seen = casts(&mut world, first, Some(20), 15);
        assert!(seen.contains(&NOVA), "{seen:?}");
        assert_eq!(living(&world, WARD).len(), 2);
        pass(&mut world, 6);
        assert!(!living(&world, WARD).contains(&first));
        assert_eq!(changes(&mut rx, &furnaces), [(0, 2)], "F243");
        pass(&mut world, 5);
        commons::assert_empty!(living(&world, WARD));
        strike(&mut world, anais, 0.5);
        pass(&mut world, 25);
        strike(&mut world, anais, 0.25);
        pass(&mut world, 25);
        strike(&mut world, anais, 0.1);
        assert_eq!(
            changes(&mut rx, &furnaces),
            [(1, 2), (2, 1), (2, 2), (3, 1), (3, 2)]
        );
        on_decay(&mut world, anais);
    }
}

#[test]
fn a_ward_gives_up_on_who_is_far() {
    let (mut world, mut rx, _) = raid();
    let furnace = npc_here(&mut world, FURNACE);
    let anais = npc_here(&mut world, ANAIS);
    world.objects.add_components(&anais, CoreAiDisabled);
    strike(&mut world, anais, 0.9);
    pass(&mut world, 3);
    assert_eq!(living(&world, WARD).len(), 1);
    drain(&mut rx);
    let (x, y, z) = pos_of(&world, PLAYER).unwrap();
    set_position(&mut world, PLAYER, (x + 3000, y, z));
    pass(&mut world, 2);
    commons::assert_empty!(living(&world, WARD));
    assert!(world.npcs_with_id(FURNACE).contains(&furnace));
}

#[test]
fn a_ward_struck_down_puts_out_its_furnace() {
    let (mut world, mut rx, _) = raid();
    npc_here(&mut world, FURNACE);
    let furnaces = world.npcs_with_id(FURNACE).to_vec();
    let anais = npc_here(&mut world, ANAIS);
    world.objects.add_components(&anais, CoreAiDisabled);
    strike(&mut world, anais, 0.9);
    pass(&mut world, 4);
    let ward = living(&world, WARD)[0];
    drain(&mut rx);
    npc_do_die(&mut world, ward, PLAYER);
    assert_eq!(changes(&mut rx, &furnaces), [(0, 2)], "round 5");
    // Nor does the dead ward burst later.
    pass(&mut world, 20);
    commons::assert_empty!(changes(&mut rx, &furnaces));
}

fn heard(world: &World) -> (bool, bool) {
    let on = |id| {
        let zone = world.data.zone_data.by_id(id).unwrap();
        zone.effect.as_ref().unwrap().enabled
    };
    (on(CRY_ZONE), on(BLESSING_ZONE))
}

fn hours_to_return(world: &World) -> i64 {
    let at = global_vars::get_i64(world, "QueenShyeedRespawn", 0);
    (at - commons::util::now_millis()) / 3_600_000
}

#[test]
fn shyeed_dies_and_stays_dead_over_a_restart() {
    let (mut world, _rx, _) = raid();
    queen_shyeed::start(&mut world);
    let shyeed = living(&world, SHYEED)[0];
    assert_eq!(pos_of(&world, shyeed), Some((79_634, -55_428, -6104)));
    assert_eq!(heard(&world), (true, false));
    // By no player's hand: F244.
    npc_do_die(&mut world, shyeed, 0);
    assert_eq!(heard(&world), (false, true));
    assert!((11..=24).contains(&hours_to_return(&world)));
    on_decay(&mut world, shyeed);

    // Who stands in the nest has her blessing.
    set_position(&mut world, PLAYER, (79_634, -55_428, -6104));
    let region = data::model::region::region_of(79_634, -55_428, -6104);
    world.set_player_region(PLAYER, region);
    crate::game_loop::space::zones::revalidate_zone(&mut world, PLAYER, true);
    for _ in 0..5 {
        pass(&mut world, 1);
        crate::game_loop::space::effect_zones::effect_zone_tick(&mut world);
    }
    assert!(has_buff(&world, PLAYER, 6171));
    assert!(!has_buff(&world, PLAYER, 6169));

    // The server starts anew, and she is still dead.
    for id in [CRY_ZONE, BLESSING_ZONE] {
        let zones = &mut world.data.zone_data.zones;
        let zone = zones.iter_mut().find(|z| z.id == id).unwrap();
        zone.effect.as_mut().unwrap().enabled = false;
    }
    queen_shyeed::start(&mut world);
    commons::assert_empty!(living(&world, SHYEED));
    assert_eq!(heard(&world), (false, true), "F244");
}

/// Her time comes; three hours later she leaves, and leaves nothing.
#[test]
fn shyeed_returns_in_her_time_and_leaves() {
    let (mut world, _rx, _) = raid();
    let return_at = |world: &mut World, from_now: i64| {
        let at = commons::util::now_millis() + from_now;
        global_vars::set(world, "QueenShyeedRespawn", &at);
    };
    return_at(&mut world, 10_000);
    queen_shyeed::start(&mut world);
    // The timer runs on ticks, the saved time is read against the real clock:
    // by the time the ticks are up it has passed.
    return_at(&mut world, -1);
    pass(&mut world, 5);
    assert!(living(&world, SHYEED).is_empty(), "not yet");
    pass(&mut world, 6);
    assert_eq!(living(&world, SHYEED).len(), 1);
    assert_eq!(heard(&world), (true, false));
    pass(&mut world, 10_700);
    assert_eq!(living(&world, SHYEED).len(), 1);
    pass(&mut world, 150);
    commons::assert_empty!(living(&world, SHYEED));
    assert_eq!(heard(&world), (false, false));
    assert!((11..=24).contains(&hours_to_return(&world)));
}
