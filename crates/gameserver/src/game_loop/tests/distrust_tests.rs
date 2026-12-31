use super::*;
use crate::game_loop::skills::effects::handle_buff_expire;
use data::model::components::combat::DistrustTarget;
use data::model::npc::{AggroList, NpcAi, NpcIntention};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;

const CASTER: i32 = 3001;
const CID: u32 = 1;
const MOB: i32 = 90100;
const CHEST: i32 = 90101;
const RAID: i32 = 90102;
const SKILL: i32 = 9700;
const A: i32 = NPC_OID;
const B: i32 = NPC_OID + 1;

fn distrust_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    world.data.skill_data.insert_for_test(Skill {
        id: SKILL,
        level: 1,
        name: "Distrust".into(),
        target_type: TargetType::Enemy,
        magic_type: 1,
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: "DISTRUST".into(),
        can_be_dispelled: true,
        is_debuff: true,
        effects: vec![SkillEffect::Distrust],
        ..Default::default()
    });
    (world, db, l)
}

fn forced(world: &World, oid: i32) -> Option<i32> {
    world.comp_opt::<DistrustTarget>(oid).map(|t| t.0)
}

fn caster_and_two_mobs() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = distrust_world();
    let rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, MOB, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, B, MOB, "Monster", 40, 300, 0, 0);
    (world, rx)
}

fn hate_caster(world: &mut World, npc: i32) {
    world.comp_mut::<NpcAi>(npc).intention = NpcIntention::Attack;
    add_hate(world, npc, CASTER, 500.0, 0.0);
}

#[test]
fn a_distrusted_mob_attacks_its_neighbour_instead_of_the_caster() {
    let (mut world, _c) = caster_and_two_mobs();

    land(&mut world, CASTER, A, SKILL);
    assert_eq!(
        forced(&world, A),
        Some(B),
        "the only other monster in range"
    );

    hate_caster(&mut world, A);
    let caster_hp = world.vitals(CASTER).cur_hp;
    world.force_rolls(std::iter::repeat_n(0, 10_000));
    advance_moving(&mut world, 100);
    assert!(world.forced_rolls_len() > 0, "the whole fight was pinned");
    world.clear_forced_rolls();

    assert!(
        world
            .objects
            .get_component::<AggroList>(&B)
            .is_some_and(|a| a.0.contains_key(&A)),
        "the neighbour was hit by the distrusted mob"
    );
    assert_eq!(
        world.vitals(CASTER).cur_hp,
        caster_hp,
        "and the caster was left alone"
    );
}

#[test]
fn chests_raids_and_far_monsters_are_never_picked() {
    let (mut world, _db, _l) = distrust_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, MOB, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, B, CHEST, "Chest", 40, 200, 0, 0);
    add_test_npc(&mut world, B + 1, RAID, "RaidBoss", 40, 250, 0, 0);
    add_test_npc(&mut world, B + 2, MOB, "Monster", 40, 1300, 0, 0);

    land(&mut world, CASTER, A, SKILL);
    assert_eq!(forced(&world, A), None);
}

#[test]
fn a_raid_target_is_invalid() {
    let (mut world, _db, _l) = distrust_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, A, RAID, "RaidBoss", 40, 100, 0, 0);
    add_test_npc(&mut world, B, MOB, "Monster", 40, 300, 0, 0);
    drain(&mut rx);

    land(&mut world, CASTER, A, SKILL);
    assert_eq!(forced(&world, A), None);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::INVALID_TARGET
    ));
}

#[test]
fn a_dead_forced_target_sends_the_mob_active() {
    let (mut world, _c) = caster_and_two_mobs();
    land(&mut world, CASTER, A, SKILL);
    world.vitals_mut(B).dead = true;

    hate_caster(&mut world, A);
    advance_moving(&mut world, ai::NPC_THINK_PERIOD);
    assert_eq!(intention(&world, A), NpcIntention::Active);
    assert_eq!(forced(&world, A), Some(B), "the debuff still holds");
}

#[test]
fn expiry_clears_the_forced_target() {
    let (mut world, _c) = caster_and_two_mobs();
    land(&mut world, CASTER, A, SKILL);
    hate_caster(&mut world, A);

    handle_buff_expire(&mut world, A, SKILL);
    assert_eq!(forced(&world, A), None);
    assert_eq!(intention(&world, A), NpcIntention::Active);
}
