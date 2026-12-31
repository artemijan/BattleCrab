use super::*;
use crate::game_loop::admin::transforms::{
    apply_transform, apply_transform_state, remove_transform, remove_transform_state,
    transform_skill_ids,
};
use commons::number::ToNumber;
use data::model::components::space::Collision;
use data::model::components::stats::Speeds;
use data::model::components::summons::Decoy;
use network::server_packets::opcodes;

const OWNER: i32 = 3301;
const OTHER: i32 = 3302;
const CID: u32 = 1;
const FOE: i32 = NPC_OID + 60;

fn the_decoy(world: &mut World) -> i32 {
    npc_oids_where(world, |_| true)
        .into_iter()
        .find(|oid| world.objects.has_component::<Decoy>(oid))
        .expect("a decoy")
}

#[test]
fn confusion_decoy_summons_a_decoy_that_leaves_after_twenty_seconds() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let t = dist::npcs().get(13328).unwrap().clone();
    world.data.npc_data.insert_for_test(t);
    let skill = dist::skills().get(10775, 1).unwrap().clone();
    let summon: Vec<_> = skill
        .effects
        .iter()
        .filter(|e| matches!(e, model::skill::effects::SkillEffect::SummonNpc { .. }))
        .cloned()
        .collect();
    assert_eq!(summon.len(), 1, "Confusion Decoy summons");
    let skill = Skill {
        effects: summon,
        ..skill
    };
    effects::apply_skill_effects(&mut world, OWNER, OWNER, &skill);

    let decoy = the_decoy(&mut world);
    assert_eq!(
        crate::game_loop::combat::pvp::acting_player(&world, decoy),
        OWNER
    );
    let info = visibility::npc_info_bytes(&world, decoy).unwrap();
    assert_eq!(info[0], opcodes::CHAR_INFO, "shown as a player");
    let oid_at = 1 + 1 + 4 * 4;
    assert_eq!(
        i32::from_le_bytes(info[oid_at..oid_at + 4].try_into().unwrap()),
        decoy,
        "under the decoy's own object id"
    );

    for _ in 0..19 {
        world.tick += 10;
        apply_due_tasks(&mut world);
    }
    assert!(
        world.objects.has_component::<Decoy>(&decoy),
        "still out at 19 s"
    );
    for _ in 0..2 {
        world.tick += 10;
        apply_due_tasks(&mut world);
    }
    assert!(
        !world.objects.has_component::<model::npc::Npc>(&decoy),
        "gone after 20 s"
    );
}

#[test]
fn a_decoy_is_attackable_as_its_owner() {
    use crate::game_loop::combat::target::attackable::is_auto_attackable;
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _other = ingame_caster(&mut world, 2, OTHER, 100, 0);
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 200, 0, 0);
    let t = dist::npcs().get(13328).unwrap().clone();
    world.data.npc_data.insert_for_test(t);
    crate::game_loop::npc::decoy::summon(&mut world, OWNER, 13328, (0, 0, 0), 0);
    let decoy = the_decoy(&mut world);

    assert!(is_auto_attackable(&world, FOE, decoy));
    assert!(!is_auto_attackable(&world, OTHER, decoy));
}

#[test]
fn a_symbol_totem_answers_a_click_with_action_failed() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, 47390, "EffectPoint", 20, 50, 0, 0);
    drain(&mut rx);

    handle_action(&mut world, CID, &action_body(FOE, 0));
    assert_eq!(world.comp::<TargetRef>(OWNER).0, None, "not selected");
    let packets = drain(&mut rx);
    assert!(packets.iter().any(|p| p[0] == opcodes::ACTION_FAIL));
    assert!(
        !packets.iter().any(|p| p[0] == opcodes::NPC_HTML_MESSAGE),
        "no dialog"
    );
}

fn transform_world() -> World {
    let (mut world, ..) = combat_test_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_trees = dist::skill_trees_owned();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world
}

#[test]
fn a_transform_keeps_the_collection_skills_castable() {
    let mut world = transform_world();
    world
        .comp_mut::<SkillBook>(OWNER)
        .0
        .extend([(932, 1), (1177, 1)]);

    apply_transform_state(&mut world, OWNER, 101, true);
    let ids = transform_skill_ids(&world, OWNER).expect("transform skills");
    assert!(
        ids.contains(&932),
        "the collection skill is a transform skill"
    );
    assert!(!ids.contains(&1177), "a plain active is not");

    remove_transform_state(&mut world, OWNER);
    apply_transform_state(&mut world, OWNER, 101, false);
    assert_eq!(transform_skill_ids(&world, OWNER), None, "withheld");
}

#[test]
fn a_flying_transform_is_refused_outside_gracia() {
    let mut world = transform_world();
    apply_transform_state(&mut world, OWNER, 8, true);
    assert_eq!(world.player(OWNER).transform_id, 0);
    crate::game_loop::space::position::set_position(&mut world, OWNER, (-170_000, 0, 0));
    apply_transform_state(&mut world, OWNER, 8, true);
    assert_eq!(world.player(OWNER).transform_id, 8);
}

/// The form's collision height is added to Z so the player does not sink into
/// the ground; form 101's male height is 24.
#[test]
fn a_transform_lifts_the_player_by_the_forms_height() {
    let mut world = transform_world();
    world.player_mut(OWNER).is_female = false;
    let z = world.position(OWNER).z;
    apply_transform_state(&mut world, OWNER, 101, true);
    assert_eq!(world.position(OWNER).z, z + 24);
}

#[test]
fn a_raise_under_a_transform_survives_the_untransform() {
    use data::model::components::skills::{SkillBook, TransformGrantedSkills};
    let mut book = SkillBook::default();
    book.0.insert(5, 1);
    let mut t = TransformGrantedSkills::default();
    t.grant(&mut book, 5, 9);
    assert_eq!(book.0.get(&5), Some(&9));
    assert!(t.learn_under(5, 2));
    assert!(!t.learn_under(6, 2), "not a granted id");
    t.restore(&mut book);
    assert_eq!(book.0.get(&5), Some(&2));
}

fn npc_transform_world() -> World {
    let (mut world, ..) = test_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let _rx = ingame_player(&mut world, 1, OWNER, 0, 0, 0);
    register_npc_vitals(&mut world, 90_004, "Monster", 40, 100.0, 50.0);
    let mut t = world.data.npc_data.get(90_004).unwrap().clone();
    (t.collision_radius, t.collision_height) = (8.0, 15.0);
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, FOE, 90_004, "Monster", 40, 100, 0, 0);
    world
}

fn forms(world: &World) -> impl Iterator<Item = &data::transform_data::Transform> {
    (1..=1000).filter_map(|id| world.data.transforms.get(id))
}

fn npc_info_len(world: &World) -> usize {
    crate::game_loop::space::visibility::npc_info_bytes(world, FOE)
        .expect("NpcInfo")
        .len()
}

#[test]
fn a_transformed_npc_shows_its_form() {
    let mut world = npc_transform_world();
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
    let base = *world.comp::<Collision>(FOE);

    apply_transform_state(&mut world, FOE, 111, true);
    let npc = world.comp::<model::npc::Npc>(FOE);
    assert_eq!((npc.transform_id, npc.transform_display_id), (111, display));
    assert_eq!(world.position(FOE).z, tmpl.collision_height.to_i32());
    let c = *world.comp::<Collision>(FOE);
    if tmpl.collision_radius > 0.0 {
        assert_eq!(c.radius, tmpl.collision_radius);
    }
    assert_eq!(npc_info_len(&world), before + 4, "the TRANSFORMATION block");

    remove_transform_state(&mut world, FOE);
    let npc = world.comp::<model::npc::Npc>(FOE);
    assert_eq!(npc.transform_id, 0);
    let c = *world.comp::<Collision>(FOE);
    assert_eq!((c.radius, c.height), (base.radius, base.height));
    assert_eq!(npc_info_len(&world), before);
}

#[test]
fn a_female_npc_takes_the_female_template() {
    let mut world = npc_transform_world();
    let (id, female_height) = forms(&world)
        .find(|tf| {
            tf.female.collision_height > 0.0
                && (tf.female.collision_height - tf.male.collision_height).abs() > 1e-9
                && !tf.flying
        })
        .map(|tf| (tf.id, tf.female.collision_height))
        .expect("a form whose genders differ");
    let mut t = world.data.npc_data.get(90_004).unwrap().clone();
    t.is_female = true;
    world.data.npc_data.insert_for_test(t);
    apply_transform_state(&mut world, FOE, id, false);
    assert_eq!(world.position(FOE).z, female_height.to_i32());
}

#[test]
fn a_transformed_npc_runs_at_the_forms_speed() {
    let mut world = npc_transform_world();
    let (id, run) = forms(&world)
        .find_map(|tf| {
            (!tf.kind.is_stance() && !tf.flying)
                .then_some(())
                .and(tf.male.run_spd.map(|r| (tf.id, r)))
        })
        .expect("a form with a run speed");
    let speed = |world: &World| world.comp::<Speeds>(FOE).run_spd;
    let own = speed(&world);
    apply_transform_state(&mut world, FOE, id, false);
    assert_eq!(speed(&world), run);
    remove_transform_state(&mut world, FOE);
    assert_eq!(speed(&world), own);
}

#[test]
fn change_body_transforms_an_npc() {
    let mut world = npc_transform_world();
    world.force_rolls([0]);
    effects::control::start_effects(
        &mut world,
        OWNER,
        FOE,
        &Skill {
            id: 9_250,
            effects: vec![data::model::skill::effects::SkillEffect::ChangeBody {
                templates: vec![(111, 0, 100)],
            }],
            ..Default::default()
        },
    );
    assert_eq!(world.comp::<model::npc::Npc>(FOE).transform_id, 111);
}

#[test]
fn a_flying_transform_makes_the_npc_fly() {
    const NPC: i32 = 2610;
    const BIRD: i32 = 4251;
    const WALKER: i32 = 4252;
    let (mut world, _db, _l) = cast_test_world();
    for (id, kind) in [(BIRD, "FLYING"), (WALKER, "NON_COMBAT")] {
        world.data.transforms.insert_xml_for_test(&format!(
            r#"<list><transform id="{id}" type="{kind}"><Male></Male><Female></Female></transform></list>"#
        ));
    }
    // West of the Gracia max X, where a flying form is allowed.
    add_test_npc(&mut world, NPC, 20001, "Monster", 5, -170_000, 0, 0);
    let flying = |world: &World| game_loop::npc::npc_is_flying(world, NPC);
    assert!(!flying(&world));

    apply_transform(&mut world, NPC, BIRD);
    assert!(flying(&world), "the flying form lifts it");

    remove_transform(&mut world, NPC);
    assert!(!flying(&world), "back to the template's flag");

    apply_transform(&mut world, NPC, WALKER);
    assert!(!flying(&world), "a walking form does not");
}
