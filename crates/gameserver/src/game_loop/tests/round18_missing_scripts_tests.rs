//! Round 18's audit of the six area scripts first ported in round 7: Gainak's
//! war for summons and NPCs and for a logout on the battlefield, and the
//! Wastelands commander's shout radius.

use super::crystal_caverns_tests::stand;
use super::talking_island_tests::{PLAYER, SPOT, ti_world};

use super::*;
use crate::game_loop::npc::spawn::spawn_npc_at;
use crate::game_loop::space::position::pos_of;
use data::zone_data::ZoneKind;

/// Gainak's town alone, and its battlefield alone.
const GAINAK_TOWN: (i32, i32, i32) = (16_900, -113_800, -200);
const GAINAK_FIELD: (i32, i32, i32) = (17_300, -111_500, -200);
/// A Mysterious Assassin, standing in for any NPC or summon.
const ASSASSIN: i32 = 19471;

fn npc_at(world: &mut World, (x, y, z): (i32, i32, i32)) -> i32 {
    spawn_npc_at(world, ASSASSIN, x, y, z, 0).expect("spawned")
}

#[test]
fn gainaks_war_reaches_npcs_and_summons_too() {
    let (mut world, _rx) = ti_world(99);
    let in_town = npc_at(&mut world, GAINAK_TOWN);
    let on_field = npc_at(&mut world, GAINAK_FIELD);
    let is = |world: &World, oid: i32, kind: ZoneKind| zones::in_zone(world, oid, kind);

    assert!(is(&world, in_town, ZoneKind::Peace), "the town at peace");
    assert!(!is(&world, on_field, ZoneKind::Siege) && !is(&world, on_field, ZoneKind::Pvp));

    world.gainak_at_war = true;
    assert!(!is(&world, in_town, ZoneKind::Peace), "no refuge at war");
    assert!(is(&world, on_field, ZoneKind::Siege) && is(&world, on_field, ZoneKind::Pvp));
}

#[test]
fn a_logout_on_gainaks_battlefield_at_war_is_stored_in_town() {
    let (mut world, _rx) = ti_world(99);
    stand(&mut world, PLAYER, GAINAK_FIELD);
    zones::on_player_logout_inside(&mut world, PLAYER);
    let at = |world: &World| pos_of(world, PLAYER).unwrap();
    assert_eq!(at(&world), GAINAK_FIELD, "nothing happens at peace");

    world.gainak_at_war = true;
    stand(&mut world, PLAYER, GAINAK_TOWN);
    zones::on_player_logout_inside(&mut world, PLAYER);
    assert_eq!(at(&world), GAINAK_TOWN, "the town is not the battlefield");

    stand(&mut world, PLAYER, GAINAK_FIELD);
    zones::on_player_logout_inside(&mut world, PLAYER);
    assert_ne!(at(&world), GAINAK_FIELD, "sent off to town");
}

/// "Attack!", "Follow me!".
fn shouted(out: &[Vec<u8>]) -> bool {
    says(out, 1_811_168) || says(out, 1_811_169)
}

#[test]
fn the_wastelands_commanders_shout_carries_a_thousand() {
    let (mut world, mut rx) = ti_world(40);
    let far = spawn_npc_at(&mut world, 33434, SPOT.0 + 1100, SPOT.1, SPOT.2, 0).unwrap();
    drain(&mut rx);
    pass(&mut world, 14);
    assert!(!shouted(&drain(&mut rx)), "1100 away is out of earshot");

    game_loop::npc::death::despawn_npc_by_oid(&mut world, far);
    spawn_npc_at(&mut world, 33434, SPOT.0 + 900, SPOT.1, SPOT.2, 0).unwrap();
    drain(&mut rx);
    pass(&mut world, 14);
    assert!(shouted(&drain(&mut rx)), "900 away hears it");
}
