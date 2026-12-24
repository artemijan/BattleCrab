//! Round 13's skill objects: the cubic's target resolution, conditions,
//! reuse and life; Confusion Decoy's decoy; the symbol totem's click; the
//! transform hooks (collection skills, the Gracia gate, the lift); and the
//! ability tree's `column`.

use super::*;
use crate::data::cubic_data::{CubicSkill, CubicTargetType, CubicTemplate};
use crate::game_loop::skills::cubic::{Cubics, handle_cubic_action, summon_cubic};
use crate::model::components::summons::Decoy;
use crate::network::server_packets::opcodes;

const OWNER: i32 = 3301;
const OTHER: i32 = 3302;
const CID: u32 = 1;
const FOE: i32 = NPC_OID + 60;
const CUBIC_ID: i32 = 1;
const CUBIC_SKILL: i32 = 4049;

/// A one-skill `TARGET` cubic that always fires, Cubic Strike's `ENEMY`
/// skill registered as a plain magical hit.
fn cubic_world(reuse_ms: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world.data.cubic_data.insert_for_test(CubicTemplate {
        id: CUBIC_ID,
        level: 1,
        slot: 1,
        duration: 900,
        delay: 10,
        max_count: 1,
        power: 282.0,
        target_type: CubicTargetType::Target,
        skills: vec![CubicSkill {
            skill_id: CUBIC_SKILL,
            skill_level: 1,
            success_rate: 100,
            trigger_rate: 100,
            ..Default::default()
        }],
        range: Some(1000),
        ..Default::default()
    });
    world.data.skill_data.insert_for_test(Skill {
        id: CUBIC_SKILL,
        level: 1,
        target_type: TargetType::Enemy,
        reuse_delay: reuse_ms,
        effects: vec![model::skill::effects::SkillEffect::MagicalDamage {
            power: 50.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    });
    (world, rx)
}

fn tough_foe(world: &mut World, x: i32, z: i32) {
    add_test_npc(world, FOE, 20001, "Monster", 20, x, 0, z);
    let v = world.objects.get_component_mut::<Vitals>(&FOE).unwrap();
    v.max_hp = 100_000;
    v.cur_hp = 100_000.0;
}

fn select(world: &mut World, who: i32, target: i32) {
    world
        .objects
        .get_component_mut::<TargetRef>(&who)
        .unwrap()
        .0 = Some(target);
}

fn cubic_ids(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<Cubics>(&OWNER)
        .map(|c| c.ids())
        .unwrap_or_default()
}

/// `tryToUseSkill` runs the owner's selection through
/// `skill.getTarget(owner, target, false, false, false)`: an `ENEMY` skill
/// refuses a player the owner may not attack. The port struck whatever was
/// selected.
#[test]
fn a_cubic_does_not_strike_a_friendly_player() {
    let (mut world, _rx) = cubic_world(0);
    let _other = ingame_caster(&mut world, 2, OTHER, 200, 0);
    select(&mut world, OWNER, OTHER);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);

    let before = hp(&world, OTHER);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(hp(&world, OTHER), before, "an unflagged player is spared");
}

/// `RangeCondition` is `owner.calculateDistance2D(target) <= range`: a
/// target 900 away and 600 below is in reach (3D it is 1082).
#[test]
fn the_range_condition_is_two_dimensional() {
    let (mut world, _rx) = cubic_world(0);
    tough_foe(&mut world, 900, -600);
    select(&mut world, OWNER, FOE);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);

    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(hp(&world, FOE) < 100_000.0, "struck within 2D range");
}

/// `activateCubicSkill` does nothing while the owner holds the skill's
/// reuse, and stamps it after a cast (`addTimeStamp`).
#[test]
fn a_cubic_skill_on_reuse_is_not_cast_again() {
    let (mut world, _rx) = cubic_world(60_000);
    tough_foe(&mut world, 100, 0);
    select(&mut world, OWNER, FOE);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);

    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    let after_first = hp(&world, FOE);
    assert!(after_first < 100_000.0, "the first cast lands");
    assert!(
        world
            .objects
            .get_component::<Reuses>(&OWNER)
            .is_some_and(|r| r.0.contains_key(&CUBIC_SKILL)),
        "the owner holds the reuse"
    );
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(
        hp(&world, FOE),
        after_first,
        "the second waits out the reuse"
    );
}

/// `maxCount` is read and never used: a cubic with `maxCount="1"` keeps
/// acting.
#[test]
fn a_cubic_ignores_its_max_count() {
    let (mut world, _rx) = cubic_world(0);
    tough_foe(&mut world, 100, 0);
    select(&mut world, OWNER, FOE);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);

    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    let after_first = hp(&world, FOE);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(hp(&world, FOE) < after_first, "a second cast past maxCount");
    assert_eq!(cubic_ids(&world), vec![CUBIC_ID]);
}

/// Java expires the cubic on its own timer at `duration`; the port's next
/// action is pulled forward to the expiry tick rather than running up to
/// one `delay` past it.
#[test]
fn a_cubic_goes_at_its_duration_not_a_delay_later() {
    let (mut world, _rx) = cubic_world(0);
    let template = CubicTemplate {
        duration: 15,
        ..world.data.cubic_data.get(CUBIC_ID, 1).unwrap().clone()
    };
    world.data.cubic_data.insert_for_test(template);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);
    // Actions at 0 s and 10 s; the next would be 20 s, past the 15 s life.
    for _ in 0..15 {
        world.tick += 10;
        apply_due_tasks(&mut world);
    }
    assert!(cubic_ids(&world).is_empty(), "gone at 15 s");
}

/// `Player.doDie`: "Unsummon Cubics".
#[test]
fn the_owners_death_drops_the_cubics() {
    let (mut world, _rx) = cubic_world(0);
    tough_foe(&mut world, 100, 0);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);
    let caster = world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].caster_oid;

    crate::game_loop::death::player_do_die(&mut world, OWNER, FOE);
    assert!(cubic_ids(&world).is_empty());
    assert!(!world.objects.has_component::<CombatStats>(&caster));
}

/// Leaving the world takes the cubics' caster entities too, not just the
/// list.
#[test]
fn a_cubic_leaving_with_its_owner_takes_its_caster_entity() {
    let (mut world, _rx) = cubic_world(0);
    summon_cubic(&mut world, OWNER, OWNER, CUBIC_ID, 1);
    let caster = world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].caster_oid;

    crate::game_loop::skills::cubic::on_owner_leave_world(&mut world, OWNER);
    assert!(!world.objects.has_component::<CombatStats>(&caster));
}

/// `actionHeal` without a party takes the owner's servitors and pet as
/// candidates: the Life Cubic heals a wounded servitor ahead of its healthy
/// owner.
#[test]
fn a_heal_cubic_tends_the_owners_servitor() {
    const HEAL_SKILL: i32 = 4051;
    let (mut world, _rx) = cubic_world(0);
    world.data.cubic_data.insert_for_test(CubicTemplate {
        id: 3,
        level: 1,
        slot: 3,
        duration: 900,
        delay: 13,
        target_type: CubicTargetType::Heal,
        skills: vec![CubicSkill {
            skill_id: HEAL_SKILL,
            skill_level: 1,
            success_rate: 100,
            trigger_rate: 100,
            ..Default::default()
        }],
        ..Default::default()
    });
    world.data.skill_data.insert_for_test(Skill {
        id: HEAL_SKILL,
        level: 1,
        target_type: TargetType::Target,
        effects: vec![model::skill::effects::SkillEffect::Heal { power: 300.0 }],
        ..Default::default()
    });
    let mut t = crate::data::npc_data::default_template(47391);
    t.type_name = "Servitor".into();
    t.level = 20;
    t.base_hp_max = 400.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, OWNER, 47391, 1, 1200, 0, 0)
            .expect("summoned");
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&servitor)
            .unwrap();
        v.cur_hp = v.max_hp as f64 * 0.2;
    }
    let before = hp(&world, servitor);
    summon_cubic(&mut world, OWNER, OWNER, 3, 1);
    // `triggerRate` roll, `successRate` roll, then `nextDouble() > 0.2`.
    world.clear_forced_rolls();
    world.force_rolls([0, 0, 900_000]);
    handle_cubic_action(&mut world, OWNER, 3);
    assert!(hp(&world, servitor) > before, "the servitor was healed");
}

/// Confusion Decoy (10775) summons Decoy 13328: it acts as its owner, is
/// described with its owner's `CharInfo` under its own id, and goes after
/// the 20 s default life. The port spawned a plain NPC that never left.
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

    let decoy = npc_oids_where(&mut world, |_| true)
        .into_iter()
        .find(|oid| world.objects.has_component::<Decoy>(oid))
        .expect("a decoy");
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

/// `Decoy.isAutoAttackable` is its owner's: a monster may attack it, an
/// unflagged player may not.
#[test]
fn a_decoy_is_attackable_as_its_owner() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _other = ingame_caster(&mut world, 2, OTHER, 100, 0);
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 200, 0, 0);
    let t = dist::npcs().get(13328).unwrap().clone();
    world.data.npc_data.insert_for_test(t);
    crate::game_loop::npc::decoy::summon(&mut world, OWNER, 13328, (0, 0, 0), 0);
    let decoy = npc_oids_where(&mut world, |_| true)
        .into_iter()
        .find(|oid| world.objects.has_component::<Decoy>(oid))
        .expect("a decoy");

    assert!(crate::game_loop::combat::target::is_auto_attackable(
        &world, FOE, decoy
    ));
    assert!(!crate::game_loop::combat::target::is_auto_attackable(
        &world, OTHER, decoy
    ));
}

/// `EffectPoint.onAction`: a click on a symbol totem only answers
/// `ActionFailed` — no selection, no dialog.
#[test]
fn a_symbol_totem_answers_a_click_with_action_failed() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, 47390, "EffectPoint", 20, 50, 0, 0);
    drain(&mut rx);

    handle_action(&mut world, CID, &action_body(FOE, 0));
    assert_eq!(
        world.objects.get_component::<TargetRef>(&OWNER).unwrap().0,
        None,
        "not selected"
    );
    let packets = drain(&mut rx);
    assert!(packets.iter().any(|p| p[0] == opcodes::ACTION_FAIL));
    assert!(
        !packets.iter().any(|p| p[0] == opcodes::NPC_HTML_MESSAGE),
        "no dialog"
    );
}

fn transform_world() -> World {
    let (mut world, ..) = combat_test_world();
    world.data.transforms = crate::data::TransformData::load_from(crate::data::DIST_GAME).into();
    world.data.skill_trees = dist::skill_trees_owned();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world
}

/// `Transform.onTransform` adds the collection skills the player knows as
/// transform skills, so a form without weapon stats (Rabbit-like 101,
/// NON_COMBAT) still lets Star Stone Gathering (932) through
/// `RequestMagicSkillUse`'s `hasTransformSkill` gate. Not with the form's
/// skills withheld (`ChangeBody`).
#[test]
fn a_transform_keeps_the_collection_skills_castable() {
    use crate::game_loop::admin::transforms::{apply_transform_state, transform_skill_ids};
    let mut world = transform_world();
    world
        .objects
        .get_component_mut::<SkillBook>(&OWNER)
        .unwrap()
        .0
        .extend([(932, 1), (1177, 1)]);

    apply_transform_state(&mut world, OWNER, 101, true);
    let ids = transform_skill_ids(&world, OWNER).expect("transform skills");
    assert!(
        ids.contains(&932),
        "the collection skill is a transform skill"
    );
    assert!(!ids.contains(&1177), "a plain active is not");

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, OWNER);
    apply_transform_state(&mut world, OWNER, 101, false);
    assert_eq!(transform_skill_ids(&world, OWNER), None, "withheld");
}

/// `Creature.transform` refuses a flying form east of `GRACIA_MAX_X`.
#[test]
fn a_flying_transform_is_refused_outside_gracia() {
    use crate::game_loop::admin::transforms::apply_transform_state;
    let mut world = transform_world();
    apply_transform_state(&mut world, OWNER, 8, true);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&OWNER)
            .unwrap()
            .transform_id,
        0
    );
    crate::game_loop::space::position::set_position(&mut world, OWNER, (-170_000, 0, 0));
    apply_transform_state(&mut world, OWNER, 8, true);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&OWNER)
            .unwrap()
            .transform_id,
        8
    );
}

/// "Get player a bit higher so he doesn't drops underground": the form's
/// collision height is added to Z (101's male height is 24).
#[test]
fn a_transform_lifts_the_player_by_the_forms_height() {
    use crate::game_loop::admin::transforms::apply_transform_state;
    let mut world = transform_world();
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .is_female = false;
    let z = world.objects.get_component::<Position>(&OWNER).unwrap().z;
    apply_transform_state(&mut world, OWNER, 101, true);
    assert_eq!(
        world.objects.get_component::<Position>(&OWNER).unwrap().z,
        z + 24
    );
}

/// `SkillLearn` reads `_column` from `row` (J, fixed): the ability tree's
/// `column` attribute is kept.
#[test]
fn an_ability_skill_keeps_its_column() {
    let trees = dist::skill_trees();
    let learns: Vec<_> = trees
        .ability_tree()
        .iter()
        .filter(|l| l.row == 1)
        .map(|l| l.column)
        .collect();
    assert!(
        learns.contains(&1) && learns.iter().any(|&c| c > 1),
        "{learns:?}"
    );
}
