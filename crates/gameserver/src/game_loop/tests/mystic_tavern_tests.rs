//! Memory of Disaster (200), the Mystic Tavern and its stories of Freya (263)
//! and Tauti (261). F252.

use super::*;
use crate::game_loop::character::sit_stand;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::space::zones;
use crate::game_loop::testutils::story::{PLAYER, SPOT, give_quest, strike, ti_world};
use data::model::components::player::{AdminFlags, AdminVisuals};

const Q833: &str = "Q00833_DevilsTreasureTauti";
const Q835: &str = "Q00835_PitiableMelisa";
const Q10297: &str = "Q10297_GrandOpeningComeToOurPub";
const MATES: i32 = 7_961;
const FREYA: i32 = 263;
pub(super) const TAUTI: i32 = 261;
/// Brodien's crystal, and by it.
const CRYSTAL: (i32, i32, i32) = (-50017, -148_596, -14120);
const BY_THE_CRYSTAL: (i32, i32, i32) = (-50060, -148_640, -14152);

pub(super) type Rx = UnboundedReceiver<bytes::Bytes>;

fn unhurt(world: &mut World, player: i32) {
    let flags = AdminFlags {
        invul: true,
        ..Default::default()
    };
    world.objects.add_components(&player, flags);
}

fn appear(world: &mut World) {
    for client in 1..=5 {
        game_loop::death::handle_appearing(world, client);
    }
}

fn party() -> Vec<i32> {
    let mut ids = vec![PLAYER];
    ids.extend(MATES..MATES + 4);
    ids
}

/// Five seated around Brodien's crystal.
fn tavern() -> (World, Vec<Rx>, i32) {
    let (mut world, rx) = ti_world(100);
    world.cfg.character.maximum_player_level = 110;
    let mut all = vec![rx];
    let (x, y, z) = BY_THE_CRYSTAL;
    for (n, &id) in party().iter().enumerate() {
        if id != PLAYER {
            all.push(ingame_player(&mut world, 1 + n as u32, id, x, y, z));
            set_level(&mut world, id, 100);
        }
        stand(&mut world, id, (x, y, z));
        unhurt(&mut world, id);
        give_quest(&mut world, id, Q10297, "1");
        done(&mut world, id, Q10297);
    }
    make_party(&mut world, &party(), LootRule::FindersKeepers);
    let spawn = |world: &mut World, npc, (x, y, z)| {
        let oid = game_loop::npc::spawn::spawn_npc_at(world, npc, x, y, z, 0).unwrap();
        game_loop::npc::introduce_npc(world, oid);
        oid
    };
    spawn(&mut world, 34184, (-49664, -147_952, -14152));
    let crystal = spawn(&mut world, 34200, CRYSTAL);
    (world, all, crystal)
}

fn done(world: &mut World, player: i32, quest: &str) {
    let quests = world.comp_mut::<data::model::components::social::Quests>(player);
    quests.0.get_mut(quest).unwrap().state = model::quest::state::COMPLETED;
}

fn seat(world: &mut World) {
    for id in party() {
        sit_stand::sit_down(world, id);
    }
    pass_with_sweeps(world, 4);
}

/// Into the story, the other having been told already.
pub(super) fn into(story: i32) -> (World, Vec<Rx>, i32) {
    let (mut world, all, crystal) = tavern();
    let told = FREYA + TAUTI - story;
    world.instances.set_reenter_penalty(MATES, told, i64::MAX);
    seat(&mut world);
    event(&mut world, crystal, "MysticTavern", "tellStory");
    pass_with_sweeps(&mut world, 40);
    appear(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(story));
    (world, all, id)
}

fn conds(world: &World, quest: &str) -> Vec<Option<i32>> {
    party()
        .iter()
        .map(|&p| quest_cond(world, p, quest))
        .collect()
}

#[test]
fn who_is_told_a_story() {
    let (mut world, mut all, crystal) = tavern();
    let mut asks = |world: &mut World| {
        drain(&mut all[0]);
        event(world, crystal, "MysticTavern", "tellStory");
        any_html(&mut all[0])
    };
    assert!(asks(&mut world).contains("must sit on a chair"));
    seat(&mut world);
    set_level(&mut world, MATES, 98);
    assert!(asks(&mut world).contains("too low level"));
    set_level(&mut world, MATES, 100);
    for story in [FREYA, TAUTI] {
        world.instances.set_reenter_penalty(MATES, story, i64::MAX);
    }
    assert!(asks(&mut world).contains("come back later"));
    world.instances.remove_reenter_penalty(MATES, FREYA);
    assert_eq!(asks(&mut world), "");

    pass_with_sweeps(&mut world, 25);
    assert!(says(&drain(&mut all[1]), 1_803_202), "the first line");
    // F252: one has left the room, another is dead.
    set_position(&mut world, MATES + 1, SPOT);
    game_loop::death::player_do_die(&mut world, MATES + 2, 0);
    pass_with_sweeps(&mut world, 20);
    let id = instance_of(&world, PLAYER);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(FREYA));
    assert_eq!(instance_of(&world, MATES), id);
    assert_eq!(instance_of(&world, MATES + 3), id);
    assert_eq!(instance_of(&world, MATES + 1), 0);
    assert_eq!(instance_of(&world, MATES + 2), 0);
    assert!(!sit_stand::is_sitting(&world, PLAYER));
    for who in [PLAYER, MATES, MATES + 3] {
        assert!(game_loop::space::instances::instance_time(&mut world, who, FREYA).is_some());
    }
}

#[test]
fn the_story_of_freya() {
    let (mut world, mut all, id) = into(FREYA);
    pass_with_sweeps(&mut world, 3);
    assert_eq!(conds(&world, Q835), vec![Some(1); 5]);
    let sayan = alive(&world, id, 34172)[0];
    let kanna = alive(&world, id, 34173)[0];
    let gather = |world: &mut World, npc: i32| {
        let p = pos_of(world, npc).unwrap();
        for who in party() {
            stand(world, who, p);
        }
    };
    gather(&mut world, kanna);
    stand(&mut world, MATES, (212_440, -46728, -11225));
    drain(&mut all[0]);
    event(&mut world, kanna, "StoryOfFreya", "openDoor");
    assert!(
        any_html(&mut all[0]).contains("someone out of range"),
        "F252"
    );

    gather(&mut world, sayan);
    event(&mut world, sayan, "StoryOfFreya", "startInstance");
    appear(&mut world);
    assert_eq!(conds(&world, Q835), vec![Some(2); 5]);
    assert_eq!(
        pos_of(&world, MATES).map(|p| (p.0, p.1)),
        Some((213_145, -43145))
    );

    // F252: no thaw without the shards.
    gather(&mut world, sayan);
    event(&mut world, sayan, "StoryOfFreya", "34172-06.html");
    assert!(any_html(&mut all[0]).contains("hasn't given me the shard"));
    assert_eq!(conds(&world, Q835), vec![Some(2); 5]);

    let golems = alive(&world, id, 23686);
    let second = *golems
        .iter()
        .find(|&&g| pos_of(&world, g).unwrap().0 == 226_686)
        .unwrap();
    let buffalo = alive(&world, id, 23724).len();
    for golem in golems.into_iter().filter(|&g| g != second).chain([second]) {
        gather(&mut world, golem);
        strike(&mut world, golem, 0.9);
        npc_do_die(&mut world, golem, PLAYER);
    }
    assert_eq!(alive(&world, id, 23724).len(), buffalo + 12);
    assert_eq!(alive(&world, id, 23720).len(), 10, "the pantheras, once");
    assert!(!alive(&world, id, 23718).is_empty(), "the golem's helpers");
    assert_eq!(conds(&world, Q835), vec![Some(3); 5]);
    let frostbringer = alive(&world, id, 23687)[0];
    gather(&mut world, frostbringer);
    npc_do_die(&mut world, frostbringer, PLAYER);
    let sirra = *alive(&world, id, 34174).last().unwrap();
    event(&mut world, sirra, "StoryOfFreya", "backCastle");
    appear(&mut world);
    for who in party() {
        let at = pos_of(&world, who).map(|p| (p.0, p.1));
        assert_eq!(at, Some((212_410, -46728)), "F252: all of them");
    }

    gather(&mut world, sayan);
    for _ in 0..2 {
        event(&mut world, sayan, "StoryOfFreya", "34172-06.html");
    }
    assert_eq!(conds(&world, Q835), vec![Some(4); 5], "F252: once");
    event(&mut world, sayan, "StoryOfFreya", "startFreya");
    pass_with_sweeps(&mut world, 21);
    let freya = alive(&world, id, 23689)[0];
    assert!((health(&world, freya) - 0.5).abs() < 0.01);
    npc_do_die(&mut world, freya, PLAYER);
    assert_eq!(conds(&world, Q835), vec![Some(5); 5]);
    pass_with_sweeps(&mut world, 6);
    assert_eq!(instance_of(&world, PLAYER), 0);
}

fn wave(world: &mut World, id: i32, monster: i32) {
    for npc in alive(world, id, monster) {
        npc_do_die(world, npc, PLAYER);
    }
}

#[test]
fn the_story_of_tauti() {
    let (mut world, mut all, id) = into(TAUTI);
    let status = |world: &World| world.instances.status(id);
    let go = |world: &mut World, at: (i32, i32, i32)| {
        for who in party() {
            stand(world, who, at);
            zones::revalidate_zone(world, who, true);
        }
    };
    let flower = alive(&world, id, 19606)[0];
    assert!(health(&world, flower) < 0.3);
    go(&mut world, (142_640, -151_090, -7598));
    assert_eq!(status(&world), 1);
    pass_with_sweeps(&mut world, 23);
    assert!(says(&drain(&mut all[0]), 1_803_086));
    assert_eq!(conds(&world, Q833), vec![Some(1); 5]);

    go(&mut world, (143_990, -148_845, -8080));
    assert_eq!(status(&world), 2);
    pass_with_sweeps(&mut world, 6);
    assert_eq!(alive(&world, id, 23681).len(), 9);
    // Healed whole, a flower is picked.
    let flower = alive(&world, id, 19606)[0];
    let v = world.vitals_mut(flower);
    v.cur_hp = f64::from(v.max_hp);
    let p = pos_of(&world, flower).unwrap();
    stand(&mut world, PLAYER, p);
    quests::dispatch::notify_skill_see(
        &mut world,
        PLAYER,
        flower,
        19606,
        1011,
        1,
        &[flower],
        false,
    );
    assert_eq!(item_count(&world, PLAYER, 46554), 1);
    let hurt = |world: &World| {
        let flowers = alive(world, id, 19606);
        flowers.iter().filter(|&&f| health(world, f) < 0.18).count() + 8 - flowers.len()
    };
    pass_with_sweeps(&mut world, 30);
    assert!(hurt(&world) > 0, "the Stakatos eat");
    pass_with_sweeps(&mut world, 75);
    assert_eq!(status(&world), 3);
    wave(&mut world, id, 23681);
    assert_eq!(status(&world), 4);

    go(&mut world, (146_900, -148_800, -8770));
    assert_eq!(status(&world), 5);
    pass_with_sweeps(&mut world, 6);
    assert_eq!(alive(&world, id, 23682).len(), 10);
    wave(&mut world, id, 23682);
    assert_eq!(status(&world), 6);
    assert_eq!(conds(&world, Q833), vec![Some(2); 5]);
    pass_with_sweeps(&mut world, 60);
    assert_ne!(
        instance_of(&world, PLAYER),
        0,
        "the first end is called off"
    );

    go(&mut world, (150_660, -148_760, -9070));
    assert_eq!(status(&world), 7);
    pass_with_sweeps(&mut world, 8);
    assert_eq!(conds(&world, Q833), vec![Some(3); 5]);
    let golem = alive(&world, id, 23680)[0];
    npc_do_die(&mut world, golem, PLAYER);
    assert_eq!(conds(&world, Q833), vec![Some(5); 5]);
    pass_with_sweeps(&mut world, 14);
    go(&mut world, (150_700, -151_500, -9000));
    assert_eq!(status(&world), 8);

    let tombstone = alive(&world, id, 19607)[0];
    let p = pos_of(&world, tombstone).unwrap();
    for who in party() {
        stand(&mut world, who, p);
    }
    let picked = alive(&world, id, 19606).len();
    quests::dispatch::notify_skill_see(
        &mut world,
        PLAYER,
        tombstone,
        19607,
        18513,
        1,
        &[PLAYER],
        false,
    );
    assert_eq!(alive(&world, id, 19606).len(), picked + 1);
    strike(&mut world, tombstone, 0.1);
    npc_do_die(&mut world, tombstone, PLAYER);
    assert_eq!(conds(&world, Q833), vec![Some(6); 5]);

    go(&mut world, (152_620, -151_338, -11100));
    assert_eq!(status(&world), 9);
    let angel = alive(&world, id, 23683)[0];
    strike(&mut world, angel, 0.2);
    assert_eq!(status(&world), 9, "round 19: the first blow only speaks");
    strike(&mut world, angel, 0.2);
    assert_eq!(status(&world), 10);
    strike(&mut world, angel, 0.1);
    assert_eq!(status(&world), 10, "F252: not yet the last fight");
    pass_with_sweeps(&mut world, 2);
    assert_eq!(conds(&world, Q833), vec![Some(7); 5]);
    pass_with_sweeps(&mut world, 11);
    let doubles = alive(&world, id, 19626);
    assert_eq!(doubles.len(), 5, "F252: one for each");
    let mut likenesses: Vec<i32> = doubles
        .iter()
        .map(|d| {
            let npc = world.objects.get_component::<data::model::npc::Npc>(d);
            npc.unwrap().clone_object_id
        })
        .collect();
    likenesses.sort_unstable();
    let mut everyone = party();
    everyone.sort_unstable();
    assert_eq!(likenesses, everyone);
    let stunned = |world: &World| {
        let v = world.objects.get_component::<AdminVisuals>(&PLAYER);
        v.is_some_and(|v| v.0.contains(&7))
    };
    assert!(stunned(&world));
    pass_with_sweeps(&mut world, 13);
    assert!(!stunned(&world));

    wave(&mut world, id, 23685);
    let last = alive(&world, id, 23683)[0];
    assert!((health(&world, last) - 0.5).abs() < 0.01);
    strike(&mut world, last, 0.2);
    assert_eq!(status(&world), 11);
    strike(&mut world, last, 0.04);
    assert_eq!(conds(&world, Q833), vec![Some(8); 5]);
    pass_with_sweeps(&mut world, 53);
    assert_eq!(instance_of(&world, PLAYER), 0, "F252");
}

/// `ExCallToChangeClass`es among what was sent.
fn calls(out: &[Vec<u8>]) -> Vec<i32> {
    out.iter()
        .filter(|p| p.len() >= 7 && p[0] == 0xFE && p[1] == 0xFE && p[2] == 0)
        .map(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()))
        .collect()
}

/// A Duelist of 85 on the battlefield of the Dwarven Village.
fn memory() -> (World, Rx, i32) {
    let (mut world, mut rx) = ti_world(84);
    world.cfg.character.disable_tutorial = false;
    set_level_class(&mut world, PLAYER, 85, 88);
    unhurt(&mut world, PLAYER);
    drain(&mut rx);
    quests::dispatch::handle_request_call_to_change_class(&mut world, 1);
    game_loop::death::handle_appearing(&mut world, 1);
    let id = instance_of(&world, PLAYER);
    assert_eq!(world.instances.get(id).map(|i| i.template_id), Some(200));
    (world, rx, id)
}

#[test]
fn the_call_to_awaken() {
    let (mut world, mut rx) = ti_world(84);
    world.cfg.character.disable_tutorial = false;
    set_level_class(&mut world, PLAYER, 84, 88);
    drain(&mut rx);
    quests::dispatch::notify_level_changed(&mut world, PLAYER, 83, 84);
    assert!(calls(&drain(&mut rx)).is_empty());
    quests::dispatch::handle_request_call_to_change_class(&mut world, 1);
    assert_eq!(instance_of(&world, PLAYER), 0);
    set_level_class(&mut world, PLAYER, 85, 88);
    quests::dispatch::notify_level_changed(&mut world, PLAYER, 84, 85);
    let next = world.data.skill_trees.next_classes(88);
    assert_eq!(calls(&drain(&mut rx)), next);
    assert!(!next.is_empty());
}

#[test]
fn the_last_stand_of_the_dwarves() {
    let (mut world, mut rx, id) = memory();
    pass_with_sweeps(&mut world, 34);
    game_loop::death::handle_appearing(&mut world, 1);
    assert_eq!(
        pos_of(&world, PLAYER).map(|p| (p.0, p.1)),
        Some((116_063, -183_167))
    );
    let bronk = alive(&world, id, 19192)[0];
    let mut heard = Vec::new();
    let mut guide = false;
    for _ in 0..75 {
        pass_with_sweeps(&mut world, 1);
        heard.extend(drain(&mut rx));
        guide |= alive(&world, id, 19196).iter().any(|&s| {
            let p = pos_of(&world, s).unwrap();
            (p.0 - 115_955).abs() < 60 && (p.1 + 181_387).abs() < 60
        });
    }
    for line in [
        1_620_073, 1_620_076, 1_620_052, 1_620_056, 1_620_057, 1_620_077,
    ] {
        assert!(says(&heard, line), "{line}");
    }
    assert!(!alive(&world, id, 19192).contains(&bronk));
    assert!(guide, "F252: the reinforcement passes");
    assert!((1_620_068..=1_620_072).any(|l| says(&heard, l)), "they run");
}

#[test]
fn trasken_and_the_dark_elves() {
    let (mut world, mut rx, id) = memory();
    // The scene's debuffs must land, which an invulnerable player blocks
    // (`isDebuffBlocked`): this one only cannot die.
    world.objects.add_components(
        &PLAYER,
        AdminFlags {
            undying: true,
            ..Default::default()
        },
    );
    pass_with_sweeps(&mut world, 34);
    game_loop::death::handle_appearing(&mut world, 1);
    let golem = alive(&world, id, 19189)[0];
    stand(&mut world, PLAYER, (116_123, -181_103, -1500));
    let mut heard = Vec::new();
    let mut chased = false;
    for _ in 0..17 {
        pass_with_sweeps(&mut world, 1);
        heard.extend(drain(&mut rx));
        if !chased && !alive(&world, id, 19195).is_empty() {
            chased = true;
            // Follow Wirphy to where it and Silvera stop: their lines are
            // `broadcastSay(NPC_GENERAL)`, heard within 1250 (3D).
            stand(&mut world, PLAYER, (116_700, -180_000, -1160));
        }
    }
    assert!(chased, "Wirphy runs");
    for _ in 0..30 {
        pass_with_sweeps(&mut world, 1);
        heard.extend(drain(&mut rx));
    }
    for line in [1_620_047, 1_620_049, 1_620_050] {
        assert!(says(&heard, line), "{line}");
    }
    assert!(alive(&world, id, 19194).is_empty(), "Silvera falls");
    assert_eq!(alive(&world, id, 19217).len(), 1, "Trasken is here");
    pass_with_sweeps(&mut world, 30);
    assert!(!alive(&world, id, 19189).contains(&golem));
    pass_with_sweeps(&mut world, 12);
    game_loop::death::handle_appearing(&mut world, 1);
    assert_eq!(
        pos_of(&world, PLAYER).map(|p| (p.0, p.1)),
        Some((10400, 17092))
    );
    let elves =
        |world: &World| -> usize { (33536..=33546).map(|e| alive(world, id, e).len()).sum() };
    let before = elves(&world);
    assert!(before > 30);
    pass_with_sweeps(&mut world, 95);
    assert_eq!(elves(&world), 0);
    drain(&mut rx);
    pass_with_sweeps(&mut world, 35);
    assert_eq!(instance_of(&world, PLAYER), 0);
    let page = drain(&mut rx).iter().any(|p| {
        String::from_utf8_lossy(p)
            .replace('\0', "")
            .contains("Cellphine")
    });
    assert!(page);
}

#[test]
fn whoever_lingers_is_pulled_on() {
    let (mut world, _rx, _id) = memory();
    // The scene's debuffs must land, which an invulnerable player blocks
    // (`isDebuffBlocked`): this one only cannot die.
    world.objects.add_components(
        &PLAYER,
        AdminFlags {
            undying: true,
            ..Default::default()
        },
    );
    pass_with_sweeps(&mut world, 34);
    game_loop::death::handle_appearing(&mut world, 1);
    pass_with_sweeps(&mut world, 144);
    let at = |world: &World| pos_of(world, PLAYER).map(|p| (p.0, p.1));
    assert_eq!(at(&world), Some((116_063, -183_167)));
    pass_with_sweeps(&mut world, 8);
    let (x, y) = at(&world).unwrap();
    assert!(
        (x - 115_899).abs() < 20 && (y + 181_931).abs() < 20,
        "{x} {y}"
    );
}

/// F252: whoever leaves early is not drawn back.
#[test]
fn whoever_leaves_stays_out() {
    let (mut world, _rx, _id) = memory();
    pass_with_sweeps(&mut world, 5);
    game_loop::space::instances::exit(&mut world, PLAYER);
    game_loop::death::handle_appearing(&mut world, 1);
    let out = pos_of(&world, PLAYER);
    pass_with_sweeps(&mut world, 40);
    assert_eq!(pos_of(&world, PLAYER), out);
}
