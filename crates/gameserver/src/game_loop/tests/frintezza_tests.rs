//! Frintezza (Last Imperial Tomb) slice 1: entry + the room-crawl status machine.

use super::*;

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::bosses::frintezza;
use data::door_data::{DoorOpenMethod, DoorTemplate};
use data::instance_data::{ExitType, InstanceTemplate, SpawnGroup, TemplateSpawn};
use data::model::components::commerce::GroundItem;
use data::model::components::space::InstanceDoorOpen;
use data::model::door::Door;
use data::model::npc::AggroList;

const HALL_ALARM: i32 = 18328;
const TRASH: i32 = 18329;
/// One of the FIRST_ROOM_DOORS the crawl opens when the alarm falls.
const FIRST_ROOM_DOOR: i32 = 17130051;
/// The first door of each group: the first room's, its route's, the second
/// room's and its route's.
const DOORS: [i32; 4] = [FIRST_ROOM_DOOR, 17130042, 17130061, 17130045];

/// A minimal template 136 (the real one has ~50 mobs per room) with `room_size`
/// mobs per room — 1 makes the crawl advance on a single kill per room.
pub(super) fn seed_frintezza(world: &mut World) {
    seed_frintezza_rooms(world, 1);
}

fn seed_frintezza_rooms(world: &mut World, room_size: usize) {
    // Crawl mobs + the intro ensemble (Frintezza, Scarlet, demons, portraits,
    // cube) so their spawns resolve.
    for id in [
        HALL_ALARM, TRASH, 29045, 29046, 29047, 29048, 29049, 29050, 29051, 29061,
        // 29052/29053 are the invisible camera dummies the cinematic anchors on.
        29052, 29053,
    ] {
        if world.data.npc_data.get(id).is_none() {
            let mut t = data::npc_data::default_template(id);
            t.base_hp_max = 100_000.0; // so HP-fraction morph thresholds are meaningful
            world.data.npc_data.insert_for_test(t);
        }
    }
    // Door templates so the instance's copies resolve (closed by default; the
    // crawl opens them).
    for id in DOORS {
        if world.data.door_data.get(id).is_some() {
            continue;
        }
        world.data.door_data.insert_for_test(DoorTemplate {
            id,
            name: "frintezza_door".into(),
            node_x: [-87000; 4],
            node_y: [-141000; 4],
            node_z: -9168,
            height: 150,
            collision_radius: 20,
            check_collision: true,
            x: -87000,
            y: -141000,
            z: -9168,
            hp_max: 100,
            p_def: 0,
            m_def: 0,
            targetable: false,
            show_hp: false,
            open_by_default: false,
            open_method: DoorOpenMethod::None,
            open_time: 0,
            close_time: -1,
            random_time: 0,
            is_wall: false,
        });
    }
    let room = |name: &str| SpawnGroup {
        name: name.to_string(),
        spawn_by_default: false,
        territories: Vec::new(),
        banned_territories: Vec::new(),
        npcs: (0..room_size)
            .map(|_| TemplateSpawn {
                npc_id: TRASH,
                x: -87000,
                y: -141000,
                z: -9168,
                heading: 0,
                count: 1,
                respawn_secs: 0,
                respawn_random_secs: 0,
                in_territory: false,
                parameters: Default::default(),
                minions: Vec::new(),
                spawn_animation: false,
            })
            .collect(),
    };
    world
        .data
        .instance_templates
        .insert_for_test(InstanceTemplate {
            id: frintezza::TEMPLATE_ID,
            name: Some("Last Imperial Tomb".into()),
            max_worlds: 5,
            duration_min: 120,
            empty_destroy_min: 5,
            enter_type: data::instance_data::EnterType::Fixed,
            enter_locations: vec![(-88015, -141153, -9168, 0)],
            conditions: Vec::new(),
            reenter: Vec::new(),
            reenter_type: Default::default(),
            remove_buffs: false,
            is_pvp: false,
            params: Default::default(),
            exit: ExitType::Origin,
            doors: DOORS
                .map(|id| data::instance_data::TemplateDoor {
                    id,
                    open_by_default: None,
                })
                .to_vec(),
            groups: vec![
                SpawnGroup {
                    name: "default".into(),
                    spawn_by_default: true,
                    territories: Vec::new(),
                    banned_territories: Vec::new(),
                    npcs: vec![TemplateSpawn {
                        npc_id: HALL_ALARM,
                        x: -87904,
                        y: -141296,
                        z: -9168,
                        heading: 0,
                        count: 1,
                        respawn_secs: 0,
                        respawn_random_secs: 0,
                        in_territory: false,
                        parameters: Default::default(),
                        minions: Vec::new(),
                        spawn_animation: false,
                    }],
                },
                room("room1"),
                room("room2_part1"),
                room("room2_part2"),
            ],
        });
}

#[test]
fn entry_builds_the_instance_and_spawns_the_alarm() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);

    assert!(
        frintezza::try_enter(&mut world, 100),
        "scroll-holder let in"
    );
    let iid = instance_of(&world, 100);
    assert!(iid >= 1, "player is inside a fresh instance");
    assert_eq!(
        world.instances.get(iid).unwrap().npcs.len(),
        1,
        "the default HALL_ALARM group spawned with the instance"
    );
    assert_eq!(world.instances.status(iid), 0, "crawl starts at status 0");
}

#[test]
fn the_crawl_advances_room_by_room_to_status_4() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    // The alarm falls → status 1, room1 populated.
    frintezza::on_monster_killed(&mut world, 100, 0, HALL_ALARM);
    assert_eq!(world.instances.status(iid), 1, "alarm opened room 1");

    // Each cleared one-mob room advances the status.
    frintezza::on_monster_killed(&mut world, 100, 0, TRASH);
    assert_eq!(
        world.instances.status(iid),
        2,
        "room1 cleared → room2_part1"
    );
    frintezza::on_monster_killed(&mut world, 100, 0, TRASH);
    assert_eq!(
        world.instances.status(iid),
        3,
        "part1 cleared → room2_part2"
    );
    frintezza::on_monster_killed(&mut world, 100, 0, TRASH);
    assert_eq!(
        world.instances.status(iid),
        4,
        "final room cleared → ready for Frintezza"
    );
}

/// Find a spawned room guard (a `TRASH` mob) inside the instance.
fn a_room_guard(world: &World, iid: i32) -> i32 {
    world
        .instances
        .get(iid)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| npc_id_of(world, o) == TRASH)
        .expect("a room guard was spawned")
}

#[test]
fn a_spawned_room_immediately_aggros_the_intruder() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    frintezza::on_monster_killed(&mut world, 100, 0, HALL_ALARM); // spawn room1 + nudge
    let mob = a_room_guard(&world, iid);
    let hate = world
        .objects
        .get_component::<AggroList>(&mob)
        .and_then(|a| a.0.get(&100))
        .map(|h| h.hate)
        .unwrap_or(0.0);
    // Round 6: Java `attackPlayer` — 500 hate on a random living member.
    assert_eq!(hate, 500.0, "the room woke and aggroed the intruder");
}

#[test]
fn crawl_trash_can_drop_a_dewdrop_of_destruction() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    frintezza::on_monster_killed(&mut world, 100, 0, HALL_ALARM); // status 1, a room1 guard
    let mob = a_room_guard(&world, iid);

    // Force the 5% drop roll to hit; the trash kill then drops item 8556.
    world.force_roll(3); // < 5
    frintezza::on_monster_killed(&mut world, 100, mob, TRASH);

    let dropped = world
        .ground_item_regions
        .values()
        .flatten()
        .copied()
        .any(|o| {
            world
                .objects
                .get_component::<GroundItem>(&o)
                .is_some_and(|g| g.item_id == 8556)
        });
    assert!(dropped, "the forced roll dropped a Dewdrop of Destruction");
}

#[test]
fn killing_the_alarm_opens_the_first_room_doors() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    // The instance's door copy starts closed.
    let door = *world.instances.get(iid).unwrap().doors.first().unwrap();
    assert!(
        !world
            .objects
            .get_component::<InstanceDoorOpen>(&door)
            .unwrap()
            .0
    );
    assert_eq!(
        world.objects.get_component::<Door>(&door).unwrap().door_id,
        FIRST_ROOM_DOOR
    );

    // The alarm's death opens FIRST_ROOM_DOORS.
    frintezza::on_monster_killed(&mut world, 100, 0, HALL_ALARM);
    assert!(
        world
            .objects
            .get_component::<InstanceDoorOpen>(&door)
            .unwrap()
            .0,
        "room 1 opened when the alarm fell"
    );
}

#[test]
fn the_intro_freezes_players_then_spawns_the_ensemble_and_hands_control_back() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    let paralyzed = |world: &World| {
        world
            .objects
            .get_component::<AdminFlags>(&100)
            .map(|f| f.paralyzed)
            .unwrap_or(false)
    };

    // The steps mirror Java's `FRINTEZZA_INTRO_START`/`_1`..`_20` one for one.
    // `_2` is the beat that freezes the party and raises Frintezza.
    for step in 0..=2 {
        frintezza::intro::handle_intro_step(&mut world, iid, step);
    }
    assert!(paralyzed(&world), "players are frozen during the cinematic");
    let frintezza_oid = world.instances.get_var(iid, "frintezza") as i32;
    assert!(
        frintezza_oid != 0
            && world
                .objects
                .get_component::<model::npc::Npc>(&frintezza_oid)
                .is_some(),
        "Frintezza is on the field"
    );

    // Run the rest: the camera work, Scarlet, the portraits, the hand-back.
    for step in 3..=20 {
        frintezza::intro::handle_intro_step(&mut world, iid, step);
    }
    let scarlet = world.instances.get_var(iid, "activeScarlet") as i32;
    assert!(
        scarlet != 0
            && world
                .objects
                .get_component::<model::npc::Npc>(&scarlet)
                .is_some(),
        "Scarlet is fightable"
    );
    assert_eq!(
        world.instances.get_var(iid, "fightActive"),
        1,
        "the fight is on"
    );
    assert!(!paralyzed(&world), "control returns to the players");
    // All four portraits and demons were recorded.
    for i in 0..4 {
        assert_ne!(world.instances.get_var(iid, &format!("portrait{i}")), 0);
        assert_ne!(world.instances.get_var(iid, &format!("demon{i}")), 0);
    }
}

/// Drive the crawl + intro so Scarlet1 is on the field, returning `(iid,
/// scarlet1_oid)`.
fn arena_with_scarlet(world: &mut World) -> (i32, i32, UnboundedReceiver<bytes::Bytes>) {
    seed_frintezza(world);
    let rx = ingame_player(world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(world, 100);
    let iid = instance_of(world, 100);
    for step in 0..=20 {
        frintezza::intro::handle_intro_step(world, iid, step);
    }
    let scarlet1 = world.instances.get_var(iid, "activeScarlet") as i32;
    (iid, scarlet1, rx)
}

/// Skill ids of every `MagicSkillUse` in a drained batch.
pub(super) fn cast_ids(pkts: &[Vec<u8>]) -> Vec<i32> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
        .filter_map(|p| {
            let mut r = commons::network::PacketReader::new(&p[1..]);
            r.read_i32()?; // cast bar
            r.read_i32()?; // caster
            r.read_i32()?; // target
            r.read_i32()
        })
        .collect()
}

fn set_hp_fraction(world: &mut World, oid: i32, frac: f64) {
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.cur_hp = v.max_hp as f64 * frac;
    }
}

fn npc_id_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<model::npc::Npc>(&oid)
        .map_or(0, |n| n.npc_id)
}

/// A bare skill for the casts these tests watch.
fn insert_skill(world: &mut World, id: i32, level: i32, cast_range: i32) {
    world.data.skill_data.insert_for_test(Skill {
        id,
        level,
        hit_time: 1000,
        cast_range,
        ..Default::default()
    });
}

fn paralyzed(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.paralyzed)
}

pub(crate) fn invul(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
}

/// Round 6: the morphs as Java runs them — the first a real cast of 5017 and
/// a song; the second freezes everyone, then `SCARLET_SECOND_MORPH_CAMERA_1`
/// .. `_9`: Frintezza's gesture and prelude, the turn to Scarlet, her death
/// by her own hand, the final form (left hand 7903) rising where she fell,
/// and only at `_9` the hand-back and a song.
#[test]
fn scarlet_morphs_at_eighty_then_twenty_percent_into_its_final_form() {
    use data::model::components::combat::Casting;
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, scarlet1, mut arena_rx) = arena_with_scarlet(&mut world);
    assert_eq!(npc_id_of(&world, scarlet1), frintezza::SCARLET1);
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&scarlet1)
            .unwrap()
            .rhand_override,
        Some(8204),
        "FIRST_SCARLET_WEAPON"
    );

    // Above 80 %: no morph.
    set_hp_fraction(&mut world, scarlet1, 0.90);
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    let script_value = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<model::npc::Npc>(&oid)
            .unwrap()
            .script_value
    };
    assert_eq!(
        script_value(&world, scarlet1),
        0,
        "healthy Scarlet has not morphed"
    );

    // Crossing 80 % arms the first morph: a real cast, and a song.
    set_hp_fraction(&mut world, scarlet1, 0.79);
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    assert_eq!(script_value(&world, scarlet1), 1);
    insert_skill(&mut world, 5017, 1, 0);
    drain(&mut arena_rx);
    frintezza::fight::handle_fight_step(&mut world, iid, 1);
    assert!(
        world.objects.has_component::<Casting>(&scarlet1),
        "5017 is cast, not only shown"
    );
    let first = cast_ids(&drain(&mut arena_rx));
    assert!(
        first.contains(&5007),
        "the first morph plays a song: {first:?}"
    );
    world.objects.remove_component::<Casting>(&scarlet1);

    // Crossing 20 %: everyone freezes, and no song yet.
    set_hp_fraction(&mut world, scarlet1, 0.19);
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    drain(&mut arena_rx);
    frintezza::fight::handle_fight_step(&mut world, iid, 2);
    assert!(paralyzed(&world, 100), "the party is frozen");
    assert!(invul(&world, scarlet1) && paralyzed(&world, scarlet1));
    let pkts = drain(&mut arena_rx);
    assert!(
        !cast_ids(&pkts).contains(&5007),
        "the song waits for the end"
    );

    let camera = frintezza::MORPH_CAMERA;
    for (n, shots) in [(1, 2), (2, 1), (3, 1), (4, 2)] {
        frintezza::fight::handle_fight_step(&mut world, iid, camera + n);
        assert_eq!(cameras(&drain(&mut arena_rx)).len(), shots, "_CAMERA_{n}");
    }
    frintezza::fight::handle_fight_step(&mut world, iid, camera + 5);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&scarlet1)
            .is_none_or(|v| v.dead),
        "the first form dies"
    );
    frintezza::fight::handle_fight_step(&mut world, iid, camera + 6);
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&scarlet1)
            .is_none(),
        "and is gone"
    );
    frintezza::fight::handle_fight_step(&mut world, iid, camera + 7);
    let scarlet2 = world.instances.get_var(iid, "activeScarlet") as i32;
    assert_ne!(scarlet2, scarlet1, "a new actor took the field");
    assert_eq!(
        npc_id_of(&world, scarlet2),
        frintezza::SCARLET2,
        "final form"
    );
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&scarlet2)
            .unwrap()
            .lhand_override,
        Some(7903),
        "SECOND_SCARLET_WEAPON"
    );
    assert!(invul(&world, scarlet2));
    frintezza::fight::handle_fight_step(&mut world, iid, camera + 8);
    drain(&mut arena_rx);
    frintezza::fight::handle_fight_step(&mut world, iid, camera + 9);
    assert!(
        !invul(&world, scarlet2),
        "Scarlet2 is killable once control returns"
    );
    assert!(!paralyzed(&world, 100), "the party moves again");
    assert!(
        cast_ids(&drain(&mut arena_rx)).contains(&5007),
        "and Frintezza plays"
    );
}

/// Round 6: one blow from above 80 % to below 20 % arms both morphs, as
/// Java's two separate checks do.
#[test]
fn one_heavy_blow_arms_both_morphs() {
    let (mut world, _tx, _db, _l) = test_world();
    let (_iid, scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    set_hp_fraction(&mut world, scarlet1, 0.10);
    let before = world.scheduler.pending_tasks_for_test();
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    let steps: Vec<u8> = world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .filter(|t| !before.contains(t))
        .filter_map(|t| match t {
            crate::game_loop::scheduler::ScheduledTask::FrintezzaFight { step, .. } => Some(step),
            _ => None,
        })
        .collect();
    assert!(steps.contains(&1) && steps.contains(&2), "{steps:?}");
}

/// Round 6: the second morph cancels the song timer and starts it over, so
/// the older one plays nothing; a song's name goes up as its NpcString.
#[test]
fn the_second_morph_restarts_the_song_clock() {
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, scarlet1, mut arena_rx) = arena_with_scarlet(&mut world);
    let first_due = world.instances.get_var(iid, "songAt");
    world.tick += 100;
    set_hp_fraction(&mut world, scarlet1, 0.79);
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    set_hp_fraction(&mut world, scarlet1, 0.19);
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    frintezza::fight::handle_fight_step(&mut world, iid, 2);
    assert_eq!(world.instances.get_var(iid, "songAt"), first_due + 100);
    world.tick = first_due as u64;
    drain(&mut arena_rx);
    frintezza::fight::handle_song(&mut world, iid);
    assert!(
        !cast_ids(&drain(&mut arena_rx)).contains(&5007),
        "the old timer is stale"
    );
    world.tick = (first_due + 100) as u64;
    world.force_rolls([1]); // the second song: Rondo of Solitude
    frintezza::fight::handle_song(&mut world, iid);
    let pkts = drain(&mut arena_rx);
    assert!(cast_ids(&pkts).contains(&5007), "the new one plays");
    let banner =
        server_packets::ex_show_screen_message_npc_string_effect(1_000_527, 2, 4000, true, &[]);
    assert!(
        pkts.contains(&banner),
        "its name goes up as NpcString 1000527"
    );
}

/// Round 6: Scarlet wakes at `INTRO_20` casting 5004.
#[test]
fn scarlet_wakes_casting_her_intro_skill() {
    use data::model::components::combat::Casting;
    let (mut world, _tx, _db, _l) = test_world();
    insert_skill(&mut world, 5004, 1, 0);
    let (_iid, scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    assert!(world.objects.has_component::<Casting>(&scarlet1));
    assert!(
        world
            .objects
            .get_component::<model::components::stats::Speeds>(&scarlet1)
            .is_some_and(|s| s.running),
        "setRunning"
    );
}

/// Round 6: Java's `getSkillAI` — a target in the skill's reach is kept from
/// one beat to the next while she goes after it, and once within the
/// skill's cast range she stops, casts, and lets the target go.
#[test]
fn scarlet_keeps_her_target_and_follows_it_into_range() {
    use crate::game_loop::space::position::set_position;
    use data::model::components::combat::Casting;
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    world.objects.remove_component::<Casting>(&scarlet1);
    insert_skill(&mut world, 5014, 2, 10);
    let at = world
        .objects
        .get_component::<Position>(&scarlet1)
        .copied()
        .unwrap();
    set_position(&mut world, 100, (at.x + 140, at.y, at.z));
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);

    // 0 < 30: pick; 50/50/50: the plain attack (5014 lv 2); the one candidate.
    world.force_rolls([0, 50, 50, 50, 0]);
    frintezza::scarlet_ai::handle_scarlet_skill(&mut world, iid);
    assert_eq!(
        world.instances.get_var(iid, "scarletTarget"),
        100,
        "a target in 150"
    );
    assert!(
        !world.objects.has_component::<Casting>(&scarlet1),
        "out of cast range"
    );

    // 99: no new pick; the target is kept.
    world.force_rolls([99]);
    frintezza::scarlet_ai::handle_scarlet_skill(&mut world, iid);
    assert_eq!(world.instances.get_var(iid, "scarletTarget"), 100, "kept");

    set_position(&mut world, 100, (at.x + 5, at.y, at.z));
    world.force_rolls([99]);
    frintezza::scarlet_ai::handle_scarlet_skill(&mut world, iid);
    assert!(
        world.objects.has_component::<Casting>(&scarlet1),
        "in range: the cast"
    );
    assert_eq!(
        world.instances.get_var(iid, "scarletTarget"),
        0,
        "and the target is let go"
    );
}

#[test]
fn each_standing_portrait_emits_a_demon_capped_at_the_maximum() {
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, _scarlet1, _arena_rx) = arena_with_scarlet(&mut world);

    // Four intro demons seeded the count; a spawn pass adds one per portrait.
    assert_eq!(world.instances.get_var(iid, "demonCount"), 4);
    frintezza::fight::handle_demon_spawn(&mut world, iid);
    assert_eq!(
        world.instances.get_var(iid, "demonCount"),
        8,
        "each of the four portraits emitted a demon"
    );

    // At the cap, no more spawn.
    world.instances.set_var(iid, "demonCount", 24);
    frintezza::fight::handle_demon_spawn(&mut world, iid);
    assert_eq!(
        world.instances.get_var(iid, "demonCount"),
        24,
        "capped at MAX_DEMONS"
    );
}

#[test]
fn a_downed_portrait_stops_feeding_demons() {
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, _scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    let portrait0 = world.instances.get_var(iid, "portrait0") as i32;

    frintezza::fight::on_portrait_killed(&mut world, 100, portrait0);
    assert_eq!(
        world.instances.get_var(iid, "portrait0"),
        0,
        "its slot is cleared"
    );

    // Only the three survivors emit demons now.
    world.instances.set_var(iid, "demonCount", 0);
    frintezza::fight::handle_demon_spawn(&mut world, iid);
    assert_eq!(
        world.instances.get_var(iid, "demonCount"),
        3,
        "three portraits left → three demons"
    );
}

#[test]
fn the_dewdrop_of_destruction_makes_a_portrait_suicide() {
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, _scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    let portrait0 = world.instances.get_var(iid, "portrait0") as i32;

    // A normal skill seen does nothing; the Dewdrop (2276) seen kills it
    // (Java `onSkillSee`, whatever the cast's target).
    let id = crate::game_loop::npc::npc_id_of(&world, portrait0).unwrap();
    crate::game_loop::quests::notify_skill_see(&mut world, 100, portrait0, id, 1234, 1, &[], false);
    assert!(
        !world
            .objects
            .get_component::<Vitals>(&portrait0)
            .unwrap()
            .dead
    );
    crate::game_loop::quests::notify_skill_see(&mut world, 100, portrait0, id, 2276, 1, &[], false);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&portrait0)
            .unwrap()
            .dead,
        "the Dewdrop made the portrait suicide"
    );
}

#[test]
fn a_slain_demon_frees_a_slot_under_the_cap() {
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, _scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    world.instances.set_var(iid, "demonCount", 10);
    frintezza::fight::on_demon_killed(&mut world, 100);
    assert_eq!(world.instances.get_var(iid, "demonCount"), 9);
}

#[test]
fn scarlet_wakes_its_skill_ai_when_struck_and_stops_it_when_slain() {
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, scarlet1, _arena_rx) = arena_with_scarlet(&mut world);
    assert_eq!(
        world.instances.get_var(iid, "scarletAi"),
        0,
        "dormant at first"
    );

    // The first blow arms the skill AI (Java's ATTACK/RANDOM_TARGET timers).
    frintezza::fight::on_scarlet_attack(&mut world, scarlet1, frintezza::SCARLET1);
    assert_eq!(world.instances.get_var(iid, "scarletAi"), 1, "AI armed");

    // Once Scarlet is dead, the tick shuts the AI down.
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&scarlet1) {
        v.dead = true;
    }
    frintezza::scarlet_ai::handle_scarlet_skill(&mut world, iid);
    assert_eq!(
        world.instances.get_var(iid, "scarletAi"),
        0,
        "the AI stops when Scarlet falls"
    );
}

/// Java's `getRndSkills`: a chain of rolls per form, each taken only when the
/// one before it missed. The final form's two ranged skills are out of the
/// chain for a minute after either.
#[test]
fn scarlets_rolls_pick_her_daemon_skill() {
    use frintezza::{SCARLET1, SCARLET2};
    let (mut world, _tx, _db, _l) = test_world();
    let (iid, _s, _arena_rx) = arena_with_scarlet(&mut world);
    let pick = |world: &mut World, form: i32, rolls: &[i32]| {
        world.clear_forced_rolls();
        world.force_rolls(rolls.iter().copied());
        let skill = frintezza::scarlet_ai::pick_daemon_skill(world, iid, form);
        assert_eq!(world.forced_rolls_len(), 0, "{form}: {rolls:?}");
        skill
    };

    let first_form: [(&[i32], (i32, i32)); 4] = [
        (&[9], (5015, 2)),
        (&[10, 9], (5015, 5)),
        (&[10, 10, 1], (5016, 1)),
        (&[10, 10, 2], (5014, 2)),
    ];
    for (rolls, skill) in first_form {
        assert_eq!(pick(&mut world, SCARLET1, rolls), skill, "{rolls:?}");
    }

    world.tick = 10_000;
    let final_form: [(&[i32], (i32, i32)); 7] = [
        (&[9], (5015, 3)),
        (&[10, 9], (5015, 6)),
        (&[10, 10, 9], (5015, 2)),
        (&[10, 10, 10, 9], (5019, 1)),
        (&[10, 10, 10, 10, 9], (5018, 1)),
        (&[10, 10, 10, 10, 10, 1], (5016, 1)),
        (&[10, 10, 10, 10, 10, 2], (5014, 3)),
    ];
    for (rolls, skill) in final_form {
        world.instances.set_var(iid, "scarletRanged", 0);
        assert_eq!(pick(&mut world, SCARLET2, rolls), skill, "{rolls:?}");
    }

    // Field or morph, the other waits a minute with it: the fourth roll is
    // the yoke's meanwhile.
    for ranged in [&[10, 10, 10, 9][..], &[10, 10, 10, 10, 9]] {
        world.tick = 10_000;
        world.instances.set_var(iid, "scarletRanged", 0);
        pick(&mut world, SCARLET2, ranged);
        world.tick = 10_599;
        assert_eq!(pick(&mut world, SCARLET2, &[10, 10, 10, 1]), (5016, 1));
        world.tick = 10_600;
        assert_eq!(pick(&mut world, SCARLET2, &[10, 10, 10, 9]), (5019, 1));
    }
}

/// Round 6: the finish as Java runs it — the portraits and demons die at
/// once and the instance is set to close; then `FINISH_CAMERA_1` .. `_5`:
/// Frintezza dies (not removed) at `_2`, and the doors open at `_5`.
#[test]
fn killing_the_final_form_runs_the_finish_cinematic() {
    let (mut world, _tx, _db, _l) = test_world();
    // Java's `DefaultFinishTime`, so the instance outlives the cinematic.
    world.cfg.general.instance_finish_time_min = 5;
    let (iid, _scarlet1, mut arena_rx) = arena_with_scarlet(&mut world);
    let frintezza_oid = world.instances.get_var(iid, "frintezza") as i32;
    let portraits: Vec<i32> = (0..4)
        .map(|i| world.instances.get_var(iid, &format!("portrait{i}")) as i32)
        .collect();
    let demons = |world: &World| {
        [29050, 29051]
            .map(|id| alive(world, iid, id).len())
            .iter()
            .sum::<usize>()
    };
    assert_eq!(demons(&world), 4, "the intro's demons");
    let doors = |world: &World| DOORS.map(|door| door_open(world, iid, door));

    // Player 100 (inside the instance) lands the killing blow on Scarlet2.
    frintezza::fight::on_scarlet_killed(&mut world, 100);
    assert_eq!(world.instances.get_var(iid, "fightActive"), 0);
    assert_eq!(
        world.instances.get_var(iid, "cleared"),
        0,
        "cinematic pending"
    );
    for portrait in portraits {
        assert!(
            world
                .objects
                .get_component::<Vitals>(&portrait)
                .is_none_or(|v| v.dead),
            "killPortraitsAndDemons"
        );
    }
    assert_eq!(demons(&world), 0, "the demons die with her");
    assert!(
        world.instances.get(iid).unwrap().end_tick.is_some(),
        "finishInstance"
    );
    assert!(
        world
            .objects
            .get_component::<Vitals>(&frintezza_oid)
            .is_some_and(|v| !v.dead),
        "Frintezza still stands during the opening shot"
    );

    drain(&mut arena_rx);
    frintezza::fight::handle_finish_step(&mut world, iid, 0);
    assert_eq!(cameras(&drain(&mut arena_rx)).len(), 2, "_CAMERA_1");
    frintezza::fight::handle_finish_step(&mut world, iid, 1);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&frintezza_oid)
            .is_none_or(|v| v.dead),
        "Frintezza fell with its guardian"
    );
    for (step, shots) in [(2, 2), (3, 1)] {
        frintezza::fight::handle_finish_step(&mut world, iid, step);
        assert_eq!(cameras(&drain(&mut arena_rx)).len(), shots, "step {step}");
    }
    assert_eq!(doors(&world), [false; 4], "shut until the last shot");
    frintezza::fight::handle_finish_step(&mut world, iid, 4);
    assert_eq!(doors(&world), [true; 4], "every group of doors opens");
    assert_eq!(
        world.instances.get_var(iid, "cleared"),
        1,
        "encounter cleared"
    );
}

#[test]
fn a_room_advances_only_once_every_mob_is_dead() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza_rooms(&mut world, 3); // three mobs per room
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    frintezza::on_monster_killed(&mut world, 100, 0, HALL_ALARM); // → status 1, room1 (3 mobs)

    // The first two kills leave two/one mobs standing → still status 1.
    frintezza::on_monster_killed(&mut world, 100, 0, TRASH);
    assert_eq!(world.instances.status(iid), 1, "two mobs left");
    frintezza::on_monster_killed(&mut world, 100, 0, TRASH);
    assert_eq!(world.instances.status(iid), 1, "one mob left");
    // The third clears the room → advance.
    frintezza::on_monster_killed(&mut world, 100, 0, TRASH);
    assert_eq!(world.instances.status(iid), 2, "room cleared → advance");
}

/// Every `SpecialCamera` in a drained batch, as
/// `(target_oid, force, angle1, angle2, time, duration)` — the six fields the
/// choreography is actually written in terms of.
fn cameras(pkts: &[Vec<u8>]) -> Vec<(i32, i32, i32, i32, i32, i32)> {
    // Opcode plus the eleven ints the wire carries.
    const CAMERA_LEN: usize = 1 + 11 * 4;
    pkts.iter()
        .filter(|p| p[0] == 0xD6 && p.len() >= CAMERA_LEN)
        .map(|p| {
            let rd = |i: usize| i32::from_le_bytes(p[1 + i * 4..5 + i * 4].try_into().unwrap());
            (rd(0), rd(1), rd(2), rd(3), rd(4), rd(5))
        })
        .collect()
}

/// **The heart of the cinematic.** Java's intro fires 34 `SpecialCamera` shots
/// off five invisible dummy actors; the port used to send two and skip the
/// dummies entirely, so the camera sat on Frintezza throughout.
///
/// The assertion that matters is the **duration**, the fifth number a shot is
/// written with: a 0 there and the client would cut the shot instantly. The
/// numbers after it keep their places too (F232): every shot is wide-screen.
#[test]
fn the_intro_plays_its_full_camera_choreography_off_the_dummies() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);

    for step in 0..=2 {
        frintezza::intro::handle_intro_step(&mut world, iid, step);
    }
    // The camera anchors exist. Without them the shots have nothing to hang off.
    for key in [
        "frintezzaDummy",
        "overheadDummy",
        "portraitDummy1",
        "portraitDummy3",
        "scarletDummy",
    ] {
        assert_ne!(
            world.instances.get_var(iid, key),
            0,
            "{key} was spawned for the cinematic"
        );
    }
    let overhead = world.instances.get_var(iid, "overheadDummy") as i32;

    // INTRO_2's own two shots, both anchored on the overhead dummy. The second
    // is the order's witness: written `(…, 6500, 7000, 0, …)`, it must reach the
    // wire as time 6500 / duration 7000, not duration 0.
    let pkts = drain(&mut rx);
    for shot in pkts.iter().filter(|p| p[0] == 0xD6) {
        let wide = i32::from_le_bytes(shot[1 + 8 * 4..5 + 8 * 4].try_into().unwrap());
        assert_eq!(wide, 1, "F232");
    }
    let shots = cameras(&pkts);
    assert!(
        shots.contains(&(overhead, 0, 75, 89, 0, 100)),
        "the snap-in shot, duration 100 (its `range` argument): {shots:?}"
    );
    assert!(
        shots.contains(&(overhead, 300, 90, 10, 6500, 7000)),
        "the 7 s hold — a 0 here means the order was missed: {shots:?}"
    );

    // Run the rest, counting per step against Java's own tally. Written out
    // rather than as a total so a shot moving between beats is caught too.
    // `_8` is two because `sendPacketX` sends one of its pair to each player,
    // twice; `_6`, `_7`, `_19` and `_20` carry no camera at all.
    let expected: [(u8, usize); 18] = [
        (3, 1),
        (4, 1),
        (5, 2),
        (6, 0),
        (7, 0),
        (8, 2),
        (9, 2),
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 1),
        (15, 2),
        (16, 1),
        (17, 1),
        (18, 1),
        (19, 0),
        (20, 0),
    ];
    for (step, want) in expected {
        frintezza::intro::handle_intro_step(&mut world, iid, step);
        let got = cameras(&drain(&mut rx)).len();
        assert_eq!(got, want, "INTRO_{step} fires {want} camera shot(s)");
    }

    // The dummies are cleaned up as their last shot lands — Java deletes each
    // one explicitly, and a leftover invisible NPC would linger in the arena.
    for key in [
        "frintezzaDummy",
        "portraitDummy1",
        "portraitDummy3",
        "overheadDummy",
        "scarletDummy",
    ] {
        assert_eq!(
            world.instances.get_var(iid, key),
            0,
            "{key} was deleted once its shots were done"
        );
    }
}

/// The Hall Keeper Patrols (18332) are room 1's: their deaths count, or the
/// room could never be cleared, and the Guide and the cube show their own
/// pages rather than acting on the click.
#[test]
fn the_tomb_script_hears_the_patrols_and_leaves_the_pages_alone() {
    let world = test_world().0;
    let hears = |id: i32| {
        world
            .quests
            .kill_quests(id)
            .iter()
            .any(|s| s.name() == "LastImperialTomb")
    };
    assert!(hears(18332), "a patrol's death advances the room");
    assert!(world.quests.first_talk_quests(frintezza::GUIDE).is_empty());
    assert!(world.quests.first_talk_quests(frintezza::CUBE).is_empty());
}

/// A first entry takes every Dewdrop of Destruction carried in.
#[test]
fn a_first_entry_gives_up_the_dewdrops_carried_in() {
    let (mut world, _tx, _db, _l) = test_world();
    seed_frintezza(&mut world);
    let _rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
    give_item(&mut world, 100, 700_001, 8556, 3);
    frintezza::try_enter(&mut world, 100);
    let iid = instance_of(&world, 100);
    crate::game_loop::quests::dispatch::notify_instance_enter(&mut world, 100, iid, true);
    assert_eq!(inv_count(&world, 8556), 0);
}
