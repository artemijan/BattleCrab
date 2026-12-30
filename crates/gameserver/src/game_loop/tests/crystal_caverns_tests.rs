//! The Crystal Caverns (163–165), their portal, and the Altar of Shilen (194).
//! F248.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::{alive, strike};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::scripts::ai::areas::parnassus::crystal_caverns::{
    CORAL_GARDEN, EMERALD_SQUARE, STEAM_CORRIDOR, open_cavern,
};
use data::model::components::player::AdminFlags;
use data::model::components::space::Movement;
use data::model::components::stats::Vitals;

const PORTAL: &str = "EntrancePortalToCrystalCaverns";
const ALTAR: &str = "AltarOfShilen";
pub(super) const MATE: i32 = 7_901;

type Rx = UnboundedReceiver<bytes::Bytes>;

/// Seven whom nothing can hurt, led by the first.
pub(super) fn seven(level: i32) -> (World, Vec<Rx>) {
    let (mut world, rx) = ti_world(level);
    world.cfg.general.instance_finish_time_min = 5;
    world.cfg.character.maximum_player_level = 110;
    let mut all = vec![rx];
    let mut ids = vec![PLAYER];
    for n in 0..6 {
        let id = MATE + n;
        all.push(ingame_player(
            &mut world,
            2 + n as u32,
            id,
            SPOT.0,
            SPOT.1,
            SPOT.2,
        ));
        set_level(&mut world, id, level);
        ids.push(id);
    }
    for player in &ids {
        let flags = AdminFlags {
            undying: true,
            ..Default::default()
        };
        world.objects.add_components(player, flags);
    }
    make_party(&mut world, &ids, LootRule::FindersKeepers);
    (world, all)
}

/// `n` seconds with the sweeps the server runs: sight and routes.
pub(super) fn pass(world: &mut World, seconds: u64) {
    for _ in 0..seconds {
        advance_world(world, 10);
        game_loop::npc::walkers::walker_tick(world);
        quests::dispatch::handle_creature_see_sweep(world);
    }
}

pub(super) fn arrive(world: &mut World) -> i32 {
    for client in 1..=7 {
        game_loop::death::handle_appearing(world, client);
    }
    instance_of(world, PLAYER)
}

/// On to the Monday half-day when `cavern` is open, and in.
pub(super) fn enter(world: &mut World, cavern: i32) -> i32 {
    let portal = npc_here(world, 33522);
    let monday = 1_797_811_200_000;
    let when = (0..14)
        .map(|half| monday + half * 43_200_000)
        .find(|&t| open_cavern(t) == cavern);
    world.forced_now_millis = when;
    event(world, portal, PORTAL, "enterInstance");
    let id = arrive(world);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(cavern));
    id
}

pub(super) fn stand(world: &mut World, player: i32, at: (i32, i32, i32)) {
    set_position(world, player, at);
    world.set_player_region(player, data::model::region::region_of(at.0, at.1, at.2));
}

pub(super) fn step_to(world: &mut World, npc: i32) {
    let at = pos_of(world, npc).unwrap();
    stand(world, PLAYER, at);
}

/// A parameter of the NPC's spawn line.
fn param(world: &World, npc: i32, name: &str) -> Option<String> {
    let at = world
        .objects
        .get_component::<data::model::components::space::InstanceSpawn>(&npc)?;
    let template = world.instances.get(instance_of(world, npc))?.template_id;
    let template = world.data.instance_templates.get(template)?;
    let line = &template.groups[at.group_idx].npcs[at.npc_idx];
    line.parameters.get(name).cloned()
}

pub(super) fn targetable(world: &World, npc: i32) -> bool {
    game_loop::combat::target::is_targetable(world, npc)
}

fn minutes_left(world: &World, id: i32) -> u64 {
    let end = world.instances.get(id).unwrap().end_tick.unwrap();
    end.saturating_sub(world.tick) / 600
}

#[test]
fn which_cavern_is_open() {
    // The 19th of December 2026 is a Saturday.
    let day = 86_400_000;
    let saturday = 1_797_638_400_000;
    let at = |days: i64, hour: i64| open_cavern(saturday + days * day + hour * 3_600_000);
    assert_eq!([at(0, 0), at(0, 17), at(0, 18)], [164, 164, 165]);
    assert_eq!([at(1, 5), at(1, 23)], [163, 164]);
    assert_eq!([at(2, 5), at(2, 23)], [163, 164]);
    assert_eq!([at(3, 5), at(3, 23)], [165, 163]);
    assert_eq!([at(4, 5), at(4, 23)], [164, 165]);
    assert_eq!([at(5, 5), at(5, 23)], [163, 164]);
    assert_eq!([at(6, 5), at(6, 23)], [165, 163]);
}

#[test]
fn the_portal_shows_the_open_cavern() {
    // A Saturday, before six in the evening and after (`which_cavern_is_open`).
    let saturday = 1_797_638_400_000;
    let evening = saturday + 18 * 3_600_000;
    let (steam, coral) = (24_230_016, 24_230_018);
    let (mut world, mut all) = seven(99);
    world.forced_now_millis = Some(saturday);
    let portal = npc_here(&mut world, 33522);
    for (now, lit, dark) in [(saturday, steam, coral), (evening, coral, steam)] {
        world.forced_now_millis = Some(now);
        drain(&mut all[0]);
        first_talk(&mut world, portal);
        assert!(any_html(&mut all[0]).contains("At this time, you can go into"));
        drain(&mut all[1]);
        pass(&mut world, 11);
        let seen = drain(&mut all[1]);
        let shines = |trigger| {
            let on = network::enter_world::event_trigger(trigger, true);
            seen.iter().any(|p| p[..] == on[..])
        };
        assert!(shines(lit), "F248: for all who stand by");
        assert!(!shines(dark), "the shut cavern's light stays off");
    }
}

#[test]
fn the_coral_garden() {
    let (mut world, mut all) = seven(99);
    let id = enter(&mut world, CORAL_GARDEN);
    let [first, second] = [19013, 19014].map(|g| alive(&world, id, g)[0]);
    let home = pos_of(&world, first).unwrap();

    // Left behind, twice: home again both times.
    for _ in 0..2 {
        step_to(&mut world, first);
        drain(&mut all[0]);
        first_talk(&mut world, first);
        let info = game_loop::space::visibility::npc_info_bytes(&world, first).unwrap();
        for string in [10307006i32, 10307005] {
            let bytes = string.to_le_bytes();
            assert!(info.windows(4).any(|w| w == bytes), "{string}");
        }
        pass(&mut world, 3);
        let now = pos_of(&world, first).unwrap();
        assert_ne!(now, home, "on its way");
        stand(&mut world, PLAYER, (now.0 + 1500, now.1, now.2));
        pass(&mut world, 8);
        // Teleported home: teleToLocation's z + 5.
        assert_eq!(
            pos_of(&world, first),
            Some((home.0, home.1, home.2 + 5)),
            "F248"
        );
        assert!(!world.objects.has_component::<Movement>(&first));
    }

    for golem in [first, second] {
        step_to(&mut world, golem);
        first_talk(&mut world, golem);
        let mut seconds = 0;
        while world.objects.contains_id(&golem) {
            step_to(&mut world, golem);
            pass(&mut world, 1);
            seconds += 1;
            assert!(seconds < 600);
        }
    }
    assert!(door_open(&world, id, 24240026));
    let boss: Vec<i32> = [25799, 26116, 26115, 26114]
        .iter()
        .flat_map(|&b| alive(&world, id, b))
        .collect();
    assert_eq!(boss.len(), 1);
    step_to(&mut world, boss[0]);
    strike(&mut world, boss[0], 0.9);
    assert!(!door_open(&world, id, 24240026));
    npc_do_die(&mut world, boss[0], PLAYER);
    assert!(minutes_left(&world, id) <= 5);
}

#[test]
fn the_emerald_square() {
    let (mut world, _all) = seven(99);
    let id = enter(&mut world, EMERALD_SQUARE);
    let base = |world: &World, c: i32| param(world, c, "base_id").unwrap();
    let cannon = |world: &World, n: i32| {
        alive(world, id, 19008)
            .into_iter()
            .find(|&c| base(world, c) == n.to_string())
            .unwrap()
    };
    assert_eq!(alive(&world, id, 19008).len(), 9);
    for n in 1..=9 {
        assert_eq!(targetable(&world, cannon(&world, n)), n == 1, "{n}");
    }

    // Mends itself.
    pass(&mut world, 1);
    let second = cannon(&world, 2);
    world
        .objects
        .get_component_mut::<Vitals>(&second)
        .unwrap()
        .cur_hp = 300_000.0;
    pass(&mut world, 30);
    let mended = world
        .objects
        .get_component::<Vitals>(&second)
        .unwrap()
        .cur_hp;
    assert!((313_000.0..325_000.0).contains(&mended), "{mended}");

    // Help comes by the minute: the second cannon's at two, three and four.
    let mut helpers = alive(&world, id, 23011);
    for wave in 1..=3 {
        pass(&mut world, if wave == 1 { 91 } else { 60 });
        let now = alive(&world, id, 23011);
        assert!(now.iter().any(|g| !helpers.contains(g)), "{wave}");
        helpers.extend(now);
    }

    // Shoots at who comes by, with a jet that goes as it ends.
    let first = cannon(&world, 1);
    step_to(&mut world, first);
    let mut shots = 0;
    for _ in 0..60 {
        pass(&mut world, 1);
        shots += alive(&world, id, 19009).len();
    }
    assert!(shots > 0);

    // A fragment sets it off, a minute after.
    step_to(&mut world, first);
    let fragment = 880_001;
    give_item(&mut world, PLAYER, fragment, 17606, 1);
    world
        .objects
        .add_components(&PLAYER, model::components::combat::TargetRef(Some(first)));
    // The jets stun: again, until it is used.
    let mut tries = 0;
    while game_loop::inventory::item_id_of(&world, PLAYER, fragment).is_some() {
        game_loop::items::handle_use_item(&mut world, 1, &use_item_body(fragment));
        pass(&mut world, 1);
        tries += 1;
        assert!(tries < 300);
    }
    pass(&mut world, 5);
    assert!(!is_dead(&world, first));
    pass(&mut world, 60);
    assert!(!alive(&world, id, 19008).contains(&first), "F248");
    assert!(targetable(&world, second));

    for n in 2..=9 {
        let c = cannon(&world, n);
        assert!(targetable(&world, c), "{n}");
        assert!(!door_open(&world, id, 24220006));
        npc_do_die(&mut world, c, PLAYER);
    }
    assert!(door_open(&world, id, 24220005) && door_open(&world, id, 24220006));
    let bosses: Vec<i32> = [25796, 26107, 26106, 26105]
        .iter()
        .flat_map(|&b| alive(&world, id, b))
        .collect();
    assert_eq!(bosses.len(), 2);
    step_to(&mut world, bosses[0]);
    strike(&mut world, bosses[0], 0.9);
    assert!(!door_open(&world, id, 24220006));
    npc_do_die(&mut world, bosses[0], PLAYER);
    assert!(minutes_left(&world, id) > 20);
    let now = world.now_millis();
    assert!(
        game_loop::space::instances::instance_time(&mut world, MATE, EMERALD_SQUARE)
            .is_some_and(|t| t > now)
    );
    npc_do_die(&mut world, bosses[1], PLAYER);
    assert!(minutes_left(&world, id) <= 5);
}

/// The middle of each portal, and where it leads.
const PORTALS: [((i32, i32, i32), (i32, i32)); 6] = [
    ((147_168, 218_208, -12100), (147_444, 218_208)),
    ((149_856, 218_208, -12100), (150_143, 218_205)),
    ((152_550, 218_208, -12100), (145_610, 220_065)),
    ((148_030, 220_064, -12100), (148_309, 220_064)),
    ((150_720, 220_064, -12100), (149_761, 215_582)),
    ((152_220, 215_586, -12100), (153_400, 215_138)),
];

#[test]
fn the_steam_corridor() {
    let (mut world, _all) = seven(99);
    let id = enter(&mut world, STEAM_CORRIDOR);
    const ROOMS: [usize; 6] = [3, 6, 9, 12, 15, 18];
    let of_room = |world: &World, ids: &[i32], room: usize| -> Vec<i32> {
        ids.iter()
            .flat_map(|&n| alive(world, id, n))
            .filter(|&n| param(world, n, "Terri_ID") == Some(room.to_string()))
            .collect()
    };
    let hidden = |world: &World, npc: i32| {
        world
            .objects
            .has_component::<data::model::components::space::HiddenNpc>(&npc)
    };
    let step_in = |world: &mut World, (x, y, z): (i32, i32, i32)| {
        stand(world, PLAYER, (x, y, z));
        game_loop::space::zones::revalidate_zone(world, PLAYER, true);
        game_loop::death::handle_appearing(world, 1);
        let p = pos_of(world, PLAYER).unwrap();
        (p.0, p.1)
    };
    for (row, room) in ROOMS.into_iter().enumerate() {
        let (middle, out) = PORTALS[row];
        assert_eq!(
            step_in(&mut world, middle),
            (middle.0, middle.1),
            "F248: portal {} is shut",
            row + 1
        );
        let crowd = of_room(&world, &[23014, 23015, 23016], room);
        assert!(
            crowd
                .iter()
                .all(|&n| hidden(&world, n) && !targetable(&world, n))
        );
        let detector = of_room(&world, &[19075], room)[0];
        step_to(&mut world, detector);
        pass(&mut world, 3);
        assert!(!world.objects.contains_id(&detector));
        assert!(
            crowd
                .iter()
                .all(|&n| !hidden(&world, n) && targetable(&world, n))
        );
        for &npc in &crowd[1..] {
            npc_do_die(&mut world, npc, PLAYER);
        }
        assert_eq!(step_in(&mut world, middle), (middle.0, middle.1));
        npc_do_die(&mut world, crowd[0], PLAYER);
        step_in(&mut world, (middle.0 - 1000, middle.1, middle.2));
        let at = step_in(&mut world, middle);
        let off = f64::from(at.0 - out.0).hypot(f64::from(at.1 - out.1));
        assert!(off < 60.0, "{at:?} {out:?}");
    }
    let kechi: Vec<i32> = [25797, 26113, 26112, 26111]
        .iter()
        .flat_map(|&b| alive(&world, id, b))
        .collect();
    assert_eq!(kechi.len(), 1);
    npc_do_die(&mut world, kechi[0], PLAYER);
    assert!(minutes_left(&world, id) <= 5);
}

#[test]
fn fire_and_traps() {
    let (mut world, _all) = seven(99);
    let id = enter(&mut world, STEAM_CORRIDOR);
    let fire = alive(&world, id, 19161)
        .into_iter()
        .find(|&f| param(&world, f, "Limit_Time").as_deref() == Some("30"))
        .unwrap();
    step_to(&mut world, fire);
    pass(&mut world, 85);
    for monster in [23013, 23014, 19011, 19012] {
        for npc in alive(&world, id, monster) {
            npc_do_die(&mut world, npc, MATE);
        }
    }
    world.objects.remove_component::<AdminFlags>(&PLAYER);
    let whole = world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .max_hp;
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = f64::from(whole);
    let mut burnt = false;
    for _ in 0..40 {
        pass(&mut world, 1);
        burnt |= is_dead(&world, PLAYER) || health(&world, PLAYER) < 0.95;
    }
    assert!(burnt, "a minute and a half, and the room burns");

    let at = pos_of(&world, MATE).unwrap();
    let trap =
        game_loop::space::instances::spawn_npc(&mut world, id, 19011, at.0, at.1, at.2, 0).unwrap();
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&trap)
        .unwrap()
        .vars
        .insert("TIMER_VAL".into(), 4);
    strike(&mut world, trap, 1.0);
    let casting = |world: &World| {
        world
            .objects
            .has_component::<model::components::combat::Casting>(&trap)
    };
    pass(&mut world, 3);
    assert!(!casting(&world));
    advance_ticks(&mut world, 12);
    assert!(casting(&world), "four seconds, and it goes off");
}

fn near(world: &World, at: (i32, i32, i32)) -> bool {
    let p = pos_of(world, PLAYER).unwrap();
    f64::from(p.0 - at.0).hypot(f64::from(p.1 - at.1)) < 60.0 && (p.2 - at.2).abs() < 200
}

/// Up to the first door, and through `floor` altars.
fn altar_run() -> (World, Vec<Rx>, i32) {
    let (mut world, all) = seven(103);
    let georgio = npc_here(&mut world, 33515);
    event(&mut world, georgio, ALTAR, "enterInstance");
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(194));
    (world, all, id)
}

/// The captain by the way `z`, asked to open.
fn ask_captain(world: &mut World, id: i32, z: i32) {
    let captain = alive(world, id, 34331)
        .into_iter()
        .find(|&c| (pos_of(world, c).unwrap().2 - z).abs() < 300)
        .unwrap();
    step_to(world, captain);
    first_talk(world, captain);
    event(world, captain, ALTAR, "open_door");
}

#[test]
fn the_altar_of_shilen() {
    let (mut world, mut all, id) = altar_run();
    let status = |world: &World| world.instances.get(id).unwrap().status;
    let invul = |world: &World, n: i32| game_loop::combat::damage_message::is_invul(world, n);

    for (floor, officer, guardian, altar, event_name, up, z) in [
        (
            0,
            23131,
            25857,
            19121,
            "teleport1",
            (179_357, 13664, -9828),
            -7392,
        ),
        (
            1,
            23138,
            25858,
            19122,
            "teleport2",
            (179_354, 12922, -12776),
            -9824,
        ),
    ] {
        let door = 25180001 + floor;
        assert!(!door_open(&world, id, door));
        ask_captain(&mut world, id, z);
        assert!(door_open(&world, id, door));
        assert_eq!(status(&world), 2 + 2 * floor);

        // An offering every three minutes.
        let offerings = |world: &World| {
            (0..5)
                .filter(|n| !alive(world, id, 19142 + 5 * floor + n).is_empty())
                .count()
        };
        assert_eq!(offerings(&world), 5);
        pass(&mut world, 182);
        assert_eq!(offerings(&world), 4, "F248");

        let boss = alive(&world, id, guardian)[0];
        for officer in alive(&world, id, officer) {
            assert!(invul(&world, boss));
            npc_do_die(&mut world, officer, PLAYER);
        }
        assert!(!invul(&world, boss));
        npc_do_die(&mut world, boss, PLAYER);
        assert_eq!(status(&world), 3 + 2 * floor);
        pass(&mut world, 200);
        assert_eq!(offerings(&world), 4, "the altar is still");

        let altar = alive(&world, id, altar)[0];
        step_to(&mut world, altar);
        drain(&mut all[0]);
        first_talk(&mut world, altar);
        assert!(any_html(&mut all[0]).contains(event_name));
        event(&mut world, altar, ALTAR, event_name);
        arrive(&mut world);
        assert!(near(&world, up));
        // Once the next door is open, too, and the floor is not filled anew.
        let crowd = alive(&world, id, 23138).len();
        world.instances.get_mut(id).unwrap().status += 1;
        step_to(&mut world, altar);
        first_talk(&mut world, altar);
        event(&mut world, altar, ALTAR, event_name);
        arrive(&mut world);
        assert!(near(&world, up), "F248");
        assert_eq!(alive(&world, id, 23138).len(), crowd);
        world.instances.get_mut(id).unwrap().status -= 1;
    }

    ask_captain(&mut world, id, -12768);
    assert_eq!(status(&world), 6);
    let spot = alive(&world, id, 8561)[0];
    step_to(&mut world, spot);
    pass(&mut world, 12);
    for etina in 23132..=23137 {
        assert_eq!(alive(&world, id, etina).len(), 1, "F248: {etina}");
    }
    // The last one gone, its door stays open.
    let spots = alive(&world, id, 8561);
    step_to(&mut world, spots[1]);
    pass(&mut world, 3);
    let gospels = alive(&world, id, 23132);
    assert_eq!(gospels.len(), 2);
    npc_do_die(&mut world, gospels[0], PLAYER);
    assert!(door_open(&world, id, 25180004));
    pass(&mut world, 6);
    assert!(!door_open(&world, id, 25180004));
    npc_do_die(&mut world, gospels[1], PLAYER);
    pass(&mut world, 6);
    assert!(door_open(&world, id, 25180004));

    let dinford = alive(&world, id, 34332)[0];
    step_to(&mut world, dinford);
    first_talk(&mut world, dinford);
    event(&mut world, dinford, ALTAR, "final_door");
    assert_eq!(status(&world), 7);
    assert!(door_open(&world, id, 25180007));
    let maliss = alive(&world, id, 25855)[0];
    let isadora = alive(&world, id, 25856)[0];
    world
        .objects
        .get_component_mut::<Vitals>(&maliss)
        .unwrap()
        .cur_hp = 100_000.0;
    stand(&mut world, PLAYER, (179_354, 12922, -12776));
    pass(&mut world, 180);
    assert!(health(&world, maliss) < 0.3);
    pass(&mut world, 8);
    assert!(health(&world, maliss) > 0.5);
    npc_do_die(&mut world, maliss, PLAYER);
    npc_do_die(&mut world, isadora, PLAYER);
    pass(&mut world, 2);
    assert_eq!(status(&world), 8);
    assert!(alive(&world, id, 19123).is_empty());
    let last = alive(&world, id, 25876);
    assert_eq!(last.len(), 1, "F248");
    npc_do_die(&mut world, last[0], PLAYER);
    assert!(minutes_left(&world, id) <= 1);
}

#[test]
fn the_offerings_run_out() {
    let (mut world, _all, id) = altar_run();
    ask_captain(&mut world, id, -7392);
    pass(&mut world, 5 * 180 - 5);
    assert!(minutes_left(&world, id) > 10);
    pass(&mut world, 15);
    assert!(minutes_left(&world, id) <= 1);
    pass(&mut world, 61);
    assert_eq!(arrive(&mut world), 0);
}
