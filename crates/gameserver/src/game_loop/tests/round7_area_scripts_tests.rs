//! Round 7's area scripts: Herphah, Tarti and Penny of Aden, the Zofans of the
//! Seed of Hellfire, the Wastelands guards and Gainak's war.

use super::ai_others_tests::first_talk;
use super::crystal_caverns_tests::stand;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};

use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::minions::count_spawned_minions;
use crate::game_loop::npc::{death::npc_do_die, spawn::spawn_npc_at};
use data::model::components::player::AdminFlags;
use data::zone_data::ZoneKind;

type Rx = UnboundedReceiver<bytes::Bytes>;

fn world_of(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    world.data.root = data::DIST_GAME.to_string();
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    (world, rx)
}

fn alive(world: &World, ids: &[i32]) -> Vec<i32> {
    ids.iter()
        .flat_map(|&id| world.npcs_with_id(id).to_vec())
        .filter(|&oid| !is_dead(world, oid))
        .collect()
}

#[test]
fn herphah_tarti_and_penny_show_their_pages() {
    let (mut world, mut rx) = world_of(85);
    let herphah = npc_here(&mut world, 34362);
    drain(&mut rx);
    first_talk(&mut world, herphah);
    assert!(any_html(&mut rx).contains("I traveled around the continent"));
    event(&mut world, herphah, "Herphah", "34362-03.html");
    assert!(any_html(&mut rx).contains("Zones recommended for level 85"));
    event(&mut world, herphah, "Herphah", "34362-11.html");
    assert!(any_html(&mut rx).is_empty(), "only pages 01 to 10");

    for (npc, script, roll, voice, page) in [
        (
            34360,
            "Tarti",
            1,
            "tarti_ep50_greeting_9",
            "Unworldly Visitors",
        ),
        (
            34413,
            "Penny",
            2,
            "peny_ep50_greeting_9",
            "Your ability is a reflection",
        ),
    ] {
        let oid = npc_here(&mut world, npc);
        drain(&mut rx);
        world.force_rolls([roll]);
        first_talk(&mut world, oid);
        let out = drain(&mut rx);
        assert!(
            out.iter().any(|p| contains_utf16(p, voice)),
            "{script}'s greeting"
        );
        let html = out
            .iter()
            .find_map(|p| decode_any_html(p))
            .unwrap_or_default();
        assert!(html.contains(page), "{script}: {html}");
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
    let (mut world, _rx) = world_of(99);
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

#[test]
fn the_wastelands_commander_has_his_guards_salute() {
    let (mut world, mut rx) = world_of(40);
    npc_here(&mut world, 33434);
    spawn_npc_at(&mut world, 33437, SPOT.0 + 150, SPOT.1, SPOT.2, 0).unwrap();
    drain(&mut rx);
    pass(&mut world, 14);
    let out = drain(&mut rx);
    assert!(
        says(&out, 1_811_168) || says(&out, 1_811_169),
        "Attack! or Follow me!"
    );
    // The commander's salute, then each guard's 2.5 to 3.5 s later.
    let salutes = |out: &[Vec<u8>]| out.iter().filter(|p| p[0] == 0x27).count();
    assert!(salutes(&out) >= 1);
    pass(&mut world, 4);
    assert!(salutes(&drain(&mut rx)) >= 1);
}

#[test]
fn joel_goes_for_a_regenerated_kanilov() {
    let (mut world, mut rx) = world_of(40);
    let joel = npc_here(&mut world, JOEL);
    drain(&mut rx);
    let kanilov = spawn_npc_at(&mut world, KANILOV, SPOT.0 + 200, SPOT.1, SPOT.2, 0).unwrap();
    assert!(says(&drain(&mut rx), 1_033_804), "Kanilov appeared again");
    let ai = world.objects.get_component::<NpcAi>(&joel).unwrap();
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
    let (mut world, _rx) = world_of(40);
    let sakum = spawn_npc_at(&mut world, SAKUM, -36_400, 191_700, -3640, 0).unwrap();
    let commandos = alive(&world, &[COMMANDO]);
    assert_eq!(commandos.len(), 4, "the first wave");
    for (i, &commando) in commandos.iter().enumerate() {
        assert!(
            alive(&world, &[COMMANDO_CAPTAIN]).is_empty(),
            "not before the {i}th falls"
        );
        npc_do_die(&mut world, commando, PLAYER);
    }
    assert_eq!(
        alive(&world, &[COMMANDO_CAPTAIN]).len(),
        2,
        "then two captains"
    );
    for captain in alive(&world, &[COMMANDO_CAPTAIN]) {
        npc_do_die(&mut world, captain, PLAYER);
    }
    assert_eq!(
        alive(&world, &[COMMANDO]).len(),
        4,
        "then four commandos again"
    );
    npc_do_die(&mut world, sakum, PLAYER);
    assert!(
        alive(&world, &[COMMANDO, COMMANDO_CAPTAIN]).is_empty(),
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
    let (mut world, mut rx) = world_of(99);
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
    assert_eq!(alive(&world, &ASSASSINS).len(), 3);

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
    let kills = |world: &World| {
        world
            .objects
            .get_component::<Player>(&PLAYER)
            .unwrap()
            .pvp_kills
    };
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
    let before = alive(&world, &ASSASSINS).len();
    npc_do_die(&mut world, assassin, PLAYER);
    assert_eq!(alive(&world, &ASSASSINS).len(), before - 1);
    pass(&mut world, 61);
    assert_eq!(alive(&world, &ASSASSINS).len(), before);

    go(&mut world, TOWN);
    drain(&mut rx);
    pass(&mut world, 1800 - 61);
    assert!(!world.gainak_at_war, "half an hour of war");
    assert!(says(&drain(&mut rx), 1_600_066), "Gainak in Peace");
    assert!(flag(&world, ZoneKind::Peace));
}
