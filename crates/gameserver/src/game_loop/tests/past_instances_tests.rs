//! The instances of the past (241, 111, 112) and the Nursery (171), with the
//! quests that open a subclass and a dual class (10385, 10472). F246.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::{alive, give_quest, strike};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::{death::despawn_npc_by_oid, death::npc_do_die};
use crate::game_loop::quests;
use crate::game_loop::space::position::pos_of;
use data::model::components::combat::TargetRef;
use data::model::components::player::AdminFlags;
use data::model::components::space::InMovie;
use data::model::components::stats::Vitals;

const Q195: &str = "Q00195_SevenSignsSecretRitualOfThePriests";
const Q196: &str = "Q00196_SevenSignsSealOfTheEmperor";
const Q10385: &str = "Q10385_RedThreadOfFate";
const Q10472: &str = "Q10472_WindsOfFateEncroachingShadows";

type Rx = UnboundedReceiver<bytes::Bytes>;

/// A player nothing can hurt, in a world whose NPCs look about them.
fn hardy(level: i32) -> (World, Rx) {
    let (mut world, rx) = ti_world(level);
    world.cfg.general.instance_finish_time_min = 5;
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, flags);
    quests::handle_creature_see_sweep(&mut world);
    (world, rx)
}

fn step_to(world: &mut World, npc: i32) {
    let at = pos_of(world, npc).unwrap();
    step(world, PLAYER, at);
}

fn arrive(world: &mut World) -> i32 {
    game_loop::death::handle_appearing(world, 1);
    instance_of(world, PLAYER)
}

fn at(world: &World, spot: (i32, i32, i32)) -> bool {
    let p = pos_of(world, PLAYER).unwrap();
    f64::from(p.0 - spot.0).hypot(f64::from(p.1 - spot.1)) <= 30.0
}

fn movie(world: &mut World) -> Option<i32> {
    let movie = world.objects.get_component::<InMovie>(&PLAYER);
    let id = movie.map(|m| m.movie_id);
    world.objects.remove_component::<InMovie>(&PLAYER);
    id
}

/// The item from the bag, used on `target`, and its cast over.
fn use_on(world: &mut World, item: i32, target: i32) {
    let object = {
        let bag = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
        bag.items()
            .iter()
            .find(|i| i.item_id == item)
            .expect("in the bag")
            .object_id
    };
    world
        .objects
        .add_components(&PLAYER, TargetRef(Some(target)));
    items::handle_use_item(world, 1, &use_item_body(object));
    pass(world, 12);
}

/// A bow, with `target` in the player's eye.
fn bow(world: &mut World, target: i32) {
    world
        .objects
        .add_components(&PLAYER, TargetRef(Some(target)));
    on_packet(
        world,
        1,
        [vec![cop::REQUEST_ACTION_USE], action_use_body(26)].concat(),
    );
}

#[test]
fn the_red_thread_of_fate() {
    let (mut world, mut rx) = hardy(85);
    let raina = npc_here(&mut world, 33491);
    talk(&mut world, raina, Q10385);
    event(&mut world, raina, Q10385, "33491-03.html");
    assert!(quest_cond(&world, PLAYER, Q10385).unwrap_or(0) == 0, "F176");
    set_level_race_class(&mut world, PLAYER, 85, 0, 148);
    talk(&mut world, raina, Q10385);
    event(&mut world, raina, Q10385, "33491-03.html");
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10385),
            item_count(&world, PLAYER, 36072)
        ),
        (Some(1), 1)
    );

    let say = |world: &mut World, npc_id: i32, button: &str| {
        step(world, PLAYER, SPOT);
        let npc = npc_here(world, npc_id);
        talk(world, npc, Q10385);
        event(world, npc, Q10385, button);
        arrive(world);
        despawn_npc_by_oid(world, npc);
    };
    say(&mut world, 30925, "30925-02.html");
    say(&mut world, 33783, "33783-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(3));
    // A bow before Lanya and nobody else.
    let lanya = npc_here(&mut world, 33783);
    bow(&mut world, raina);
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(3));
    bow(&mut world, lanya);
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(4));
    for (npc, button, next) in [
        (33783, "teleportLanya", 5),
        (33784, "teleportLady", 6),
        (31745, "31745-02.html", 6),
        (31745, "31745-06.html", 7),
        (30370, "30370-04.html", 8),
        (31519, "31519-02.html", 9),
        (31328, "31328-02.html", 10),
        (31539, "31539-04.html", 11),
        (31149, "31149-02.html", 12),
        (30166, "30166-03.html", 13),
        (31539, "31539-09.html", 14),
    ] {
        say(&mut world, npc, button);
        assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(next), "{button}");
    }
    for gift in [36067, 36068, 36069, 36070, 36071] {
        assert_eq!(item_count(&world, PLAYER, gift), 1, "{gift}");
    }

    // The five places answer at once, and take their gifts.
    step(&mut world, PLAYER, SPOT);
    for (place, gift, next) in [(33788, 36071, 15), (33787, 36070, 16)] {
        let npc = npc_here(&mut world, place);
        drain(&mut rx);
        first_talk(&mut world, npc);
        assert!(any_html(&mut rx).contains("LEVEL"), "F246: {place}");
        use_on(&mut world, gift, npc);
        assert_eq!(
            (
                quest_cond(&world, PLAYER, Q10385),
                item_count(&world, PLAYER, gift)
            ),
            (Some(next), 0)
        );
        despawn_npc_by_oid(&mut world, npc);
    }
    // Shilen's altar calls the messenger, and again if he is gone.
    let altar_at = (28_800, 11_027, -4232);
    step(&mut world, PLAYER, altar_at);
    let altar =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 33785, 28_850, 11_027, -4232, 0).unwrap();
    use_on(&mut world, 36068, altar);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10385),
            item_count(&world, PLAYER, 36068)
        ),
        (Some(16), 0)
    );
    let messengers = |world: &World| -> Vec<i32> {
        let all = world.npcs_by_id.get(&27492);
        all.into_iter().flatten().copied().collect()
    };
    assert_eq!(messengers(&world).len(), 1);
    first_talk(&mut world, altar);
    assert_eq!(messengers(&world).len(), 1, "one at a time");
    let gone = messengers(&world)[0];
    despawn_npc_by_oid(&mut world, gone);
    step(&mut world, PLAYER, altar_at);
    first_talk(&mut world, altar);
    let messenger = messengers(&world)[0];
    npc_do_die(&mut world, messenger, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(17));
    step(&mut world, PLAYER, SPOT);
    let cave = npc_here(&mut world, 33789);
    use_on(&mut world, 36069, cave);
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(18));
    let tree = npc_here(&mut world, 33786);
    use_on(&mut world, 36067, tree);
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(19));

    // The village before its fall.
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).unwrap().template_id, 241);
    let npc = |world: &World, npc_id: i32| alive(world, id, npc_id)[0];
    let button = |world: &mut World, npc_id: i32, button: &str| {
        let oid = npc(world, npc_id);
        step_to(world, oid);
        talk(world, oid, Q10385);
        event(world, oid, Q10385, button);
    };
    // Past the watchers on the way to Biotin, too early for the knight.
    for watcher in alive(&world, id, 18919) {
        step_to(&mut world, watcher);
        pass(&mut world, 2);
    }
    button(&mut world, 33748, "33748-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(19));
    button(&mut world, 33749, "33749-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(20));
    // Out of the village, and back.
    let edge = (205_000, 13_426, -3720);
    step(&mut world, PLAYER, edge);
    pass(&mut world, 2);
    arrive(&mut world);
    assert!(at(&world, (210_799, 13_426, -3720)));
    button(&mut world, 30031, "30031-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10385), Some(21));
    assert!(alive(&world, id, 33751).is_empty());
    let watcher = npc(&world, 18919);
    step_to(&mut world, watcher);
    pass(&mut world, 2);
    assert_eq!(alive(&world, id, 33751).len(), 1, "F246: the knight comes");

    // Away and in again: the tree lets one back in, and one knight waits.
    game_loop::space::instances::exit(&mut world, PLAYER);
    arrive(&mut world);
    step(&mut world, PLAYER, SPOT);
    first_talk(&mut world, tree);
    let id = arrive(&mut world);
    assert_ne!(id, 0, "F246: the way back in");
    assert_eq!(alive(&world, id, 33751).len(), 1);
    let knight = alive(&world, id, 33751)[0];
    step_to(&mut world, knight);
    drain(&mut rx);
    first_talk(&mut world, knight);
    assert!(any_html(&mut rx).contains("Red Thread"));
    event(&mut world, knight, Q10385, "movieQuest");
    assert_eq!(
        (quest_cond(&world, PLAYER, Q10385), movie(&mut world)),
        (Some(22), Some(75))
    );
    pass(&mut world, 37);
    assert_eq!(arrive(&mut world), 0);

    step(&mut world, PLAYER, SPOT);
    talk(&mut world, raina, Q10385);
    event(&mut world, raina, Q10385, "33491-06.html");
    assert_eq!(item_count(&world, PLAYER, 7562), 40);
    drain(&mut rx);
    talk(&mut world, raina, Q10385);
    assert!(any_html(&mut rx).contains("Raina"));
}

#[test]
fn encroaching_shadows() {
    let (mut world, mut rx) = hardy(85);
    set_level_race_class(&mut world, PLAYER, 85, 6, 188);
    drain(&mut rx);
    quests::notify_login(&mut world, 1, PLAYER);
    let marks = |rx: &mut Rx| {
        let mark = server_packets::tutorial_show_question_mark(10472, 1);
        drain(rx).iter().any(|p| **p == mark[..])
    };
    assert!(marks(&mut rx));
    let script = world.quests.by_name(Q10472).unwrap();
    assert_eq!(script.id(), 10472);

    let say = |world: &mut World, npc_id: i32, buttons: &[&str]| {
        step(world, PLAYER, SPOT);
        let npc = npc_here(world, npc_id);
        for button in buttons {
            world
                .objects
                .add_components(&PLAYER, data::model::components::player::LastFolkNpc(npc));
            talk(world, npc, Q10472);
            event(world, npc, Q10472, button);
        }
        despawn_npc_by_oid(world, npc);
    };
    say(&mut world, 33931, &["33931-05.htm"]);
    say(&mut world, 33978, &["33978-03.html"]);
    say(&mut world, 33998, &["33998-04.html"]);
    say(&mut world, 31092, &["31092-06.html", "31092-03.html"]);
    assert_eq!(quest_cond(&world, PLAYER, Q10472), Some(4));
    drain(&mut rx);
    quests::notify_login(&mut world, 1, PLAYER);
    assert!(!marks(&mut rx), "under way");
    for _ in 0..300 {
        let mob = npc_here(&mut world, 23174);
        npc_do_die(&mut world, mob, PLAYER);
    }
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10472),
            item_count(&world, PLAYER, 40060)
        ),
        (Some(5), 50)
    );
    say(&mut world, 31092, &["31092-06.html", "31092-08.html"]);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10472),
            item_count(&world, PLAYER, 40060)
        ),
        (Some(6), 0)
    );
    say(&mut world, 31126, &["31126-08.html"]);
    say(&mut world, 33870, &["33870-05.html"]);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10472),
            item_count(&world, PLAYER, 40059)
        ),
        (Some(8), 1)
    );

    // The eight masters, each in turn.
    let round = [33403, 33401, 33398, 33399, 33402, 33400, 33397, 33404];
    for (i, master) in round.into_iter().enumerate() {
        step(&mut world, PLAYER, SPOT);
        let out_of_turn = npc_here(&mut world, round[(i + 1) % 8]);
        first_talk(&mut world, out_of_turn);
        assert_eq!(quest_cond(&world, PLAYER, Q10472), Some(8 + i as i32));
        let npc = npc_here(&mut world, master);
        first_talk(&mut world, npc);
        assert_eq!(
            quest_cond(&world, PLAYER, Q10472),
            Some(9 + i as i32),
            "{master}"
        );
        despawn_npc_by_oid(&mut world, npc);
        despawn_npc_by_oid(&mut world, out_of_turn);
    }
    say(&mut world, 33870, &["33870-09.html"]);
    say(&mut world, 33978, &["33978-07.html"]);
    say(&mut world, 33933, &["33933-03.html"]);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10472),
            item_count(&world, PLAYER, 40059)
        ),
        (Some(19), 0)
    );
    say(&mut world, 33491, &["33491-fire"]);
    assert_eq!(item_count(&world, PLAYER, 9546), 0, "the crystal first");
    say(&mut world, 33491, &["33491-blue", "33491-holy"]);
    for (item, count) in [(10481, 1), (9551, 15), (17371, 5), (36791, 1)] {
        assert_eq!(item_count(&world, PLAYER, item), count, "{item}");
    }
}

#[test]
fn the_sanctum_of_dawn() {
    const SCRIPT: &str = "SSQSanctumOftheLordsOfDawn";
    let (mut world, mut rx) = hardy(82);
    give_quest(&mut world, PLAYER, Q195, "2");
    give_item(&mut world, PLAYER, 990_001, 13822, 1);
    let light = npc_here(&mut world, 32575);
    let raymond = npc_here(&mut world, 30289);
    talk(&mut world, light, SCRIPT);
    assert_eq!(arrive(&mut world), 0);
    event(&mut world, raymond, Q195, "30289-04.html");
    pass(&mut world, 5);
    talk(&mut world, light, SCRIPT);
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).unwrap().template_id, 111);

    // Nobody is sent back to where a guard stands.
    use crate::scripts::instances::ssq_sanctum_of_the_lords_of_dawn::SAVE_POINT;
    let guards = [18834, 18835, 27351].map(|g| alive(&world, id, g)).concat();
    assert_eq!(guards.len(), 60);
    for guard in &guards {
        let p = pos_of(&world, *guard).unwrap();
        for s in SAVE_POINT {
            let off = f64::from(p.0 - s.0).hypot(f64::from(p.1 - s.1));
            assert!(off > 150.0, "{p:?} {s:?}");
        }
    }

    // The devices, the film and the priests.
    let device = alive(&world, id, 32578);
    step_to(&mut world, device[0]);
    talk(&mut world, device[0], SCRIPT);
    assert!(door_open(&world, id, 17240001) && !door_open(&world, id, 17240003));

    // A guard sends the player back, every time.
    let guard = alive(&world, id, 18834)[0];
    let back = SAVE_POINT[0];
    for round in 0..2 {
        step_to(&mut world, guard);
        pass(&mut world, 4);
        arrive(&mut world);
        assert!(at(&world, back), "F246: {round}");
    }
    // Not one who is out of sight.
    let ambush = world.data.skill_data.get(963, 1).cloned().unwrap();
    game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &ambush);
    step_to(&mut world, guard);
    pass(&mut world, 4);
    assert!(!at(&world, back));

    step_to(&mut world, device[1]);
    talk(&mut world, device[1], SCRIPT);
    assert!(door_open(&world, id, 17240003));
    assert_eq!(movie(&mut world), Some(11));
    assert!(alive(&world, id, 18828).is_empty());
    step(&mut world, PLAYER, SAVE_POINT[3]);
    pass(&mut world, 36);
    assert_eq!(alive(&world, id, 18828).len(), 6, "F246: the priests");

    let password = alive(&world, id, 32577)[0];
    step_to(&mut world, password);
    talk(&mut world, password, SCRIPT);
    assert!(door_open(&world, id, 17240005));
    let shelf = alive(&world, id, 32580)[0];
    step_to(&mut world, shelf);
    talk(&mut world, shelf, Q195);
    assert_eq!(item_count(&world, PLAYER, 13823), 1);
    step_to(&mut world, shelf);
    talk(&mut world, shelf, SCRIPT);
    assert_eq!(arrive(&mut world), id);
    let exit = alive(&world, id, 32579)[0];
    step_to(&mut world, exit);
    drain(&mut rx);
    talk(&mut world, exit, SCRIPT);
    assert_eq!(arrive(&mut world), 0);
}

#[test]
fn the_disciples_necropolis() {
    const SCRIPT: &str = "SSQDisciplesNecropolisPast";
    let (mut world, mut rx) = hardy(82);
    let promise = npc_here(&mut world, 32585);
    give_quest(&mut world, PLAYER, Q196, "2");
    talk(&mut world, promise, SCRIPT);
    assert_eq!(arrive(&mut world), 0);
    give_quest(&mut world, PLAYER, Q196, "3");
    talk(&mut world, promise, SCRIPT);
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).unwrap().template_id, 112);
    let emperor = alive(&world, id, 32586)[0];
    step_to(&mut world, emperor);
    event(&mut world, emperor, Q196, "32586-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q196), Some(4));
    let wizard = alive(&world, id, 32598)[0];
    step_to(&mut world, wizard);
    event(&mut world, wizard, Q196, "32598-02.html");

    // The two locks, with the water and the staff.
    for (item, door) in [(13808, 17240101), (13809, 17240103)] {
        let oid = world.instances.get(id).unwrap().doors.clone();
        let oid = oid
            .into_iter()
            .find(|o| {
                world
                    .objects
                    .get_component::<model::door::Door>(o)
                    .is_some_and(|d| d.door_id == door)
            })
            .unwrap();
        step_to(&mut world, oid);
        use_on(&mut world, item, oid);
        assert!(door_open(&world, id, door), "{door}");
    }

    // Forty Lilim, and a door for each roomful.
    let lilim = (27371..=27379)
        .flat_map(|n| alive(&world, id, n))
        .collect::<Vec<_>>();
    assert_eq!(lilim.len(), 40);
    let doors = [
        (4, 17240102),
        (10, 17240104),
        (18, 17240106),
        (28, 17240108),
        (40, 17240110),
    ];
    for (i, &npc) in lilim.iter().enumerate() {
        npc_do_die(&mut world, npc, PLAYER);
        for (count, door) in doors {
            assert_eq!(door_open(&world, id, door), i + 1 >= count, "{i} {door}");
        }
    }

    // The gate, once; behind it the fight, each side with its own lines.
    let keeper = alive(&world, id, 32657)[0];
    step_to(&mut world, keeper);
    drain(&mut rx);
    talk(&mut world, keeper, SCRIPT);
    assert!(door_open(&world, id, 17240111));
    assert_eq!(movie(&mut world), Some(12));
    assert!(any_html(&mut rx).is_empty(), "F246: no refusal");
    talk(&mut world, keeper, SCRIPT);
    assert_eq!(movie(&mut world), None);
    let (lilith, anakim) = (alive(&world, id, 32715)[0], alive(&world, id, 32718)[0]);
    step_to(&mut world, anakim);
    drain(&mut rx);
    pass(&mut world, 90);
    let packets = drain(&mut rx);
    let said = |who: i32| -> Vec<(i32, i32)> {
        let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
        packets
            .iter()
            .filter(|p| p[0] == network::server_packets::opcodes::NPC_SAY && int(p, 1) == who)
            .map(|p| (int(p, 5), int(p, 13)))
            .collect()
    };
    let (evil, good) = (said(lilith), said(anakim));
    assert_eq!(evil[0], (23, 19615));
    assert!(evil.iter().all(|s| (19615..=19618).contains(&s.1)));
    assert_eq!(good[..2], [(23, 19606), (24, 19611)]);
    assert!(good.iter().all(|s| (19606..=19614).contains(&s.1)));
    assert!(good.len() > 2 && evil.len() > 1);
    assert!(!is_dead(&world, lilith) && !is_dead(&world, anakim));

    // The four devices, each once and none destroyed.
    for (i, device) in alive(&world, id, 27384).into_iter().enumerate() {
        step_to(&mut world, device);
        strike(&mut world, device, 0.5);
        assert_eq!(item_count(&world, PLAYER, 13846), i as i64);
        strike(&mut world, device, 0.05);
        strike(&mut world, device, 0.00001);
        assert_eq!(item_count(&world, PLAYER, 13846), i as i64 + 1);
        assert!(!is_dead(&world, device));
    }
    pass(&mut world, 2);
    assert_eq!(movie(&mut world), Some(13));
    pass(&mut world, 28);
    arrive(&mut world);
    assert!(at(&world, (-89_554, 216_078, -7488)));
    step_to(&mut world, emperor);
    event(&mut world, emperor, Q196, "32586-14.html");
    assert_eq!(quest_cond(&world, PLAYER, Q196), Some(5));
    let leon = alive(&world, id, 32587)[0];
    step_to(&mut world, leon);
    talk(&mut world, leon, SCRIPT);
    assert_eq!(arrive(&mut world), 0);
}

fn var(world: &World, npc: i32, key: &str) -> i32 {
    world
        .objects
        .get_component::<model::npc::Npc>(&npc)
        .and_then(|n| n.vars.get(key).copied())
        .unwrap_or(0)
}

#[test]
fn the_nursery() {
    const SCRIPT: &str = "Nursery";
    let door = (-179_631, 153_336, 2707);
    let (mut world, mut rx) = hardy(84);
    step(&mut world, PLAYER, door);
    assert_eq!(arrive(&mut world), 0, "from 85");
    step(&mut world, PLAYER, SPOT);
    set_level_race_class(&mut world, PLAYER, 90, 0, 148);
    step(&mut world, PLAYER, door);
    let id = arrive(&mut world);
    assert_eq!(world.instances.get(id).unwrap().template_id, 171);
    let tie = alive(&world, id, 33152)[0];
    let monsters = |world: &World| {
        (23033..=23037)
            .flat_map(|n| alive(world, id, n))
            .collect::<Vec<_>>()
    };
    step_to(&mut world, tie);
    drain(&mut rx);
    first_talk(&mut world, tie);
    assert!(any_html(&mut rx).contains("startGame"));
    event(&mut world, tie, SCRIPT, "calculatePoints");
    assert_eq!(var(&world, tie, "GAME_STAGE"), 0);
    event(&mut world, tie, SCRIPT, "startGame");
    event(&mut world, tie, SCRIPT, "startGame");
    assert_eq!(monsters(&world).len(), 50);

    // Kills, until energy has come and a Maguen too.
    let energy = |world: &World| {
        [14228, 14229, 14230].map(|s| game_loop::skills::abnormal::has_buff(world, PLAYER, s))
    };
    let mut maguens = Vec::new();
    let mut lit = 0;
    for _ in 0..600 {
        let Some(&prey) = monsters(&world).first() else {
            pass(&mut world, 61);
            continue;
        };
        npc_do_die(&mut world, prey, PLAYER);
        if energy(&world) != [false; 3] {
            let points = var(&world, tie, "GAME_POINTS");
            step_to(&mut world, tie);
            first_talk(&mut world, tie);
            let more = var(&world, tie, "GAME_POINTS") - points;
            assert!([40, 60, 80].contains(&more), "{more}");
            assert_eq!(energy(&world), [false; 3]);
            lit += 1;
        }
        maguens = alive(&world, id, 19037);
        if lit > 0 && !maguens.is_empty() && var(&world, tie, "GAME_POINTS") > 100 {
            break;
        }
    }
    let points = var(&world, tie, "GAME_POINTS");
    assert!(
        lit > 0 && points > 100,
        "{lit} {points} {} {}",
        maguens.len(),
        monsters(&world).len()
    );
    let maguen = maguens[0];
    // It comes and steals (`a_maguen_caught_with_its_loot_gives_half_back`
    // has the rest of its story).
    // The pile may have shrunk by the time it steals, and the size of the
    // theft goes by the pile then: 21 to 100 of more than a hundred, else
    // any part of it.
    let stolen = (0..30).find_map(|_| {
        let pile = var(&world, tie, "GAME_POINTS");
        pass(&mut world, 1);
        let count = var(&world, maguen, "MAGUEN_STOLEN_COUNT");
        (count > 0).then_some((count, pile))
    });
    let (stolen, pile) = stolen.expect("the theft");
    if pile > 100 {
        assert!((21..=100).contains(&stolen), "{stolen} of {pile}");
    } else {
        assert!((1..=pile).contains(&stolen), "{stolen} of {pile}");
    }

    // Time up: the monsters go, Tie counts the residue and pays.
    give_item(&mut world, PLAYER, 990_017, 17610, 4100);
    let left = 1500 - var(&world, tie, "GAME_TIME");
    let clear = |world: &mut World| {
        for npc in monsters(world) {
            despawn_npc_by_oid(world, npc);
        }
    };
    clear(&mut world);
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .dead = false;
    pass(&mut world, left as u64 + 1);
    assert!(monsters(&world).is_empty());
    assert_eq!(var(&world, tie, "GAME_STAGE"), 2);
    assert_eq!(item_count(&world, PLAYER, 17610), 0);
    step_to(&mut world, tie);
    drain(&mut rx);
    first_talk(&mut world, tie);
    assert!(any_html(&mut rx).contains("calculatePoints"));
    event(&mut world, tie, SCRIPT, "calculatePoints");
    assert_eq!(item_count(&world, PLAYER, 17602), 400);
    assert_eq!(arrive(&mut world), 0);
    // Twelve hours until the next game.
    step(&mut world, PLAYER, SPOT);
    step(&mut world, PLAYER, door);
    assert_eq!(arrive(&mut world), 0);
}

/// A Maguen caught with its loot dies and gives half of it back; one that
/// took more than fifty may vanish with it at once.
#[test]
fn a_maguen_caught_with_its_loot_gives_half_back() {
    const MAGUEN: i32 = 19037;
    const STEAL: i32 = 14235;
    let (mut world, _rx) = hardy(90);
    set_level_race_class(&mut world, PLAYER, 90, 0, 148);
    step(&mut world, PLAYER, (-179_631, 153_336, 2707));
    let id = arrive(&mut world);
    let tie = alive(&world, id, 33152)[0];
    step_to(&mut world, tie);
    event(&mut world, tie, "Nursery", "startGame");
    let (prey, prey_id) = (23033..=23037)
        .find_map(|n| Some((*alive(&world, id, n).first()?, n)))
        .expect("the game's monsters");
    let points = |world: &World| var(world, tie, "GAME_POINTS");
    // A kill's rolls: energy, a Maguen, whether it counts, and for how much.
    let kill = |world: &mut World, rolls: [i32; 4]| {
        world.force_rolls(rolls);
        quests::dispatch::notify_kill(world, PLAYER, prey, prey_id, false);
        world.clear_forced_rolls();
    };
    for _ in 0..50 {
        kill(&mut world, [99, 99, 0, 5]);
    }
    assert!(points(&world) > 300, "{}", points(&world));

    // The theft (21 and the roll), then how long it lingers.
    let steal = |world: &mut World, rolls: [i32; 2]| {
        kill(world, [99, 0, 9, 0]);
        let maguen = alive(world, id, MAGUEN)[0];
        let pile = points(world);
        world.force_rolls(rolls);
        quests::dispatch::notify_spell_finished(world, maguen, MAGUEN, STEAL, PLAYER);
        world.clear_forced_rolls();
        (maguen, pile)
    };
    let (maguen, pile) = steal(&mut world, [29, 2999]);
    assert_eq!(points(&world), pile - 50, "stolen");
    assert!(!is_dead(&world, maguen));
    strike(&mut world, maguen, 1.0);
    assert!(is_dead(&world, maguen), "caught");
    assert_eq!(points(&world), pile - 25, "half comes back");

    let (maguen, pile) = steal(&mut world, [30, 19]);
    assert!(is_dead(&world, maguen), "gone at once");
    assert_eq!(points(&world), pile - 51, "with all of it");
}
