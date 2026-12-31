use super::*;

use crate::game_loop::skills::effects::maybe_buff_level;
use data::model::components::combat::Casting;
use data::model::components::space::GroundSkillTarget;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};

const CASTER: i32 = 2001;
const CID: u32 = 1;

fn volcano_like(id: i32) -> Skill {
    Skill {
        id,
        name: format!("Test Volcano {id}"),
        operate_type: OperateType::Channeling,
        target_type: TargetType::Ground,
        affect_scope: AffectScope::PointBlank,
        affect_object: AffectObject::NotFriend,
        affect_range: 200,
        cast_range: 900,
        effect_range: 1000,
        effect_point: -676,
        magic_type: 1,
        hit_time: 1500,
        mp_per_channeling: 10,
        channeling_tick_ms: 200,
        channeling_start_ms: 100,
        channeling_effects: vec![SkillEffect::MagicalDamage {
            power: 1.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    }
}

fn volcano_caster_and_mob(
    skill_id: i32,
    mob_x: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, out) = with_caster(cast_test_world().0, CASTER);
    learn_skill(&mut world, CASTER, &volcano_like(skill_id));
    world.vitals_mut(CASTER).cur_mp = 10_000.0;
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, mob_x, 0, 0);
    set_hp_pool(&mut world, NPC_OID, 100_000.0, 100_000);
    (world, out, NPC_OID)
}

fn ground_body(x: i32, y: i32, z: i32, skill_id: i32, shift: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(skill_id);
    w.write_i32(0);
    w.write_u8(u8::from(shift));
    w.into_bytes()
}

#[test]
fn ground_channel_burns_the_point_and_drains_mp() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let skill = volcano_like(9200);
    learn_skill(&mut world, CASTER, &skill);
    let (in_fire, outside) = (NPC_OID, NPC_OID + 1);
    add_test_npc(&mut world, in_fire, 20001, "Monster", 5, 500, 0, 0);
    add_test_npc(&mut world, outside, 20001, "Monster", 5, 900, 0, 0);
    world.vitals_mut(CASTER).cur_mp = 10_000.0;
    {
        let v = world.vitals_mut(in_fire);
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    drain(&mut out);

    let mp_before = mp_of(&world, CASTER);
    let hp_before = hp(&world, in_fire);
    let outside_before = hp(&world, outside);
    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(500, 0, 0, 9200, false));
    assert!(
        world.objects.has_component::<Casting>(&CASTER),
        "the ground cast starts"
    );
    assert_eq!(
        world
            .objects
            .get_component::<GroundSkillTarget>(&CASTER)
            .map(|g| (g.x, g.y)),
        Some((500, 0)),
        "the world position is stored"
    );

    advance_ticks(&mut world, 10);
    assert!(
        hp(&world, in_fire) < hp_before,
        "the mob at the ground point burns"
    );
    assert_eq!(
        hp(&world, outside),
        outside_before,
        "400 units outside the circle: untouched"
    );
    assert!(
        mp_of(&world, CASTER) < mp_before,
        "each tick drains mpPerChanneling"
    );
}

#[test]
fn the_ground_sweep_excludes_the_caster() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 500, 0);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 520, 0, 0);
    world
        .objects
        .add_components(&CASTER, GroundSkillTarget { x: 500, y: 0, z: 0 });
    let mut skill = volcano_like(9210);
    skill.affect_object = AffectObject::All;

    let hit = affect::targets_affected(&mut world, CASTER, CASTER, &skill);
    assert!(hit.contains(&mob), "the mob in the circle is swept");
    assert!(
        !hit.contains(&CASTER),
        "the caster never is, even under ALL"
    );
}

#[test]
fn ticks_stop_when_the_cast_ends() {
    let (mut world, _out, mob) = volcano_caster_and_mob(9201, 500);

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(500, 0, 0, 9201, false));
    advance_ticks(&mut world, 60);
    assert!(
        !world.objects.has_component::<Casting>(&CASTER),
        "the cast is long over"
    );
    let hp_after_cast = hp(&world, mob);
    assert!(hp_after_cast < 100_000.0, "sanity: the channel did damage");

    advance_ticks(&mut world, 20);
    assert_eq!(
        hp(&world, mob),
        hp_after_cast,
        "no tick survives the cast that owned it"
    );
}

#[test]
fn a_mob_walking_in_mid_channel_burns() {
    let (mut world, _out, latecomer) = volcano_caster_and_mob(9202, 850);

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(500, 0, 0, 9202, false));
    advance_ticks(&mut world, 5);
    assert_eq!(
        hp(&world, latecomer),
        100_000.0,
        "outside the circle: safe so far"
    );

    world
        .objects
        .get_component_mut::<Position>(&latecomer)
        .unwrap()
        .x = 500;
    advance_ticks(&mut world, 10);
    assert!(
        hp(&world, latecomer) < 100_000.0,
        "the re-sweep catches the latecomer"
    );
}

#[test]
fn mp_starvation_aborts_the_channel() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut skill = volcano_like(9203);
    skill.mp_per_channeling = 20;
    learn_skill(&mut world, CASTER, &skill);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 500, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&CASTER)
        .unwrap()
        .cur_mp = 45.0;

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(500, 0, 0, 9203, false));
    assert!(world.objects.has_component::<Casting>(&CASTER));
    advance_ticks(&mut world, 15);
    assert!(
        !world.objects.has_component::<Casting>(&CASTER),
        "the third tick found the tank empty and aborted the cast"
    );
}

#[test]
fn ground_cast_without_a_position_is_refused() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let skill = volcano_like(9204);
    learn_skill(&mut world, CASTER, &skill);

    use_magic(&mut world, CID, CASTER, 9204, false, false);
    assert!(
        !world.objects.has_component::<Casting>(&CASTER),
        "no stored world position → ActionFailed, no cast"
    );
}

#[test]
fn shift_refuses_a_far_ground_point() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let skill = volcano_like(9205);
    learn_skill(&mut world, CASTER, &skill);

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(1500, 0, 0, 9205, true));
    assert!(
        !world.objects.has_component::<Casting>(&CASTER),
        "1500 > castRange 900 with dontMove → refused"
    );

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(1500, 0, 0, 9205, false));
    assert!(
        world.objects.has_component::<Casting>(&CASTER),
        "without shift the Ground handler applies no range gate (Java's client \
         constrains the cursor; the server casts as told)"
    );
}

#[test]
fn channeling_cast_time_is_static() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let channel = volcano_like(9206);
    let active = Skill {
        operate_type: OperateType::Active,
        ..volcano_like(9207)
    };

    let hit_of = |world: &World, skill: &Skill| {
        let p = world.player(CASTER);
        let base = world.comp::<model::components::stats::BaseStats>(CASTER);
        let mods = world.comp::<model::components::stats::StatModifiers>(CASTER);
        let combat = world.comp::<CombatStats>(CASTER);
        formulas::timing::calc_cast_times(p, base, mods, combat, &world.data, skill, false, None)
    };

    let (channel_slow, cancel, _) = hit_of(&world, &channel);
    let (active_slow, _, _) = hit_of(&world, &active);
    assert_eq!(
        cancel, 2866,
        "channeling pins the launch→finish phase at 2866 ms"
    );

    set_mul_modifier(&mut world, CASTER, Stat::MagicAttackSpeed, 2.0);
    let (channel_fast, _, _) = hit_of(&world, &channel);
    let (active_fast, _, _) = hit_of(&world, &active);

    assert_eq!(channel_fast, channel_slow, "the channel never shortens");
    assert!(
        active_fast < active_slow,
        "sanity: the same shape as Active does"
    );
}

#[test]
fn reagent_is_required_and_consumed_at_cast_start() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut skill = volcano_like(9208);
    skill.item_consume_id = 8876;
    skill.item_consume_count = 1;
    learn_skill(&mut world, CASTER, &skill);

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(500, 0, 0, 9208, false));
    assert!(
        !world.objects.has_component::<Casting>(&CASTER),
        "no Magic Symbol → the reagent gate refuses"
    );

    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&CASTER).unwrap();
        inv.add_item(&data.item_data, 990_001, 8876, 2);
    }
    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(500, 0, 0, 9208, false));
    assert!(
        world.objects.has_component::<Casting>(&CASTER),
        "with a symbol it casts"
    );
    let left = world.bag(CASTER).count_of(8876);
    assert_eq!(left, 1, "one symbol paid at cast start");
}

const CHANNELED: i32 = 9310;
const STANCE: i32 = 9311;
const ALLY: i32 = 2002;
const ALLY2: i32 = 2003;

fn channeled_skill(level: i32) -> Skill {
    Skill {
        id: CHANNELED,
        level,
        name: format!("Battle Force {level}"),
        operate_type: OperateType::Active,
        target_type: TargetType::Self_,
        is_continuous: true,
        abnormal_time: 15,
        abnormal_level: level,
        abnormal_type: "PHYSICAL_STANCE".into(),
        magic_type: 2,
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            model::stats::StatModifierType::Diff,
            f64::from(5 * level),
        ))],
        ..Default::default()
    }
}

fn stance_skill() -> Skill {
    Skill {
        id: STANCE,
        level: 1,
        name: "Battle Stance".into(),
        operate_type: OperateType::Channeling,
        target_type: TargetType::Target,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        cast_range: 400,
        effect_range: 600,
        magic_type: 2,
        hit_time: 15000,
        mp_per_channeling: 1,
        channeling_tick_ms: 200,
        channeling_start_ms: 100,
        channeling_skill_id: CHANNELED,
        channeling_effects: Vec::new(),
        ..Default::default()
    }
}

fn stance_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    for lvl in 1..=3 {
        world.data.skill_data.insert_for_test(channeled_skill(lvl));
    }
    (world, db, l)
}

fn start_stance(world: &mut World, client: u32, caster: i32, target: i32) {
    world
        .objects
        .add_components(&caster, TargetRef(Some(target)));
    world.vitals_mut(caster).cur_mp = 10_000.0;
    handle_request_magic_skill_use(world, client, &magic_skill_use_body(STANCE, false));
}

#[test]
fn the_channeled_level_is_the_number_of_channelers_up_to_its_max() {
    let casters = [(CID, CASTER), (3, ALLY2), (4, 2004), (5, 2005)];
    for (channelers, level) in [(1, 1), (2, 2), (4, 3)] {
        let (mut world, _db, _l) = stance_world();
        let _ally = ingame_caster(&mut world, 9, ALLY, 50, 0);
        let stance = stance_skill();
        for (cid, oid) in casters.into_iter().take(channelers) {
            let _o = ingame_caster(&mut world, cid, oid, 10, 0);
            learn_skill(&mut world, oid, &stance);
            start_stance(&mut world, cid, oid, ALLY);
        }
        advance_ticks(&mut world, 10);

        assert_eq!(
            maybe_buff_level(&world, ALLY, CHANNELED),
            Some(level),
            "{channelers} channelers"
        );
    }
}

#[test]
fn stopping_a_channel_drops_that_channeler_from_the_stack() {
    let (mut world, _db, _l) = stance_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _out2 = ingame_caster(&mut world, 3, ALLY2, 10, 0);
    let _ally = ingame_caster(&mut world, 2, ALLY, 50, 0);
    let stance = stance_skill();
    learn_skill(&mut world, CASTER, &stance);
    learn_skill(&mut world, ALLY2, &stance);
    start_stance(&mut world, CID, CASTER, ALLY);
    start_stance(&mut world, 3, ALLY2, ALLY);
    advance_ticks(&mut world, 10);
    assert_eq!(
        maybe_buff_level(&world, ALLY, CHANNELED),
        Some(2),
        "baseline"
    );

    stop_casting(&mut world, ALLY2);

    assert_eq!(
        world
            .channelized
            .get(&ALLY)
            .and_then(|m| m.get(&CHANNELED))
            .map_or(0, std::collections::HashSet::len),
        1,
        "only the still-channeling caster remains registered"
    );
}
