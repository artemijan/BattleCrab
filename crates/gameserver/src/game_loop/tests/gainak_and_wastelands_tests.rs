//! Herphah, Tarti and Penny of Aden, the Zofans of the
//! Seed of Hellfire, the Wastelands guards and Gainak's war.

use super::*;
use crate::game_loop::npc::minions::count_spawned_minions;
use crate::game_loop::npc::spawn::spawn_npc_at;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::testutils::story::{
    PLAYER, SPOT, npc_here, open_chat, ti_world, unhurt_world,
};
use data::model::components::player::AdminFlags;
use data::zone_data::ZoneKind;

#[test]
fn herphah_tarti_and_penny_show_their_pages() {
    let page = |file: &str, npc: i32| dist_page(&format!("data/scripts/ai/areas/Aden/{file}"), npc);
    let (mut world, mut rx) = unhurt_world(85);
    let herphah = npc_here(&mut world, 34362);
    drain(&mut rx);
    open_chat(&mut world, herphah);
    assert_eq!(any_html(&mut rx), page("Herphah/34362.html", herphah));
    event(&mut world, herphah, "Herphah", "34362-03.html");
    assert_eq!(any_html(&mut rx), page("Herphah/34362-03.html", herphah));
    event(&mut world, herphah, "Herphah", "34362-11.html");
    assert!(any_html(&mut rx).is_empty(), "only pages 01 to 10");

    for (npc, script, roll, voice) in [
        (34360, "Tarti", 1, "tarti_ep50_greeting_9"),
        (34413, "Penny", 2, "peny_ep50_greeting_9"),
    ] {
        let oid = npc_here(&mut world, npc);
        drain(&mut rx);
        world.force_rolls([roll]);
        open_chat(&mut world, oid);
        let out = drain(&mut rx);
        assert!(
            out.iter().any(|p| contains_utf16(p, voice)),
            "{script}'s greeting"
        );
        let html = out
            .iter()
            .find_map(|p| decode_any_html(p))
            .unwrap_or_default();
        assert_eq!(html, page(&format!("{script}/{npc}.html"), oid));
    }
    let penny = npc_here(&mut world, 34413);
    drain(&mut rx);
    event(&mut world, penny, "Penny", "medal");
    assert!(
        any_html(&mut rx).is_empty(),
        "Java's medal buttons do nothing"
    );
}

/// The spawn lines of `npc_id` in the datapack that carry (or not) `param`.
fn lines_with(world: &World, npc_id: i32, param: &str) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    for (s, template) in world.data.spawn_data.spawns.iter().enumerate() {
        for (g, group) in template.groups.iter().enumerate() {
            for (n, def) in group.npcs.iter().enumerate() {
                if def.npc_id == npc_id && def.parameters.contains_key(param) {
                    found.push((s, g, n));
                }
            }
        }
    }
    found
}

#[test]
fn a_zofan_brings_the_family_its_spawn_line_names() {
    const FAMILY: [&str; 9] = [
        "i_adult1_sil",
        "i_adult2_sil",
        "i_adult3_sil",
        "i_child1_sil",
        "i_child2_sil",
        "i_child3_sil",
        "i_child4_sil",
        "i_child5_sil",
        "i_child6_sil",
    ];
    let (mut world, _rx) = unhurt_world(99);
    let (s, g, n) = lines_with(&world, 23215, "i_adult1_sil")[0];
    let named = {
        let params = &world.data.spawn_data.spawns[s].groups[g].npcs[n].parameters;
        FAMILY.iter().filter(|p| params.contains_key(**p)).count()
    };
    assert!(named > 1);
    let zofan = game_loop::npc::spawn::spawn_one(&mut world, s, g, n).expect("spawned");
    assert_eq!(count_spawned_minions(&world, zofan), named);

    let (s, g, n) = lines_with(&world, 23215, "i_childrengarden_guard")[0];
    let guard = game_loop::npc::spawn::spawn_one(&mut world, s, g, n).expect("spawned");
    assert_eq!(
        count_spawned_minions(&world, guard),
        0,
        "a garden guard comes alone"
    );

    let stray = npc_here(&mut world, 23215);
    assert_eq!(
        count_spawned_minions(&world, stray),
        0,
        "no spawn line, no family"
    );
}

const JOEL: i32 = 33516;
const KANILOV: i32 = 27459;
const SAKUM: i32 = 27453;
const COMMANDO: i32 = 19126;
const COMMANDO_CAPTAIN: i32 = 19127;

/// "Attack!", "Follow me!".
fn shouted(out: &[Vec<u8>]) -> bool {
    says(out, 1_811_168) || says(out, 1_811_169)
}

#[test]
fn the_wastelands_commander_has_his_guards_salute() {
    let (mut world, mut rx) = unhurt_world(40);
    npc_here(&mut world, 33434);
    spawn_npc_at(&mut world, 33437, SPOT.0 + 150, SPOT.1, SPOT.2, 0).unwrap();
    drain(&mut rx);
    pass(&mut world, 14);
    let out = drain(&mut rx);
    assert!(shouted(&out));
    // The commander's salute, then each guard's 2.5 to 3.5 s later.
    let salutes = |out: &[Vec<u8>]| out.iter().filter(|p| p[0] == 0x27).count();
    assert!(salutes(&out) >= 1);
    pass(&mut world, 4);
    assert!(salutes(&drain(&mut rx)) >= 1);
}

#[test]
fn joel_goes_for_a_regenerated_kanilov() {
    let (mut world, mut rx) = unhurt_world(40);
    let joel = npc_here(&mut world, JOEL);
    drain(&mut rx);
    let kanilov = spawn_npc_at(&mut world, KANILOV, SPOT.0 + 200, SPOT.1, SPOT.2, 0).unwrap();
    assert!(says(&drain(&mut rx), 1_033_804), "Kanilov appeared again");
    let ai = world.comp::<NpcAi>(joel);
    assert_eq!((ai.intention, ai.target), (NpcIntention::Attack, kanilov));
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&joel)
            .is_some_and(|f| f.invul)
    );
}

#[test]
fn commandos_keep_coming_at_sakum() {
    let (mut world, _rx) = unhurt_world(40);
    let sakum = spawn_npc_at(&mut world, SAKUM, -36_400, 191_700, -3640, 0).unwrap();
    let commandos = living(&world, COMMANDO);
    assert_eq!(commandos.len(), 4, "the first wave");
    for (i, &commando) in commandos.iter().enumerate() {
        assert!(
            living(&world, COMMANDO_CAPTAIN).is_empty(),
            "not before the {i}th falls"
        );
        slay(&mut world, PLAYER, commando);
    }
    assert_eq!(
        living(&world, COMMANDO_CAPTAIN).len(),
        2,
        "then two captains"
    );
    for captain in living(&world, COMMANDO_CAPTAIN) {
        slay(&mut world, PLAYER, captain);
    }
    assert_eq!(
        living(&world, COMMANDO).len(),
        4,
        "then four commandos again"
    );
    slay(&mut world, PLAYER, sakum);
    assert!(
        living_any(&world, &[COMMANDO, COMMANDO_CAPTAIN]).is_empty(),
        "they go with him"
    );
}

/// Gainak's town alone, and its battlefield alone.
const TOWN: (i32, i32, i32) = (16_900, -113_800, -200);
const BATTLEFIELD: (i32, i32, i32) = (17_300, -111_500, -200);
const ASSASSINS: [i32; 3] = [19471, 19472, 19473];

fn flag(world: &World, kind: ZoneKind) -> bool {
    zones::has_zone_flag(world, PLAYER, kind)
}

fn go(world: &mut World, at: (i32, i32, i32)) {
    stand(world, PLAYER, at);
    zones::revalidate_zone(world, PLAYER, true);
}

#[test]
fn gainak_goes_to_war_every_two_to_three_hours() {
    let (mut world, mut rx) = unhurt_world(99);
    let zone = |id: i32| world.data.zone_data.by_id(id).cloned().unwrap();
    let (siege, town) = (zone(60019), zone(60020));
    let inside = |z: &data::zone_data::Zone, (x, y, h): (i32, i32, i32)| z.contains(x, y, h);
    assert!(inside(&town, TOWN) && !inside(&siege, TOWN));
    assert!(inside(&siege, BATTLEFIELD) && !inside(&town, BATTLEFIELD));

    world.force_rolls([0]);
    crate::scripts::ai::areas::gainak_underground::gainak_siege::start(&mut world);
    go(&mut world, TOWN);
    assert!(flag(&world, ZoneKind::Peace));
    go(&mut world, BATTLEFIELD);
    assert!(
        !flag(&world, ZoneKind::Pvp) && !flag(&world, ZoneKind::Siege),
        "no war yet"
    );

    go(&mut world, TOWN);
    pass(&mut world, 7190);
    assert!(!world.gainak_at_war);
    drain(&mut rx);
    pass(&mut world, 20);
    assert!(world.gainak_at_war, "two hours on");
    assert!(says(&drain(&mut rx), 1_600_063), "Gainak in War");
    assert!(!flag(&world, ZoneKind::Peace), "the town is no refuge");
    assert_eq!(living_any(&world, &ASSASSINS).len(), 3);

    go(&mut world, BATTLEFIELD);
    assert!(flag(&world, ZoneKind::Pvp) && flag(&world, ZoneKind::Siege));

    // A kill there scores a PvP kill; one in the town does not.
    let victim = PLAYER + 1;
    let _victim_rx = ingame_player(
        &mut world,
        2,
        victim,
        BATTLEFIELD.0,
        BATTLEFIELD.1,
        BATTLEFIELD.2,
    );
    let kills = |world: &World| world.player(PLAYER).pvp_kills;
    crate::scripts::ai::areas::gainak_underground::gainak_siege::on_player_death(
        &mut world, PLAYER, victim,
    );
    assert_eq!(kills(&world), 1);
    stand(&mut world, victim, TOWN);
    crate::scripts::ai::areas::gainak_underground::gainak_siege::on_player_death(
        &mut world, PLAYER, victim,
    );
    assert_eq!(kills(&world), 1);

    // A fallen assassin is back a minute later.
    let assassin = spawn_npc_at(
        &mut world,
        ASSASSINS[0],
        BATTLEFIELD.0,
        BATTLEFIELD.1,
        BATTLEFIELD.2,
        0,
    )
    .unwrap();
    let before = living_any(&world, &ASSASSINS).len();
    slay(&mut world, PLAYER, assassin);
    assert_eq!(living_any(&world, &ASSASSINS).len(), before - 1);
    pass(&mut world, 61);
    assert_eq!(living_any(&world, &ASSASSINS).len(), before);

    go(&mut world, TOWN);
    drain(&mut rx);
    pass(&mut world, 1800 - 61);
    assert!(!world.gainak_at_war, "half an hour of war");
    assert!(says(&drain(&mut rx), 1_600_066), "Gainak in Peace");
    assert!(flag(&world, ZoneKind::Peace));
}

/// A Mysterious Assassin, standing in for any NPC or summon.
fn assassin_at(world: &mut World, (x, y, z): (i32, i32, i32)) -> i32 {
    spawn_npc_at(world, ASSASSINS[0], x, y, z, 0).expect("spawned")
}

#[test]
fn gainaks_war_reaches_npcs_and_summons_too() {
    let (mut world, _rx) = ti_world(99);
    let in_town = assassin_at(&mut world, TOWN);
    let on_field = assassin_at(&mut world, BATTLEFIELD);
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
    stand(&mut world, PLAYER, BATTLEFIELD);
    zones::on_player_logout_inside(&mut world, PLAYER);
    let at = |world: &World| pos_of(world, PLAYER).unwrap();
    assert_eq!(at(&world), BATTLEFIELD, "nothing happens at peace");

    world.gainak_at_war = true;
    stand(&mut world, PLAYER, TOWN);
    zones::on_player_logout_inside(&mut world, PLAYER);
    assert_eq!(at(&world), TOWN, "the town is not the battlefield");

    stand(&mut world, PLAYER, BATTLEFIELD);
    zones::on_player_logout_inside(&mut world, PLAYER);
    assert_ne!(at(&world), BATTLEFIELD, "sent off to town");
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
