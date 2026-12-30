//! The Pailakas: instances 43, 44, 45 and those under the castles (80–88);
//! with them the `TeleportZone`s, NPCs out of sight and what lies on an
//! instance's floor.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::{alive, give_quest, strike};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::{pos_of, set_position};
use data::model::components::commerce::GroundItem;
use data::model::components::player::AdminFlags;
use data::model::components::space::HiddenNpc;
use data::model::components::stats::Vitals;

const Q128: &str = "Q00128_PailakaSongOfIceAndFire";
const Q129: &str = "Q00129_PailakaDevilsLegacy";
const Q144: &str = "Q00144_PailakaInjuredDragon";
const Q727: &str = "Q00727_HopeWithinTheDarkness";
pub(super) const MATE: i32 = 7_902;
const SPECIAL_CAMERA: u8 = 0xD6;

type Rx = UnboundedReceiver<bytes::Bytes>;

fn hardy(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    world.cfg.general.instance_finish_time_min = 5;
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    // The sweep that boot starts; it goes on by itself.
    game_loop::quests::handle_creature_see_sweep(&mut world);
    (world, rx)
}

/// Through the button of `npc`, and arrived.
fn go_in(world: &mut World, npc: i32, script: &str, button: &str) -> i32 {
    event(world, npc, script, button);
    game_loop::death::handle_appearing(world, 1);
    instance_of(world, PLAYER)
}

fn near(world: &World, oid: i32, spot: (i32, i32, i32), within: f64) -> bool {
    let p = pos_of(world, oid).unwrap();
    f64::from(p.0 - spot.0).hypot(f64::from(p.1 - spot.1)) <= within
}

/// What lies in the instance: item id and count.
fn floor(world: &mut World, id: i32) -> Vec<(i32, i64)> {
    let mut items = Vec::new();
    world
        .objects
        .for_each_mut::<(&GroundItem, &model::components::space::InstanceId)>(|(g, i)| {
            if i.0 == id {
                items.push((g.item_id, g.count));
            }
        });
    items
}

#[test]
fn the_forgotten_temple() {
    const SCRIPT: &str = "PailakaSongOfIceAndFire";
    let (mut world, mut rx) = hardy(50);
    let adler = npc_here(&mut world, 32497);
    drain(&mut rx);
    assert_eq!(
        go_in(&mut world, adler, SCRIPT, "enter"),
        0,
        "F245: no quest"
    );
    give_quest(&mut world, PLAYER, Q128, "1");
    set_level(&mut world, PLAYER, 60);
    assert_eq!(go_in(&mut world, adler, SCRIPT, "enter"), 0);
    assert!(!any_html(&mut rx).contains("Adler"), "F245: no page either");
    set_level(&mut world, PLAYER, 50);
    let id = go_in(&mut world, adler, SCRIPT, "enter");
    assert_eq!(world.instances.get(id).unwrap().template_id, 43);

    // Bottles and braziers: a blow, a drop for most, and gone in 3 seconds.
    let bottles = [alive(&world, id, 32492), alive(&world, id, 32493)].concat();
    assert!(bottles.len() >= 16, "{}", bottles.len());
    drain(&mut rx);
    for &bottle in &bottles {
        let at = pos_of(&world, bottle).unwrap();
        step(&mut world, PLAYER, at);
        strike(&mut world, bottle, 1.0);
    }
    let seen = drain(&mut rx).iter().filter(|p| p[0] == 0x16).count();
    let items = floor(&mut world, id);
    assert!(items.len() >= bottles.len() / 2);
    assert_eq!(seen, items.len(), "the player sees them fall");
    assert!(
        items
            .iter()
            .all(|i| [13032, 13033, 13040, 13041].contains(&i.0))
    );
    assert!(items.iter().all(|i| (1..=10).contains(&i.1)));
    pass(&mut world, 4);
    assert!(alive(&world, id, 32492).is_empty() && alive(&world, id, 32493).is_empty());

    // Bloom, out of sight from the start, comes and goes.
    let bloom = alive(&world, id, 18616)[0];
    let hidden = |world: &World| world.objects.has_component::<HiddenNpc>(&bloom);
    assert!(hidden(&world));
    let shown = (0..245).any(|_| {
        pass(&mut world, 1);
        !hidden(&world)
    });
    assert!(shown);
    let gone = (0..250).any(|_| {
        pass(&mut world, 1);
        hidden(&world)
    });
    assert!(gone);
    let before = floor(&mut world, id).len();
    npc_do_die(&mut world, bloom, PLAYER);
    assert!(floor(&mut world, id).len() > before);

    // Off the temple's floor, and back.
    step(&mut world, PLAYER, (-52875, 188_232, -4696));
    step(&mut world, PLAYER, (-52875, 198_232, -4696));
    pass(&mut world, 2);
    assert!(near(&world, PLAYER, (-52875, 188_232, 0), 10.0));

    // What lay there goes with the instance.
    instances::destroy(&mut world, id);
    assert!(floor(&mut world, id).is_empty());
}

/// Round 5: the Adler at the temple's end sends one who has finished to
/// the Scroll of Escape (`32510-00.htm`), not the no-quest page.
#[test]
fn adler_sends_the_finished_home() {
    let (mut world, mut rx) = ti_world(50);
    let adler = npc_here(&mut world, 32510);
    super::talking_island_tests::complete(&mut world, Q128);
    drain(&mut rx);
    talk(&mut world, adler, Q128);
    assert_eq!(
        any_html(&mut rx),
        dist_page(&format!("data/scripts/quests/{Q128}/32510-00.htm"), adler)
    );
}

#[test]
fn a_hidden_npc_is_shown_to_a_gm_alone() {
    let (mut world, mut rx) = hardy(50);
    const GM: i32 = 7_903;
    let mut gm_rx = ingame_player(&mut world, 2, GM, SPOT.0, SPOT.1, SPOT.2);
    world
        .objects
        .get_component_mut::<Player>(&GM)
        .unwrap()
        .access_level = 100;
    let bloom = npc_here(&mut world, 18616);
    let described = |rx: &mut Rx| {
        drain(rx)
            .iter()
            .any(|p| p[0] == 0x0C && p[1..5] == bloom.to_le_bytes())
    };
    drain(&mut rx);
    drain(&mut gm_rx);
    game_loop::npc::introduce_npc(&mut world, bloom);
    assert!(!described(&mut rx), "hidden from a player");
    assert!(described(&mut gm_rx), "but not from a GM");
    step(&mut world, PLAYER, (SPOT.0 + 20_000, SPOT.1, SPOT.2));
    game_loop::space::visibility::update_region(&mut world, PLAYER);
    world.objects.remove_component::<HiddenNpc>(&bloom);
    game_loop::npc::introduce_npc(&mut world, bloom);
    assert!(!described(&mut rx), "far away");
    step(&mut world, PLAYER, SPOT);
    game_loop::npc::introduce_npc(&mut world, bloom);
    assert!(described(&mut rx));
}

#[test]
fn the_devils_isle() {
    const SCRIPT: &str = "PailakaDevilsLegacy";
    const ENTRANCE: (i32, i32, i32) = (76427, -219_045, 0);
    let (mut world, mut rx) = hardy(64);
    let survivor = npc_here(&mut world, 32498);
    assert_eq!(go_in(&mut world, survivor, SCRIPT, "enter"), 0, "no quest");
    give_quest(&mut world, PLAYER, Q129, "1");
    let id = go_in(&mut world, survivor, SCRIPT, "enter");
    assert_eq!(world.instances.get(id).unwrap().template_id, 44);
    assert_eq!(quest_cond(&world, PLAYER, Q129), Some(2));

    // A chest.
    let chest = alive(&world, id, 32495)[0];
    strike(&mut world, chest, 1.0);
    assert_eq!(floor(&mut world, id).len(), 1);
    pass(&mut world, 4);
    assert!(!alive(&world, id, 32495).contains(&chest));

    // A keg: what stands by loses 500 to 700, and the kill is the player's.
    let keg = alive(&world, id, 18622)[0];
    let (x, y, z) = pos_of(&world, keg).unwrap();
    let kams = alive(&world, id, 18629)[0];
    let lematan = alive(&world, id, 18633)[0];
    set_position(&mut world, kams, (x + 100, y, z));
    set_position(&mut world, lematan, (x - 100, y, z));
    game_loop::space::visibility::update_npc_region(&mut world, kams);
    game_loop::space::visibility::update_npc_region(&mut world, lematan);
    world
        .objects
        .get_component_mut::<Vitals>(&kams)
        .unwrap()
        .cur_hp = 400.0;
    give_item(&mut world, PLAYER, 990_001, 13042, 1);
    let full = world
        .objects
        .get_component::<Vitals>(&lematan)
        .unwrap()
        .cur_hp;
    strike(&mut world, keg, 0.9);
    let left = world
        .objects
        .get_component::<Vitals>(&lematan)
        .unwrap()
        .cur_hp;
    assert!((500.0..=700.0).contains(&(full - left)), "{full} {left}");
    assert!(is_dead(&world, kams));
    assert_eq!(item_count(&world, PLAYER, 13046), 1, "F245: the scroll");
    pass(&mut world, 3);
    assert!(!alive(&world, id, 18622).contains(&keg));

    // Lematan, half beaten, makes for his ship; F245: and boards it.
    set_position(&mut world, lematan, (88108, -209_252, -3744));
    game_loop::space::visibility::update_npc_region(&mut world, lematan);
    strike(&mut world, lematan, 0.45);
    assert!(alive(&world, id, 18634).is_empty());
    pass(&mut world, 30);
    assert!(near(&world, lematan, (85000, -208_699, 0), 300.0));
    let crew = alive(&world, id, 18634);
    assert_eq!(crew.len(), 8);
    let fed = (0..20).any(|_| {
        pass(&mut world, 1);
        crew.iter().all(|c| {
            world
                .objects
                .has_component::<model::components::combat::Casting>(c)
        })
    });
    assert!(fed, "they feed him");
    let hp = |world: &World| {
        world
            .objects
            .get_component::<Vitals>(&lematan)
            .unwrap()
            .cur_hp
    };
    let before = hp(&world);
    pass(&mut world, 20);
    assert!(hp(&world) > before);

    // Into the sea, and back; F245: with Lematan dead as well.
    let cond_before = quest_cond(&world, PLAYER, Q129);
    assert_eq!(cond_before, Some(2));
    give_quest(&mut world, PLAYER, Q129, "3");
    npc_do_die(&mut world, lematan, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q129), Some(4));
    assert!(alive(&world, id, 18634).is_empty());
    let adventurer = alive(&world, id, 32511)[0];
    let sea = world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.id == 20109)
        .unwrap()
        .territory
        .bounds();
    let z = -3735;
    let spot = (0..400)
        .map(|i| {
            let (w, h) = (sea.1 - sea.0, sea.3 - sea.2);
            (sea.0 + w * (i % 20) / 20, sea.2 + h * (i / 20) / 20, z)
        })
        .find(|&(x, y, z)| {
            world
                .data
                .zone_data
                .zones_at(x, y, z)
                .any(|z| z.id == 20109)
        })
        .unwrap();
    pass(&mut world, 20);
    step(&mut world, PLAYER, spot);
    pass(&mut world, 2);
    assert!(near(&world, PLAYER, ENTRANCE, 10.0));

    // Paid on the ship.
    let deck = pos_of(&world, adventurer).unwrap();
    game_loop::death::handle_appearing(&mut world, 1);
    step(&mut world, PLAYER, deck);
    drain(&mut rx);
    talk(&mut world, adventurer, Q129);
    assert_eq!(item_count(&world, PLAYER, 13295), 1);
}

#[test]
fn the_altar_of_the_ketra() {
    const SCRIPT: &str = "PailakaInjuredDragon";
    let (mut world, mut rx) = hardy(80);
    let shaman = npc_here(&mut world, 32499);
    give_quest(&mut world, PLAYER, Q144, "1");
    assert_eq!(go_in(&mut world, shaman, SCRIPT, "enterInstance"), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q144), Some(1), "F245: refused");
    set_level(&mut world, PLAYER, 75);
    let id = go_in(&mut world, shaman, SCRIPT, "enterInstance");
    assert_eq!(world.instances.get(id).unwrap().template_id, 45);
    assert_eq!(quest_cond(&world, PLAYER, Q144), Some(2));

    // Each room turns back whoever would pass its living guards.
    let way = |world: &World, name: &str| {
        let data = &world.data.zone_data;
        let zone = data.zones.iter().find(|z| z.name == name).unwrap();
        let (x1, x2, y1, y2) = zone.territory.bounds();
        let z = (zone.territory.min_z + zone.territory.max_z) / 2;
        let spot = (0..900)
            .map(|i| {
                (
                    x1 + (x2 - x1) * (i % 30) / 30,
                    y1 + (y2 - y1) * (i / 30) / 30,
                    z,
                )
            })
            .find(|&(x, y, z)| {
                let at: Vec<_> = data
                    .zones_at(x, y, z)
                    .filter(|z| z.teleport.is_some())
                    .collect();
                at.len() == 1 && at[0].name == name
            });
        (spot.unwrap(), zone.teleport.unwrap().to)
    };
    let (spot, back) = way(&world, "23_16_pailaka_telezone_01");
    step(&mut world, PLAYER, spot);
    assert!(near(&world, PLAYER, back, 10.0));
    game_loop::death::handle_appearing(&mut world, 1);

    // Wizards out of sight until they see somebody.
    let wizard = alive(&world, id, 18640)[0];
    let hidden = |world: &World| world.objects.has_component::<HiddenNpc>(&wizard);
    assert!(hidden(&world));

    let room = |world: &World, name: &str| -> Vec<i32> {
        let groups = &world.data.instance_templates.get(45).unwrap().groups;
        let inst = world.instances.get(id).unwrap();
        inst.npcs
            .iter()
            .copied()
            .filter(|o| {
                world
                    .objects
                    .get_component::<model::components::space::InstanceSpawn>(o)
                    .is_some_and(|s| groups[s.group_idx].name == name)
            })
            .collect()
    };
    let upgrades = |world: &World| [13056, 13057].map(|i| item_count(world, PLAYER, i));
    let traps = alive(&world, id, 18663).len();
    assert_eq!(traps, 10);
    for (n, want) in [
        (1, [1, 0]),
        (2, [1, 0]),
        (3, [1, 0]),
        (8, [1, 1]),
        (7, [1, 1]),
    ] {
        let guards = room(&world, &format!("pailaka_2316_{n}m1"));
        assert!(guards.len() >= 5);
        for guard in guards {
            assert_eq!(alive(&world, id, 18663).len(), traps - rooms_done(n));
            npc_do_die(&mut world, guard, PLAYER);
        }
        pass(&mut world, 3);
        assert_eq!(upgrades(&world), want, "room {n}");
    }
    assert_eq!(alive(&world, id, 18663).len(), 5);
    step(&mut world, PLAYER, spot);
    assert!(near(&world, PLAYER, spot, 0.0), "the way is open");
    let at = pos_of(&world, wizard).unwrap();
    step(&mut world, PLAYER, (at.0 - 100, at.1, at.2));
    pass(&mut world, 4);
    assert!(!hidden(&world));
    let (shut, back) = way(&world, "23_16_pailaka_telezone_04");
    step(&mut world, PLAYER, shut);
    assert!(near(&world, PLAYER, back, 10.0), "this one is not");
    game_loop::death::handle_appearing(&mut world, 1);

    // Latana's waking, and the fight.
    give_quest(&mut world, PLAYER, Q144, "3");
    let latana = alive(&world, id, 18660)[0];
    let at = pos_of(&world, latana).unwrap();
    step(&mut world, PLAYER, (at.0 + 150, at.1, at.2));
    drain(&mut rx);
    let mut shots = 0;
    for _ in 0..32 {
        pass(&mut world, 1);
        shots += drain(&mut rx)
            .iter()
            .filter(|p| p[0] == SPECIAL_CAMERA)
            .count();
    }
    assert_eq!(shots, 8);
    assert_eq!(alive(&world, id, 18605).len(), 1);
    pass(&mut world, 10);
    assert!(alive(&world, id, 18603).is_empty(), "F245: the camera goes");
    let mut flames = 0;
    for _ in 0..120 {
        let at = pos_of(&world, latana).unwrap();
        set_position(&mut world, PLAYER, (at.0 + 600, at.1, at.2));
        pass(&mut world, 1);
        flames = flames.max(alive(&world, id, 18661).len());
    }
    assert_eq!(flames, 1, "F245: one at a time");
    assert!(alive(&world, id, 18605).is_empty());
    strike(&mut world, latana, 0.25);
    npc_do_die(&mut world, latana, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q144), Some(4));
    let supporter = alive(&world, id, 32512)[0];
    drain(&mut rx);
    pass(&mut world, 8);
    let shots = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == SPECIAL_CAMERA)
        .count();
    assert_eq!(shots, 2);
    pass(&mut world, 12);
    assert!(alive(&world, id, 18604).is_empty());
    let at = pos_of(&world, supporter).unwrap();
    step(&mut world, PLAYER, at);
    event(&mut world, supporter, Q144, "32512-03.html");
    assert_eq!(item_count(&world, PLAYER, 13296), 1);
}

/// How many rooms were cleared before this one, in the order above.
fn rooms_done(room: i32) -> usize {
    [1, 2, 3, 8, 7].iter().position(|&r| r == room).unwrap()
}

#[test]
fn latana_again_for_one_who_killed_her() {
    let (mut world, _rx) = hardy(75);
    let shaman = npc_here(&mut world, 32499);
    give_quest(&mut world, PLAYER, Q144, "4");
    let id = go_in(
        &mut world,
        shaman,
        "PailakaInjuredDragon",
        "reEnterInstance",
    );
    assert_ne!(id, 0);
    assert_eq!(quest_cond(&world, PLAYER, Q144), Some(4));
    let latana = alive(&world, id, 18660)[0];
    let at = pos_of(&world, latana).unwrap();
    step(&mut world, PLAYER, (at.0 + 150, at.1, at.2));
    pass(&mut world, 4);
    assert!(alive(&world, id, 18660).is_empty());
    assert_eq!(alive(&world, id, 32512).len(), 1);
}

/// A party of two of the clan that holds Gludio, before its warden.
pub(super) fn lords() -> (World, Rx, i32) {
    let (mut world, rx) = hardy(95);
    let _mate = ingame_player(&mut world, 2, MATE, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, MATE, 95);
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&MATE, flags);
    super::packet_gap_tests::with_clan(&mut world, 77, &[PLAYER, MATE]);
    for member in [PLAYER, MATE] {
        world
            .objects
            .get_component_mut::<Player>(&member)
            .unwrap()
            .clan_id = 77;
        give_quest(&mut world, member, Q727, "1");
    }
    let warden = npc_here(&mut world, 36403);
    (world, rx, warden)
}

const RUNE: &str = "PailakaRuneCastle";

fn down(world: &mut World, rx: &mut Rx, warden: i32) -> (i32, String) {
    drain(rx);
    talk(world, warden, RUNE);
    let page = any_html(rx);
    for client in [1, 2] {
        game_loop::death::handle_appearing(world, client);
    }
    (instance_of(world, PLAYER), page)
}

fn monsters(world: &World, id: i32) -> Vec<i32> {
    (25659..=25664).flat_map(|m| alive(world, id, m)).collect()
}

#[test]
fn the_pailaka_under_the_castle() {
    let (mut world, mut rx, warden) = lords();
    assert_eq!(down(&mut world, &mut rx, warden).0, 0, "no party");
    make_party(&mut world, &[PLAYER, MATE], LootRule::FindersKeepers);
    let (id, page) = down(&mut world, &mut rx, warden);
    assert_eq!(id, 0);
    assert!(page.contains("does not possess"), "{page}");
    world.clans.get_mut(&77).unwrap().castle_id = 1;
    let (id, page) = down(&mut world, &mut rx, warden);
    assert_ne!(id, 0, "{page}");
    assert_eq!(instance_of(&world, MATE), id);
    assert_eq!(world.instances.get(id).unwrap().template_id, 80);

    let victim = alive(&world, id, 36562)[0];
    first_talk(&mut world, victim);
    pass(&mut world, 118);
    assert!(monsters(&world, id).is_empty());
    pass(&mut world, 4);
    // F245: whoever led the party in may leave.
    instances::exit(&mut world, PLAYER);
    let victims: Vec<i32> = (36562..=36565).flat_map(|v| alive(&world, id, v)).collect();
    let hp = |world: &World| -> f64 {
        victims
            .iter()
            .filter_map(|v| world.objects.get_component::<Vitals>(v))
            .map(|v| v.cur_hp)
            .sum()
    };
    let before = hp(&world);
    let mut lowest = before;
    for _ in 0..40 {
        pass(&mut world, 1);
        lowest = lowest.min(hp(&world));
    }
    assert!(lowest < before - 200.0, "the victims are set upon");
    for (wave, many) in [(1, 10), (2, 10), (3, 11)] {
        let now = monsters(&world, id);
        // The victims may have killed some by now.
        assert!(
            now.len() <= many && now.len() >= many - 4,
            "wave {wave}: {}",
            now.len()
        );
        assert_eq!(world.instances.status(id), wave - 1);
        for monster in now {
            npc_do_die(&mut world, monster, MATE);
        }
        pass(&mut world, 28);
        assert_eq!(world.instances.status(id), wave);
    }
    assert_eq!(quest_cond(&world, MATE, Q727), Some(2));
    assert_eq!(
        quest_cond(&world, PLAYER, Q727),
        Some(1),
        "he was not there"
    );

    // The castle's day is over.
    instances::destroy(&mut world, id);
    game_loop::death::handle_appearing(&mut world, 2);
    let (id, page) = down(&mut world, &mut rx, warden);
    assert_eq!(id, 0);
    assert!(page.contains("currently closed"), "{page}");
}

#[test]
fn a_wave_unbeaten_for_eight_minutes() {
    let (mut world, mut rx, warden) = lords();
    make_party(&mut world, &[PLAYER, MATE], LootRule::FindersKeepers);
    world.clans.get_mut(&77).unwrap().castle_id = 1;
    let (id, _) = down(&mut world, &mut rx, warden);
    // One victim is sure to outlive the fight, to show the way out.
    let victim = alive(&world, id, 36562)[0];
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&victim, flags);
    pass(&mut world, 122);
    for _ in 0..2 {
        // Out of everyone's way, so that nobody kills them.
        for monster in monsters(&world, id) {
            let flags = AdminFlags {
                invul: true,
                ..Default::default()
            };
            world.objects.add_components(&monster, flags);
        }
        pass(&mut world, 482);
    }
    let now = monsters(&world, id).len();
    assert!((25..=31).contains(&now), "all three at once: {now}");
    assert_eq!(world.instances.status(id), 2);
    pass(&mut world, 490);
    assert_eq!(world.instances.status(id), 2, "F245: nothing is won so");
    assert_eq!(quest_cond(&world, PLAYER, Q727), Some(1));
    for monster in monsters(&world, id) {
        world.objects.remove_component::<AdminFlags>(&monster);
        npc_do_die(&mut world, monster, PLAYER);
    }
    pass(&mut world, 7);
    assert_eq!(quest_cond(&world, PLAYER, Q727), Some(2));
    let at = pos_of(&world, victim).unwrap();
    step(&mut world, PLAYER, at);
    drain(&mut rx);
    first_talk(&mut world, victim);
    assert!(any_html(&mut rx).contains("exit"));
    event(&mut world, victim, RUNE, "exit");
    assert_eq!(instance_of(&world, PLAYER), 0);
}

#[test]
fn a_teleport_zone_of_the_open_world() {
    let (mut world, _rx) = hardy(75);
    let data = &world.data.zone_data;
    let zone = data
        .zones
        .iter()
        .find(|z| z.teleport.is_some_and(|t| t.template_id == 0))
        .unwrap();
    let to = zone.teleport.unwrap().to;
    let (x1, x2, y1, y2) = zone.territory.bounds();
    let z = (zone.territory.min_z + zone.territory.max_z) / 2;
    let name = zone.name.clone();
    let spot = (0..900)
        .map(|i| {
            (
                x1 + (x2 - x1) * (i % 30) / 30,
                y1 + (y2 - y1) * (i / 30) / 30,
                z,
            )
        })
        .find(|&(x, y, z)| data.zones_at(x, y, z).any(|z| z.name == name))
        .unwrap();
    step(&mut world, PLAYER, spot);
    assert!(near(&world, PLAYER, to, 10.0));
    // One that names an instance does nothing out here.
    game_loop::death::handle_appearing(&mut world, 1);
    let spot = (129_500, -50_000, -2000);
    assert!(
        world
            .data
            .zone_data
            .zones_at(spot.0, spot.1, spot.2)
            .any(|z| z.teleport.is_some_and(|t| t.template_id != 0)),
        "an instance's teleport zone covers the spot"
    );
    step(&mut world, PLAYER, spot);
    assert!(near(&world, PLAYER, spot, 0.0));
}
