//! `Fear` is movement only: the victim is not barred from acting, just shoved
//! 500 away on landing and on every 5-tick beat.

use super::*;
use crate::game_loop::skills::effects::handle_buff_expire;
use commons::number::ToNumber;
use data::model::components::space::Movement;
use data::model::npc::{NpcAi, NpcIntention};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;

const CASTER: i32 = 3001;
const VICTIM: i32 = 3002;
const CID: u32 = 1;
const VICTIM_CID: u32 = 2;

fn fear_skill(id: i32) -> Skill {
    Skill {
        id,
        name: format!("Fear{id}"),
        target_type: TargetType::Enemy,
        magic_type: 1,
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: format!("FEAR{id}"),
        is_debuff: true,
        effects: vec![SkillEffect::Fear { ticks: 5 }],
        ..Default::default()
    }
}

fn fear_world(id: i32) -> World {
    let (mut world, ..) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(id));
    ingame_caster(&mut world, CID, CASTER, 0, 0);
    ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);
    world
}

fn dest(world: &World, oid: i32) -> Option<(i32, i32)> {
    let moving = world.comp_opt::<Movement>(oid);
    moving.map(|Movement(m)| (m.dest_x, m.dest_y))
}

/// A beat is `5 * 666 ms`, about 34 ticks, shorter than a 500-unit leg, so it
/// usually re-aims mid-leg.
const ONE_BEAT: u64 = 40;

#[test]
fn fear_shoves_the_victim_directly_away_from_the_caster() {
    let mut world = fear_world(9600);

    assert!(
        dest(&world, VICTIM).is_none(),
        "not moving before the fear lands"
    );
    land_skill_on_target(&mut world, 9600, VICTIM);

    let (dx, dy) = dest(&world, VICTIM).expect("the fear started a move");
    assert!(
        (dx - 600).abs() <= 2,
        "flees 500 further from the caster (x 100 -> ~600), got {dx}"
    );
    assert!(
        dy.abs() <= 2,
        "and straight along the caster->victim line, got y {dy}"
    );
}

#[test]
fn fear_keeps_pushing_the_victim_further_each_beat() {
    let mut world = fear_world(9601);

    land_skill_on_target(&mut world, 9601, VICTIM);
    let start_x = pos(&world, VICTIM).0;

    advance_moving(&mut world, ONE_BEAT * 2);
    let after_one = pos(&world, VICTIM).0;
    advance_moving(&mut world, ONE_BEAT * 2);
    let after_two = pos(&world, VICTIM).0;

    assert!(
        after_one > start_x,
        "the first leg ran: {start_x} -> {after_one}"
    );
    assert!(
        after_two > after_one,
        "and the fear kept shoving: {after_one} -> {after_two}"
    );
    assert!(
        pos(&world, VICTIM).1.abs() <= 8,
        "still fleeing along the original bearing"
    );
}

#[test]
fn fear_stops_pushing_once_the_buff_is_gone() {
    let mut world = fear_world(9602);

    land_skill_on_target(&mut world, 9602, VICTIM);
    advance_moving(&mut world, ONE_BEAT * 2);
    handle_buff_expire(&mut world, VICTIM, 9602);

    // Expiry does not halt the leg in flight; it only stops arming new ones.
    for _ in 0..1_000 {
        if !world.objects.has_component::<Movement>(&VICTIM) {
            break;
        }
        advance_moving(&mut world, 1);
    }
    assert!(
        !world.objects.has_component::<Movement>(&VICTIM),
        "the in-flight leg finished"
    );

    let settled = pos(&world, VICTIM);
    advance_moving(&mut world, ONE_BEAT * 4);
    assert_eq!(pos(&world, VICTIM), settled, "no buff, no more shoves");
}

#[test]
fn a_fear_that_does_not_land_moves_nobody() {
    use crate::game_loop::skills::abnormal::has_buff;
    let (mut world, _db, _l) = cast_test_world();
    let resisted = Skill {
        activate_rate: 0,
        ..fear_skill(9608)
    };
    let strong = Skill {
        abnormal_type: "FEAR_STACK".into(),
        abnormal_level: 2,
        effects: vec![SkillEffect::BlockControl],
        ..fear_skill(9609)
    };
    let weak = Skill {
        abnormal_type: "FEAR_STACK".into(),
        ..fear_skill(9610)
    };
    for skill in [&resisted, &strong, &weak] {
        world.data.skill_data.insert_for_test(skill.clone());
    }
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);

    // A 99 fails any land rate the bounds allow.
    world.force_rolls([99; 8]);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &resisted);
    world.clear_forced_rolls();
    assert!(!has_buff(&world, VICTIM, 9608), "the fear was resisted");
    assert!(dest(&world, VICTIM).is_none(), "so nobody is shoved");

    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &strong);
    assert!(has_buff(&world, VICTIM, 9609));
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &weak);
    assert!(
        !has_buff(&world, VICTIM, 9610),
        "the weaker fear is refused"
    );
    assert!(dest(&world, VICTIM).is_none(), "and shoves nobody");
}

#[test]
fn fear_moves_only_the_npcs_that_can_be_feared() {
    const SIEGE_WEAPON: Option<i32> = Some(data::enums::Race::SiegeWeapon as i32);
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9603));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);

    for (i, (type_name, race, servitor, runs)) in [
        ("Monster", None, false, true),
        ("Servitor", None, true, true),
        ("RaidBoss", None, false, false),
        ("Defender", None, false, false),
        ("FortCommander", None, false, false),
        ("SiegeFlag", None, false, false),
        ("Monster", SIEGE_WEAPON, false, false),
        ("Merchant", None, false, false),
    ]
    .into_iter()
    .enumerate()
    {
        let (oid, npc_id) = (NPC_OID + i.to_i32(), 90_010 + i.to_i32());
        let mut t = data::npc_data::default_template(npc_id);
        t.type_name = type_name.into();
        t.race = race;
        world.data.npc_data.insert_for_test(t);
        add_test_npc(&mut world, oid, npc_id, type_name, 40, 100, 0, 0);
        if servitor {
            world.set_summon_owner(oid, servitor_of(CASTER));
        }
        land_skill_on_target(&mut world, 9603, oid);
        let who = format!("{type_name}, race {race:?}, servitor {servitor}");
        assert_eq!(dest(&world, oid).is_some(), runs, "{who}");
        if !runs {
            assert_eq!(
                intention(&world, oid),
                NpcIntention::Active,
                "{who}: its AI is untouched"
            );
        }
    }
}

#[test]
fn feared_mob_stops_thinking_until_it_arrives() {
    let (mut world, _db, _l) = cast_test_world();
    let mut skill = fear_skill(9606);
    // 60 effect ticks put the next beat 40 s on, long after the first leg ends.
    skill.effects = vec![SkillEffect::Fear { ticks: 60 }];
    world.data.skill_data.insert_for_test(skill);
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 90030, "Monster", 40, 100, 0, 0);
    ai_intention_test(&mut world, NPC_OID, NpcIntention::Attack);
    add_hate(&mut world, NPC_OID, CASTER, 100.0, 0.0);

    land_skill_on_target(&mut world, 9606, NPC_OID);
    let (run_x, _) = dest(&world, NPC_OID).expect("the fear starts it running");
    assert!(run_x > 100, "away from the caster, got {run_x}");

    let mut ticks = 0;
    while world.objects.has_component::<Movement>(&NPC_OID) {
        assert_eq!(intention(&world, NPC_OID), NpcIntention::MoveTo);
        assert!(ticks < 200, "the leg ends");
        advance_moving(&mut world, 1);
        ticks += 1;
    }
    let x = pos(&world, NPC_OID).0;
    assert!((x - run_x).abs() <= 2, "ran the whole leg: {x} of {run_x}");
    assert_eq!(
        intention(&world, NPC_OID),
        NpcIntention::Attack,
        "arrived, it goes for its hated target again"
    );
}

#[test]
fn fear_expiry_returns_the_mob_to_active() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9607));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 90040, "Monster", 40, 100, 0, 0);

    land_skill_on_target(&mut world, 9607, NPC_OID);
    assert_eq!(world.comp::<NpcAi>(NPC_OID).intention, NpcIntention::MoveTo);

    handle_buff_expire(&mut world, NPC_OID, 9607);
    assert_eq!(
        world.comp::<NpcAi>(NPC_OID).intention,
        NpcIntention::Active,
        "the mob starts thinking again the moment the fear drops"
    );
}
