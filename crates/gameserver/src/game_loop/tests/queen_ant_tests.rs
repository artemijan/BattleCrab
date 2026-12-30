//! Queen Ant — the larva and the nurse rotation.

use super::*;
use crate::game_loop::npc::bosses::queen_ant;

use crate::game_loop::npc::bosses::queen_ant::{LARVA, NURSE, QUEEN};

const QUEEN_OID: i32 = NPC_OID + 70;
/// Both heal skills are "Recovery"; the larva gets either, the Queen only 4020.
const HEAL1: i32 = 4020;
const HEAL2: i32 = 4024;

fn queen_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, kind, hp) in [
        (QUEEN, "GrandBoss", 100_000.0),
        (LARVA, "Monster", 50_000.0),
        (NURSE, "Monster", 5_000.0),
    ] {
        register_npc_vitals(&mut world, id, kind, 40, hp, 10_000.0);
    }
    for id in [HEAL1, HEAL2] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            magic_type: 1,
            effects: vec![model::skill::effects::SkillEffect::Heal { power: 1000.0 }],
            ..Default::default()
        });
    }
    (world, db, l)
}

fn spawn_nurse(world: &mut World, oid: i32, master: i32) {
    add_test_npc(world, oid, NURSE, "Monster", 40, 20, 0, 0);
    world
        .objects
        .add_components(&oid, crate::game_loop::npc::minions::MinionOf(master));
    let v = world.vitals_mut(oid);
    (v.max_mp, v.cur_mp) = (10_000, 10_000.0);
}

/// `add_test_npc` gives every NPC 100 HP regardless of its template, so a test
/// that sets an absolute `cur_hp` can silently set it **above** max — which
/// reads as "not wounded" and makes the whole assertion vacuous. Wound by
/// fraction instead.
fn wound_to_half(world: &mut World, oid: i32) -> f64 {
    let v = world.vitals_mut(oid);
    v.cur_hp = v.max_hp as f64 / 2.0;
    v.cur_hp
}

/// Regression: the Queen must bring her **escort** — Java `spawnMinions
/// ("Privates")` = six nurses + eight royal guards. The grand-boss spawn path
/// skips a leader's `<minions>`, so without the script hook she stood alone
/// (the "only guards, no Queen fight" bug).
#[test]
fn the_queen_spawns_her_nurses_and_royal_guards() {
    const ROYAL_GUARD: i32 = 29005;
    let (mut world, _db, _l) = queen_world();
    // Declare the Queen's Privates and register the guard template.
    let mut queen = data::npc_data::default_template(QUEEN);
    queen.type_name = "GrandBoss".into();
    queen.base_hp_max = 100_000.0;
    queen.minions = vec![
        data::npc_data::MinionHolder {
            npc_id: NURSE,
            count: 6,
            group: "Privates".into(),
        },
        data::npc_data::MinionHolder {
            npc_id: ROYAL_GUARD,
            count: 8,
            group: "Privates".into(),
        },
    ];
    world.data.npc_data.insert_for_test(queen);
    let mut guard = data::npc_data::default_template(ROYAL_GUARD);
    guard.type_name = "Monster".into();
    guard.base_hp_max = 5_000.0;
    world.data.npc_data.insert_for_test(guard);

    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    queen_ant::on_queen_spawned(&mut world, QUEEN_OID);

    assert_eq!(npc_count(&mut world, NURSE), 6, "six nurses at her side");
    assert_eq!(npc_count(&mut world, ROYAL_GUARD), 8, "eight royal guards");

    // The nurses are the Queen's minions, so the heal rotation finds them.
    let a_nurse = find_npc_object_id(&mut world, NURSE).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<crate::game_loop::npc::minions::MinionOf>(&a_nurse)
            .map(|m| m.0),
        Some(QUEEN_OID),
        "the nurses belong to the Queen"
    );
}

/// **The larva takes priority.** With both wounded, the nurses heal the larva
/// and the Queen goes untended — which is the fight: leave the larva up and
/// you are fighting a Queen whose healers are busy. Killing it turns them to
/// the Queen. A nurse belonging to a *different* master is not part of this
/// rotation — the lookup is by master, not by npc id.
#[test]
fn her_own_nurses_heal_the_larva_first_and_then_the_queen() {
    let (mut world, _db, _l) = queen_world();
    // At home, where the leash leaves her be.
    let (x, y, z) = queen_ant::QUEEN_HOME;
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, x, y, z);
    queen_ant::on_queen_spawned(&mut world, QUEEN_OID); // starts the 1 s beat
    let larva = find_npc_object_id(&mut world, LARVA).unwrap();
    let queen_hp = wound_to_half(&mut world, QUEEN_OID);
    let larva_hp = wound_to_half(&mut world, larva);
    let both = |world: &World| (hp(world, larva), hp(world, QUEEN_OID));

    spawn_nurse(&mut world, QUEEN_OID + 500, QUEEN_OID + 999);
    advance_ticks(&mut world, 60);
    assert_eq!(both(&world), (larva_hp, queen_hp), "not her nurse, no heal");

    spawn_nurse(&mut world, QUEEN_OID + 501, QUEEN_OID);
    advance_ticks(&mut world, 60);
    let (larva_now, queen_now) = both(&world);
    assert!(larva_now > larva_hp, "the larva was healed");
    assert_eq!(queen_now, queen_hp, "and the Queen was not");

    mark_dead(&mut world, larva);
    advance_ticks(&mut world, 60);
    assert!(hp(&world, QUEEN_OID) > queen_hp, "the nurses turned to her");
}

/// The larva is rooted but mortal: Salvation's `onSpawn` is
/// `setImmobilized(true)` and `setUndying(false)`.
#[test]
fn the_larva_is_immobilized_but_can_be_killed() {
    let (mut world, _db, _l) = queen_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    queen_ant::on_queen_spawned(&mut world, QUEEN_OID);
    let larva = find_npc_object_id(&mut world, LARVA).unwrap();
    assert!(
        abnormal::is_movement_disabled(&world, larva),
        "the larva cannot move"
    );
    assert!(
        !world
            .objects
            .get_component::<AdminFlags>(&larva)
            .is_some_and(|f| f.undying),
        "the larva can be killed"
    );
}

/// Her nurses come back ten seconds after they fall and her royal guards
/// in 280-319 s, sooner than the five-minute raid-minion default.
#[test]
fn her_nurses_and_guards_return_on_her_own_clock() {
    let (mut world, _db, _l) = queen_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    assert_eq!(
        queen_ant::minion_respawn_ms(&world, QUEEN_OID, NURSE),
        Some(10_000)
    );
    world.force_roll(39);
    assert_eq!(
        queen_ant::minion_respawn_ms(&world, QUEEN_OID, 29005),
        Some(319_000)
    );
    assert_eq!(queen_ant::minion_respawn_ms(&world, QUEEN_OID, 12077), None);
}

/// Whoever stands in the nest when she appears is sent out to one of its
/// exits, and nobody else; one time in three she rears up on her 10 s beat.
#[test]
fn she_clears_her_nest_and_rears_up() {
    const INSIDE: i32 = 100;
    const WITNESS: i32 = 101;
    /// Outside the nest, but close enough to see her.
    const BY_THE_NEST: (i32, i32, i32) = (-19_500, 181_000, -5_700);
    let (mut world, _db, _l) = queen_world();
    world.data.zone_data.insert(data::zone_data::Zone {
        id: queen_ant::NEST_ZONE,
        name: "nest".into(),
        sayune_map_id: -1,
        ..test_zone(
            data::zone_data::ZoneKind::Script,
            Territory {
                form: data::spawn_data::ZoneForm::Cuboid {
                    x1: -23_000,
                    x2: -20_000,
                    y1: 180_000,
                    y2: 183_000,
                },
                min_z: -7_000,
                max_z: -5_000,
            },
        )
    });
    let _inside_rx = ingame_player(&mut world, 1, INSIDE, -21_000, 181_000, -5_700);
    let mut rx = ingame_player(
        &mut world,
        2,
        WITNESS,
        BY_THE_NEST.0,
        BY_THE_NEST.1,
        BY_THE_NEST.2,
    );
    add_test_npc(
        &mut world,
        QUEEN_OID,
        QUEEN,
        "GrandBoss",
        40,
        -21_610,
        181_594,
        -5_734,
    );
    // 50 is past the first exit's 33 in 100, then 10 picks the second.
    world.force_rolls([50, 10]);
    queen_ant::on_queen_spawned(&mut world, QUEEN_OID);
    let (x, y, _) = at(&world, INSIDE);
    assert_eq!((x, y), (-17_928, 180_912), "sent to the second exit");
    assert_eq!(
        at(&world, WITNESS),
        BY_THE_NEST,
        "a player outside the nest stays"
    );
    drain(&mut rx);

    world.force_rolls([0, 1]);
    queen_ant::handle_action(&mut world, QUEEN_OID);
    let social: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == network::server_packets::opcodes::SOCIAL_ACTION)
        .collect();
    assert_eq!(social.len(), 1, "she rears up");
    world.force_roll(2);
    queen_ant::handle_action(&mut world, QUEEN_OID);
    assert!(
        drain(&mut rx)
            .iter()
            .all(|p| p[0] != network::server_packets::opcodes::SOCIAL_ACTION),
        "two times in three she does not"
    );
}

/// When the Queen dies, her immortal larva is finally removed with her.
#[test]
fn the_larva_is_removed_when_the_queen_dies() {
    let (mut world, _db, _l) = queen_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    queen_ant::on_queen_spawned(&mut world, QUEEN_OID);
    assert!(
        find_npc_object_id(&mut world, LARVA).is_some(),
        "larva out during the fight"
    );

    queen_ant::on_queen_killed(&mut world);
    assert!(
        find_npc_object_id(&mut world, LARVA).is_none(),
        "the larva fell with its mistress"
    );
}

/// Drag the Queen far from home and the leash check drops her hate (and sends
/// her back); keep her near and it leaves her alone.
#[test]
fn the_leash_resets_a_dragged_queen() {
    use data::model::npc::AggroList;

    let has_hate = |world: &World, oid: i32| !world.comp::<AggroList>(oid).0.is_empty();

    // Far from home (0,0,0 vs ~-21610,181594): the leash fires.
    let (mut world, _db, _l) = queen_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    add_hate(&mut world, QUEEN_OID, 500, 100.0, 0.0);
    queen_ant::handle_distance_check(&mut world, QUEEN_OID);
    assert!(
        !has_hate(&world, QUEEN_OID),
        "a dragged Queen drops her hate"
    );

    // At home: the leash leaves her be.
    let (mut world, _db, _l) = queen_world();
    add_test_npc(
        &mut world,
        QUEEN_OID,
        QUEEN,
        "GrandBoss",
        40,
        -21610,
        181594,
        -5734,
    );
    add_hate(&mut world, QUEEN_OID, 500, 100.0, 0.0);
    queen_ant::handle_distance_check(&mut world, QUEEN_OID);
    assert!(
        has_hate(&world, QUEEN_OID),
        "a Queen at home keeps fighting"
    );
}

/// A dead Queen ends the beat rather than rescheduling forever.
#[test]
fn the_heal_beat_stops_when_the_queen_dies() {
    let (mut world, _db, _l) = queen_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    world.vitals_mut(QUEEN_OID).dead = true;

    let before = world.scheduler.len();
    queen_ant::handle_heal_tick(&mut world, QUEEN_OID);
    assert_eq!(world.scheduler.len(), before, "nothing rescheduled");
}

/// `OnAttackableFactionCall`'s Queen Ant listener: a nurse recruited by a
/// faction call heals the hurt caller at once (Recovery 4020) and ignores a
/// caller at full health — the opportunistic heal on top of the periodic
/// rotation.
#[test]
fn nurse_faction_call_heals_the_hurt_caller() {
    use data::model::components::combat::Casting;

    let (mut world, _db, _l) = queen_world();
    let queen = NPC_OID;
    add_test_npc(&mut world, queen, QUEEN, "GrandBoss", 40, 0, 0, 0);
    let nurse = NPC_OID + 1;
    spawn_nurse(&mut world, nurse, queen);
    let _rx = ingame_caster(&mut world, 1, 3001, 200, 0);

    // Caller at full HP: the listener does nothing.
    ai::on_faction_call_script_for_test(&mut world, nurse, queen, 3001);
    assert!(
        !world.objects.has_component::<Casting>(&nurse),
        "a healthy caller gets no heal"
    );

    // Wound the queen: the recruited nurse opens with Recovery.
    wound_to_half(&mut world, queen);
    ai::on_faction_call_script_for_test(&mut world, nurse, queen, 3001);
    assert!(
        world.objects.has_component::<Casting>(&nurse),
        "the faction-called nurse heals the hurt queen"
    );
}

/// Round 6: Java `onAggroRangeEnter` — a player more than 8 levels above one of
/// her NPCs who walks into its range is cursed one time in four (a fighter is
/// petrified by 4515, a mage silenced by 4215), and the NPC stops hating them
/// either way.
#[test]
fn an_overlevelled_player_entering_her_range_is_cursed_by_class() {
    use crate::game_loop::skills::abnormal::has_buff;
    const PLAYER: i32 = 9960;
    // Human Fighter before the Queen, Human Mystic before a nurse.
    for (class_id, npc_id, curse, other) in [(0, QUEEN, 4515, 4215), (10, NURSE, 4215, 4515)] {
        let (mut world, _db, _l) = queen_world();
        for id in [4215, 4515] {
            world.data.skill_data.insert_for_test(Skill {
                id,
                abnormal_time: 120,
                abnormal_type: format!("CURSE_{id}"),
                effects: vec![model::skill::effects::SkillEffect::BlockActions {
                    allowed_skills: vec![],
                }],
                ..Default::default()
            });
        }
        let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
        world.player_mut(PLAYER).class_id = class_id;
        add_test_npc(&mut world, QUEEN_OID, npc_id, "Monster", 40, 60, 0, 0);
        let enter = |world: &mut World| {
            queen_ant::on_aggro_range_enter(world, QUEEN_OID, npc_id, PLAYER);
        };

        // Exactly 8 above: nothing, not even a roll.
        world.player_mut(PLAYER).level = 48;
        add_hate(&mut world, QUEEN_OID, PLAYER, 1.0, 0.0);
        enter(&mut world);
        assert_eq!(
            hate_on(&world, QUEEN_OID, PLAYER),
            1.0,
            "{curse}: 48 vs 40 is not cursed"
        );

        // Nine above, the 1-in-4 misses: no curse, but the hate is dropped.
        world.player_mut(PLAYER).level = 49;
        world.force_rolls([1]);
        enter(&mut world);
        assert!(!has_buff(&world, PLAYER, curse), "{curse}: missed");
        assert_eq!(
            hate_on(&world, QUEEN_OID, PLAYER),
            0.0,
            "{curse}: stopHating either way"
        );

        // The roll lands.
        world.force_rolls([0]);
        enter(&mut world);
        assert!(has_buff(&world, PLAYER, curse), "class {class_id}: {curse}");
        assert!(!has_buff(&world, PLAYER, other), "class {class_id}");

        // Already carrying it: no second roll is taken.
        world.force_rolls([0]);
        enter(&mut world);
        assert_eq!(
            world.forced_rolls_len(),
            1,
            "{curse}: the abnormal check comes first"
        );
    }
}
