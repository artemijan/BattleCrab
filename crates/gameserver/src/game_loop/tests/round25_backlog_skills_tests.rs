//! Round 25 backlog: skills and effects
//! (`docs/salvation/parity-audit-2026-12-24-round25-backlog-skills.md`).

use super::*;

use crate::data::item_data::kinds::WeaponType;
use crate::model::PlayerIntent;
use crate::model::components::combat::{Casting, Intent};
use crate::model::components::player::AutoUseSettings;
use crate::model::components::space::{Collision, Position};
use crate::model::components::stats::Speeds;
use crate::model::components::summons::{ServitorOf, SummonRef};

const PLAYER: i32 = 3001;
const LEADER: i32 = 3002;
const MOB: i32 = NPC_OID;
const SUMMON: i32 = NPC_OID + 1;

fn servitor_of(owner: i32) -> ServitorOf {
    ServitorOf {
        owner_object_id: owner,
        reference_skill: 0,
        expires_at_tick: u64::MAX,
        life_time_secs: 0,
        following: true,
        defending: false,
        consume_item_id: 0,
        consume_item_count: 0,
        next_consume_tick: u64::MAX,
        summon_points: 0,
    }
}

/// A servitor for `PLAYER`, linked both ways.
fn give_servitor(world: &mut World, npc_id: i32) {
    add_test_npc(world, SUMMON, npc_id, "Servitor", 40, 50, 0, 0);
    world.objects.add_components(&SUMMON, servitor_of(PLAYER));
    world.objects.add_components(
        &PLAYER,
        SummonRef {
            servitors: vec![SUMMON],
            pet: None,
        },
    );
}

// --- findFistsWeaponItem -----------------------------------------------------

/// A bare-handed player's `getAttackType()` is its fist template's type,
/// NONE (the fist XML names no `weapon_type`); an NPC keeps its template's.
#[test]
fn a_bare_handed_player_attacks_as_none() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, MOB, 90_001, "Monster", 10, 100, 0, 0);
    assert_eq!(
        crate::game_loop::combat::ranged::attack_type(&world, PLAYER),
        WeaponType::None
    );
    assert_eq!(
        crate::game_loop::combat::ranged::attack_type(&world, MOB),
        WeaponType::Fist
    );
}

/// `setFistsWeaponItem(findFistsWeaponItem(activeClassId))` runs once at
/// restore: a later class change keeps the login class's fist.
#[test]
fn the_fist_stays_the_login_classs() {
    let (world, ..) = test_world();
    let mut chr = dummy_char(PLAYER, "Shaman");
    chr.class_id = 0x31; // Orc Shaman
    let mut bundle = Player::from_char(&world.data, &chr);
    assert_eq!(bundle.player.fists_item_id(), 252, "Orc Shaman Fist");
    bundle.player.class_id = 0x00;
    assert_eq!(
        bundle.player.fists_item_id(),
        252,
        "not the new class's 246"
    );
}

// --- SwampZone on summons -----------------------------------------------------

/// `SpeedFinalizer` scales a playable's base speed by the swamp's move bonus:
/// a servitor's recompute now reads its own swamp multiplier.
#[test]
fn a_summon_in_a_swamp_is_slowed() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_servitor(&mut world, 90_002);
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(&mut world, SUMMON);
    let boost = world.data.combat_caps.run_spd_boost;
    let speed = |world: &World| {
        world
            .objects
            .get_component::<Speeds>(&SUMMON)
            .unwrap()
            .run_spd
    };
    let dry = speed(&world);
    assert!(dry > boost, "{dry}");

    world
        .objects
        .get_component_mut::<Speeds>(&SUMMON)
        .unwrap()
        .swamp_multiplier = 0.5;
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(&mut world, SUMMON);
    let wet = speed(&world);
    assert!(
        ((wet - boost) * 2.0 - (dry - boost)).abs() < 1e-6,
        "{dry} → {wet}"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&SUMMON)
            .unwrap()
            .swamp_multiplier,
        0.5,
        "the multiplier survives the recompute"
    );
}

// --- Auto play: FOLLOW on the leader ------------------------------------------

fn auto_play_world() -> World {
    let (mut world, ..) = test_world();
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    world.cfg.auto_play.assist_leader = true;
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, LEADER, 300, 0, 0);
    make_party(&mut world, &[LEADER, PLAYER], LootRule::FindersKeepers);
    let mut s = crate::game_loop::automation::play::settings(&world, PLAYER).unwrap();
    s.active = true;
    world.objects.add_components(&PLAYER, s);
    world
}

/// With nothing to assist on, an assisting member follows the leader.
#[test]
fn auto_play_follows_a_leader_with_no_target() {
    let mut world = auto_play_world();
    crate::game_loop::automation::play::tick(&mut world);
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&PLAYER),
            Some(Intent(PlayerIntent::Follow {
                target_object_id: LEADER
            }))
        ),
        "{:?}",
        world.objects.get_component::<Intent>(&PLAYER)
    );
}

/// Out of twice `AltPartyRange`, nothing happens.
#[test]
fn auto_play_ignores_a_far_leader() {
    let mut world = auto_play_world();
    world
        .objects
        .get_component_mut::<Position>(&LEADER)
        .unwrap()
        .x = world.cfg.character.alt_party_range * 2 + 100;
    crate::game_loop::automation::play::tick(&mut world);
    assert!(!matches!(
        world.objects.get_component::<Intent>(&PLAYER),
        Some(Intent(PlayerIntent::Follow { .. }))
    ));
}

// --- Auto use: servitor skills ------------------------------------------------

const SERVITOR_BUFF: i32 = 4_700;

fn servitor_buff_world() -> World {
    let (mut world, ..) = test_world();
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    world.cfg.auto_play.skill = true;
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.data.skill_data.insert_for_test(Skill {
        id: SERVITOR_BUFF,
        level: 1,
        name: "Servitor Blessing".into(),
        target_type: TargetType::Self_,
        operate_code: "A2".into(),
        hit_time: 1000,
        ..Default::default()
    });
    register_npc_vitals(&mut world, 90_003, "Servitor", 40, 100.0, 50.0);
    let mut t = world.data.npc_data.get(90_003).unwrap().clone();
    t.skill_list = vec![(SERVITOR_BUFF, 1)];
    world.data.npc_data.insert_for_test(t);
    give_servitor(&mut world, 90_003);
    let mut s = crate::game_loop::automation::play::settings(&world, PLAYER).unwrap();
    s.active = true;
    world.objects.add_components(&PLAYER, s);
    world
}

/// A buff the player does not know but its servitor does is cast by the
/// servitor, on itself.
#[test]
fn auto_use_casts_a_servitors_buff() {
    let mut world = servitor_buff_world();
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            buffs: vec![SERVITOR_BUFF],
            ..Default::default()
        },
    );
    crate::game_loop::automation::use_items::tick(&mut world);
    assert!(
        world.objects.has_component::<Casting>(&SUMMON),
        "the servitor casts"
    );
    assert!(!world.objects.has_component::<Casting>(&PLAYER));
    assert_eq!(
        crate::game_loop::automation::use_items::settings(&world, PLAYER).buffs,
        vec![SERVITOR_BUFF],
        "kept, not forgotten"
    );
}

/// The `.playskills` page lists the servitor's skills, so a press files one.
#[test]
fn the_skill_page_lists_servitor_skills() {
    let mut world = servitor_buff_world();
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SAY2],
            say2_body(&format!(".playskills 1 {SERVITOR_BUFF}"), 0, None),
        ]
        .concat(),
    );
    assert_eq!(
        crate::game_loop::automation::use_items::settings(&world, PLAYER).buffs,
        vec![SERVITOR_BUFF]
    );
}

// --- NPC transforms -----------------------------------------------------------

fn transform_world() -> World {
    let (mut world, ..) = test_world();
    world.data.transforms = crate::data::TransformData::load_from(crate::data::DIST_GAME).into();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    // The template's collision matches the fixture's spawned `Collision`.
    register_npc_vitals(&mut world, 90_004, "Monster", 40, 100.0, 50.0);
    let mut t = world.data.npc_data.get(90_004).unwrap().clone();
    (t.collision_radius, t.collision_height) = (8.0, 15.0);
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, MOB, 90_004, "Monster", 40, 100, 0, 0);
    world
}

/// Every dist transform (ids run to a few hundred).
fn forms(world: &World) -> impl Iterator<Item = &crate::data::transform_data::Transform> {
    (1..=1000).filter_map(|id| world.data.transforms.get(id))
}

fn npc_info_len(world: &World) -> usize {
    crate::game_loop::space::visibility::npc_info_bytes(world, MOB)
        .expect("NpcInfo")
        .len()
}

/// `Transform.onTransform` on an NPC: the state, the lift by the template's
/// collision height, the template's collision, and the TRANSFORMATION block
/// in its `NpcInfo`; the revert undoes all of it.
#[test]
fn a_transformed_npc_shows_its_form() {
    let mut world = transform_world();
    let tf = world
        .data
        .transforms
        .get(111)
        .expect("transform 111")
        .clone();
    let display = if tf.visual { tf.display_id } else { 0 };
    assert!(display > 0);
    let tmpl = tf.template(false).clone();
    let before = npc_info_len(&world);
    let base = *world.objects.get_component::<Collision>(&MOB).unwrap();

    crate::game_loop::admin::transforms::apply_transform_state(&mut world, MOB, 111, true);
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&MOB)
        .unwrap();
    assert_eq!((npc.transform_id, npc.transform_display_id), (111, display));
    assert_eq!(
        world.objects.get_component::<Position>(&MOB).unwrap().z,
        tmpl.collision_height as i32
    );
    let c = *world.objects.get_component::<Collision>(&MOB).unwrap();
    if tmpl.collision_radius > 0.0 {
        assert_eq!(c.radius, tmpl.collision_radius);
    }
    assert_eq!(npc_info_len(&world), before + 4, "the TRANSFORMATION block");

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, MOB);
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&MOB)
        .unwrap();
    assert_eq!(npc.transform_id, 0);
    let c = *world.objects.get_component::<Collision>(&MOB).unwrap();
    assert_eq!((c.radius, c.height), (base.radius, base.height));
    assert_eq!(npc_info_len(&world), before);
}

/// A `<sex>FEMALE</sex>` NPC takes the female template.
#[test]
fn a_female_npc_takes_the_female_template() {
    let mut world = transform_world();
    let (id, female_height) = forms(&world)
        .find(|tf| {
            tf.female.collision_height > 0.0
                && tf.female.collision_height != tf.male.collision_height
                && !tf.flying
        })
        .map(|tf| (tf.id, tf.female.collision_height))
        .expect("a form whose genders differ");
    let mut t = world.data.npc_data.get(90_004).unwrap().clone();
    t.is_female = true;
    world.data.npc_data.insert_for_test(t);
    crate::game_loop::admin::transforms::apply_transform_state(&mut world, MOB, id, false);
    assert_eq!(
        world.objects.get_component::<Position>(&MOB).unwrap().z,
        female_height as i32
    );
}

/// The NPC data reads `<sex>`.
#[test]
fn npc_sex_is_parsed() {
    assert!(dist::npcs().get(30003).unwrap().is_female, "Silvia");
    assert!(!dist::npcs().get(30001).unwrap().is_female, "Lector");
}

/// A transformed NPC moves at the form's `<moving>` speed
/// (`calcWeaponPlusBaseValue`), and the revert gives its own back.
#[test]
fn a_transformed_npc_runs_at_the_forms_speed() {
    let mut world = transform_world();
    let (id, run) = forms(&world)
        .find_map(|tf| {
            (!tf.kind.is_stance() && !tf.flying)
                .then_some(())
                .and(tf.male.run_spd.map(|r| (tf.id, r)))
        })
        .expect("a form with a run speed");
    let speed = |world: &World| world.objects.get_component::<Speeds>(&MOB).unwrap().run_spd;
    let own = speed(&world);
    crate::game_loop::admin::transforms::apply_transform_state(&mut world, MOB, id, false);
    assert_eq!(speed(&world), run);
    crate::game_loop::admin::transforms::remove_transform_state(&mut world, MOB);
    assert_eq!(speed(&world), own);
}

/// `ChangeBody` lands on an NPC now (`canStart` refuses doors only).
#[test]
fn change_body_transforms_an_npc() {
    let mut world = transform_world();
    world.force_rolls([0]);
    crate::game_loop::skills::effects::control::start_effects(
        &mut world,
        PLAYER,
        MOB,
        &Skill {
            id: 9_250,
            level: 1,
            effects: vec![crate::model::skill::effects::SkillEffect::ChangeBody {
                templates: vec![(111, 0, 100)],
            }],
            ..Default::default()
        },
    );
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&MOB)
            .unwrap()
            .transform_id,
        111
    );
}
