//! What a hit shakes off in `CreatureStatus.reduceHp` / `PlayerStatus.reduceHp`:
//! a stun (`calcStunBreak`) and a Real Target mark (`calcRealTargetBreak`), on
//! a monster as on a player.

use super::*;

const REAL_TARGET_ID: i32 = 9320;

fn breaks_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cc_world();
    world.data.skill_data.insert_for_test(cc_skill(
        REAL_TARGET_ID,
        SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalDefence,
            data::model::stats::StatModifierType::Diff,
            -10.0,
        )),
        "REAL_TARGET",
    ));
    world.cfg.character.alt_game_stun_break = true;
    (world, db, l)
}

fn caster_strikes(world: &mut World, target: i32) {
    combat::apply_physical_damage(world, CASTER, target, 1.0, combat::DamageHit::default());
}

/// `CreatureStatus.reduceHp` breaks a stun on any creature: a monster rolling
/// `Rnd.get(14) == 0` is freed, as a player is.
#[test]
fn a_hit_can_break_a_monsters_stun() {
    let (mut world, _db, _l) = breaks_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    land(&mut world, CASTER, NPC_OID, STUN_ID);
    assert!(abnormal::is_blocked_from_actions(&world, NPC_OID));

    // The stun roll misses (1), then the Real Target roll (50).
    world.force_rolls([1, 50]);
    caster_strikes(&mut world, NPC_OID);
    assert!(has_buff(&world, NPC_OID, STUN_ID), "13 in 14 hits leave it");

    world.force_rolls([0, 50]);
    caster_strikes(&mut world, NPC_OID);
    assert!(
        !has_buff(&world, NPC_OID, STUN_ID),
        "the 14th frees the mob"
    );
    assert!(!abnormal::is_blocked_from_actions(&world, NPC_OID));
}

/// `calcStunBreak`'s `info.getTime() <= info.getSkill().getAbnormalTime()`: a
/// stun a Skill Mastery proc doubled survives the winning roll until it has
/// burned back down to its normal length.
#[test]
fn a_mastery_doubled_stun_holds_until_it_is_back_to_normal_length() {
    let (mut world, _db, _l) = breaks_world();
    let _rx = caster_and_victim(&mut world);
    land(&mut world, CASTER, VICTIM, STUN_ID);
    // 18 s left on a 9 s stun: the doubled duration.
    let now = world.tick;
    for b in &mut world.comp_mut::<Buffs>(VICTIM).0 {
        if b.skill_id == STUN_ID {
            b.expires_at_tick = now + 180;
        }
    }
    world.force_rolls([0, 50]);
    caster_strikes(&mut world, VICTIM);
    assert!(
        has_buff(&world, VICTIM, STUN_ID),
        "18 s left > the stun's 9 s"
    );

    // Ten seconds on, 8 s remain — within the normal length.
    world.tick += 100;
    world.force_rolls([0, 50]);
    caster_strikes(&mut world, VICTIM);
    assert!(!has_buff(&world, VICTIM, STUN_ID));
}

/// `calcRealTargetBreak`: `Rnd.get(100) <= 3` strips the mark, on a player and
/// on a monster; a `DoT` tick never rolls.
#[test]
fn a_hit_can_strip_a_real_target_mark() {
    let (mut world, _db, _l) = breaks_world();
    let _rx = caster_and_victim(&mut world);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    land(&mut world, CASTER, VICTIM, REAL_TARGET_ID);
    land(&mut world, CASTER, NPC_OID, REAL_TARGET_ID);

    world.force_rolls([4]);
    caster_strikes(&mut world, VICTIM);
    assert!(has_buff(&world, VICTIM, REAL_TARGET_ID), "4 keeps it");
    world.force_rolls([3]);
    caster_strikes(&mut world, VICTIM);
    assert!(!has_buff(&world, VICTIM, REAL_TARGET_ID), "3 strips it");

    world.force_rolls([0]);
    combat::apply_physical_damage(
        &mut world,
        CASTER,
        NPC_OID,
        1.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert!(
        has_buff(&world, NPC_OID, REAL_TARGET_ID),
        "a DoT tick does not roll"
    );
    // The tick woke the monster, whose think in the blow may have drawn the
    // pinned roll; pin it again for the hit.
    world.clear_forced_rolls();
    world.force_rolls([0]);
    caster_strikes(&mut world, NPC_OID);
    assert!(!has_buff(&world, NPC_OID, REAL_TARGET_ID));
}

/// `PlayerStatus.reduceHp` returns on `DUELIST_FURY` without `FACEOFF` before
/// it reaches `calcStunBreak` / `calcRealTargetBreak`: a hit the Fury soaks
/// rolls nothing and strips nothing.
#[test]
fn an_unfaced_duelist_fury_keeps_its_real_target_mark() {
    let (mut world, _db, _l) = breaks_world();
    let _rx = caster_and_victim(&mut world);
    land(&mut world, CASTER, VICTIM, REAL_TARGET_ID);
    give_flag_buff(
        &mut world,
        VICTIM,
        10319,
        data::model::skill::effect_flag::DUELIST_FURY,
    );
    // 0 would strip the mark, were it rolled.
    world.force_rolls([0]);
    caster_strikes(&mut world, VICTIM);
    assert!(
        has_buff(&world, VICTIM, REAL_TARGET_ID),
        "the Fury soaked the hit"
    );
    world.clear_forced_rolls();
}
