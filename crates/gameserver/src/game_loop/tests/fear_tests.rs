//! `Fear` — forced flight (G19).
//!
//! Java `handlers/effecthandlers/Fear.java`. The whole mechanic is movement:
//! `EffectFlag.FEAR` has no reader anywhere in the Java tree and `EVT_AFRAID`
//! has no handler, so a feared creature is *not* gated out of acting — it is
//! simply shoved 500 units away on landing and again on every 5-tick beat.

use super::*;
use crate::game_loop::skills::effects::handle_buff_expire;
use data::model::components::space::Movement;
use data::model::npc::{NpcAi, NpcIntention};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};

const CASTER: i32 = 3001;
const VICTIM: i32 = 3002;
const CID: u32 = 1;
const VICTIM_CID: u32 = 2;

/// A `Fear`-only skill, so the assertions can't be satisfied by some other
/// effect on the same skill. The real dist skills pair `Fear` with
/// `BlockControl` (and sometimes `Lethal`); `real_dist_fear_skill_*` below
/// covers that shape.
fn fear_skill(id: i32) -> Skill {
    Skill {
        without_action: false,
        trait_type: model::skill::traits::TraitType::None,
        item_consume_id: 0,
        item_consume_count: 0,
        id,
        level: 1,
        name: format!("Fear{id}"),
        operate_type: OperateType::Active,
        is_continuous: false,
        target_type: TargetType::Enemy,
        magic_type: 1,
        magic_level: 0,
        effect_point: 0,
        cast_range: 0,
        effect_range: 0,
        hit_time: 0,
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        // Long enough that natural expiry never races the tick assertions.
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: format!("FEAR{id}"),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        can_be_dispelled: true,
        is_debuff: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        effects: vec![SkillEffect::Fear { ticks: 5 }],
        ..Default::default()
    }
}

fn dest(world: &World, oid: i32) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<Movement>(&oid)
        .map(|Movement(m)| (m.dest_x, m.dest_y))
}

/// One fear beat is `5 * 666 ms` ≈ 3330 ms ≈ 34 game ticks. A 500-unit leg
/// takes a little longer than that at ordinary run speed, so a beat generally
/// lands mid-leg and re-aims it — which is exactly Java's behaviour.
const ONE_BEAT: u64 = 40;

// ---------------------------------------------------------------------------
// The shove itself
// ---------------------------------------------------------------------------

/// `Fear.onStart` → `fearAction(effector, effected)`: the victim runs *directly
/// away from the caster*, 500 units along the caster→victim bearing. With the
/// caster at the origin and the victim due east of them, that is straight
/// further east — same y, x + 500.
#[test]
fn fear_shoves_the_victim_directly_away_from_the_caster() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9600));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);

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

/// `onActionTime` passes `null` for the effector, so each repeat steers by the
/// victim's **own heading** rather than re-aiming away from the caster. The
/// heading was set by the first shove, so the victim keeps going the same way:
/// each beat moves them further out, monotonically.
#[test]
fn fear_keeps_pushing_the_victim_further_each_beat() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9601));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);

    land_skill_on_target(&mut world, 9601, VICTIM);
    let start_x = pos(&world, VICTIM).0;

    // Let the first leg run out, then take a reading after each of two beats.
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

/// The chain is the buff's: once the fear expires nothing reschedules, so the
/// victim stops where they are. (The tick handler bails on a missing buff — the
/// same contract the DoT chain has.)
#[test]
fn fear_stops_pushing_once_the_buff_is_gone() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9602));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);

    land_skill_on_target(&mut world, 9602, VICTIM);
    advance_moving(&mut world, ONE_BEAT * 2);
    handle_buff_expire(&mut world, VICTIM, 9602);

    // Let the leg that was already in flight run itself out — expiry doesn't
    // teleport anyone to a halt, it just stops arming new legs.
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

    // Well past several beats' worth: nothing shoves the victim again.
    let settled = pos(&world, VICTIM);
    advance_moving(&mut world, ONE_BEAT * 4);
    assert_eq!(pos(&world, VICTIM), settled, "no buff, no more shoves");
}

/// `Fear.onStart` runs only for a fear that landed: a resisted one moves
/// nobody. (The first shove used to fire from the instant pass, ahead of the
/// land roll, so a resisted fear still threw its victim.)
#[test]
fn a_resisted_fear_moves_nobody() {
    let (mut world, _db, _l) = cast_test_world();
    let mut skill = fear_skill(9608);
    skill.activate_rate = 0;
    world.data.skill_data.insert_for_test(skill.clone());
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);

    // A 99 fails any land rate the bounds allow.
    world.force_rolls([99; 8]);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &skill);
    assert!(
        !crate::game_loop::skills::abnormal::has_buff(&world, VICTIM, 9608),
        "the fear was resisted"
    );
    assert!(dest(&world, VICTIM).is_none(), "so nobody is shoved");
}

/// A fear out-stacked by a stronger one of the same abnormal type is refused
/// (`EffectList.addActive`), and a refused buff starts nothing.
#[test]
fn an_out_stacked_fear_moves_nobody() {
    let (mut world, _db, _l) = cast_test_world();
    let mut strong = fear_skill(9609);
    strong.abnormal_type = "FEAR_STACK".into();
    strong.abnormal_level = 2;
    strong.effects = vec![SkillEffect::BlockControl];
    let mut weak = fear_skill(9610);
    weak.abnormal_type = "FEAR_STACK".into();
    world.data.skill_data.insert_for_test(strong.clone());
    world.data.skill_data.insert_for_test(weak.clone());
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_player(&mut world, VICTIM_CID, VICTIM, 100, 0, 0);

    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &strong);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, VICTIM, 9609
    ));
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &weak);
    assert!(
        !crate::game_loop::skills::abnormal::has_buff(&world, VICTIM, 9610),
        "the weaker fear is refused"
    );
    assert!(dest(&world, VICTIM).is_none(), "and shoves nobody");
}

// ---------------------------------------------------------------------------
// canStart
// ---------------------------------------------------------------------------

/// `Fear.canStart` bails on `effected.isRaid()` — a raid boss is never feared,
/// the same immunity `Mute` has. Without it a single fear would walk a boss out
/// of its own lair.
#[test]
fn fear_never_moves_a_raid_boss() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9603));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 90001, "RaidBoss", 40, 100, 0, 0);

    land_skill_on_target(&mut world, 9603, NPC_OID);
    assert!(dest(&world, NPC_OID).is_none(), "a raid boss does not flee");
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&NPC_OID)
            .map(|ai| ai.intention),
        Some(NpcIntention::Active),
        "and its AI is untouched"
    );
}

/// The siege-defence exemption: `Defender`/`FortCommander`/`SiegeFlag` are all
/// `Attackable`, so without Java's explicit carve-out a fear would scatter a
/// castle's stationed defenders off the wall.
#[test]
fn fear_never_moves_siege_defenders() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9604));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);

    for (i, type_name) in ["Defender", "FortCommander", "SiegeFlag"]
        .iter()
        .enumerate()
    {
        let oid = NPC_OID + i as i32;
        add_test_npc(&mut world, oid, 90010 + i as i32, type_name, 40, 100, 0, 0);
        land_skill_on_target(&mut world, 9604, oid);
        assert!(dest(&world, oid).is_none(), "{type_name} holds its post");
    }
}

/// `getRace() != Race.SIEGE_WEAPON`: a siege golem is an `Attackable` too, and
/// is not to be pushed around. The same monster without the race runs.
#[test]
fn fear_never_moves_a_siege_weapon() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9611));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);

    for (oid, npc_id, race) in [
        (NPC_OID, 90015, Some(data::enums::Race::SiegeWeapon as i32)),
        (NPC_OID + 1, 90016, None),
    ] {
        let mut t = data::npc_data::default_template(npc_id);
        t.type_name = "Monster".into();
        t.race = race;
        world.data.npc_data.insert_for_test(t);
        add_test_npc(&mut world, oid, npc_id, "Monster", 40, 100, 0, 0);
        land_skill_on_target(&mut world, 9611, oid);
        assert_eq!(dest(&world, oid).is_none(), race.is_some(), "race {race:?}");
    }
}

/// A plain non-`Attackable` NPC (a merchant) is outside Java's
/// `isPlayer() || isSummon() || isAttackable()` set, so it is not fearable
/// either — the effect simply never starts.
#[test]
fn fear_does_not_move_a_non_attackable_npc() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9605));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 90020, "Merchant", 40, 100, 0, 0);

    land_skill_on_target(&mut world, 9605, NPC_OID);
    assert!(
        dest(&world, NPC_OID).is_none(),
        "a merchant is not fearable"
    );
}

// ---------------------------------------------------------------------------
// The NPC AI half
// ---------------------------------------------------------------------------

/// The load-bearing bit of the NPC port: `AttackableAI.onEvtThink`'s switch has
/// no `AI_INTENTION_MOVE_TO` case, so a fleeing mob thinks about nothing while
/// it runs. Without that gate the next think tick re-issues a chase and the mob
/// simply walks back to its victim — the flee would be invisible.
///
/// `onEvtArrived` then puts it back on `Active` and thinks at once, which picks
/// up the hate again.
#[test]
fn feared_mob_stops_thinking_until_it_arrives() {
    let (mut world, _db, _l) = cast_test_world();
    let mut skill = fear_skill(9606);
    // The next beat (40 s) comes long after the end of the first leg.
    skill.effects = vec![SkillEffect::Fear { ticks: 60 }];
    world.data.skill_data.insert_for_test(skill);
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 90030, "Monster", 40, 100, 0, 0);
    // Aggroed onto the caster: this is what would drag it back mid-flight.
    ai_intention_test(&mut world, NPC_OID, NpcIntention::Attack);
    add_hate(&mut world, NPC_OID, CASTER, 100.0, 0.0);

    land_skill_on_target(&mut world, 9606, NPC_OID);
    let (run_x, _) = dest(&world, NPC_OID).expect("the fear starts it running");
    assert!(run_x > 100, "away from the caster, got {run_x}");

    // 500 units at an NPC's walk are some 85 ticks.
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

/// `Fear.onExit`: `if (!effected.isPlayer()) notifyEvent(EVT_THINK)` — a mob
/// whose fear runs out mid-flight is still parked on `MoveTo`, whose think arm
/// does nothing. Without the re-think it would finish its last leg before ever
/// re-engaging.
#[test]
fn fear_expiry_returns_the_mob_to_active() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(fear_skill(9607));
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 90040, "Monster", 40, 100, 0, 0);

    land_skill_on_target(&mut world, 9607, NPC_OID);
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&NPC_OID)
            .unwrap()
            .intention,
        NpcIntention::MoveTo
    );

    handle_buff_expire(&mut world, NPC_OID, 9607);
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&NPC_OID)
            .unwrap()
            .intention,
        NpcIntention::Active,
        "the mob starts thinking again the moment the fear drops"
    );
}

// ---------------------------------------------------------------------------
// Real dist data
// ---------------------------------------------------------------------------

/// The real skills parse to a `Fear` effect alongside the `BlockControl` they
/// all carry. The pairing is why this was a *quiet* gap: the buff already
/// landed (icon, duration, `BLOCK_CONTROL`) off `BlockControl` alone, so the
/// debuff looked like it worked — it just never moved anyone.
#[test]
fn real_dist_fear_skills_parse_a_fear_effect() {
    let skills = dist::skills();

    // Horror 65, Banish Undead 405, Banish Seraph 450, Fear 1092, Curse Fear
    // 1169, Word of Fear 1272, Mass Curse Fear 1381, Turn Undead 1400 — every
    // learnable `Fear` instance in this dist.
    for id in [65, 405, 450, 1092, 1169, 1272, 1381, 1400] {
        let skill = skills
            .get(id, 1)
            .unwrap_or_else(|| panic!("skill {id} loads"));
        assert!(
            skill
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::Fear { ticks: 5 })),
            "skill {id} carries Fear with Java's hard-coded 5 ticks: {:?}",
            skill.effects
        );
        assert!(
            skill
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::BlockControl)),
            "skill {id} still carries its BlockControl too"
        );
        assert!(
            skill.effect_flags() & model::skill::effect_flag::FEAR != 0,
            "skill {id} contributes the FEAR flag"
        );
    }
}
