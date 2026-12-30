//! Sleep: what wakes a slept player, and what a slept monster ignores.

use super::*;

/// A sleep: `BlockActions` like a stun, but carrying the `<removedOnDamage>`
/// tag every real `Sleep` (1069, 1072, 4046, …) declares.
fn sleep_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cc_world();
    let mut sleep = cc_skill(
        SLEEP_ID,
        SkillEffect::BlockActions {
            allowed_skills: vec![],
        },
        "SLEEP",
    );
    sleep.removed_on_damage = true;
    world.data.skill_data.insert_for_test(sleep);
    (world, db, l)
}

/// The bug this fixes: a slept player stayed action-blocked while the mob that
/// slept them beat on them. Java's `PlayerStatus.reduceHp` calls
/// `stopEffectsOnDamage()` on every hit, so the first blow wakes them — and a
/// slept mob, which makes sleep a pull tool rather than a permanent lock.
///
/// The stun is the control: it carries no `<removedOnDamage>` tag and must
/// survive the identical hit, proving the removal keys off the tag rather than
/// clearing crowd control wholesale.
#[test]
fn a_hit_wakes_a_sleeper_but_leaves_a_stun_alone() {
    for (label, target, skill, stays) in [
        ("a slept player", VICTIM, SLEEP_ID, false),
        ("a slept monster", NPC_OID, SLEEP_ID, false),
        ("a stunned player", VICTIM, STUN_ID, true),
    ] {
        let (mut world, _db, _l) = sleep_world();
        let _rx = caster_and_victim(&mut world);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
        // The 1-in-14 chance of any hit to free a stunned target
        // (`Formulas.calcStunBreak`) is another mechanic, tested separately.
        world.cfg.character.alt_game_stun_break = false;

        land(&mut world, CASTER, target, skill);
        assert!(
            abnormal::is_blocked_from_actions(&world, target),
            "{label}: it landed"
        );
        combat::apply_physical_damage(
            &mut world,
            CASTER,
            target,
            5.0,
            combat::DamageHit::default(),
        );
        assert_eq!(
            abnormal::is_blocked_from_actions(&world, target),
            stays,
            "{label}: the flag after the hit"
        );
        assert_eq!(has_buff(&world, target, skill), stays, "{label}: the buff");
    }
}

/// Java's one asymmetry between the two `reduceHp` overrides:
/// `CreatureStatus` guards the whole wake block with `!isDOT`, while
/// `PlayerStatus` puts `stopEffectsOnDamage()` *above* its `if (!isDOT)` block.
/// So a poison tick wakes a sleeping player but not a sleeping mob.
#[test]
fn a_dot_tick_wakes_a_slept_player_but_not_a_slept_mob() {
    let (mut world, _db, _l) = sleep_world();
    let _rx = caster_and_victim(&mut world);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);

    land(&mut world, CASTER, VICTIM, SLEEP_ID);
    land(&mut world, CASTER, NPC_OID, SLEEP_ID);

    combat::apply_physical_damage(
        &mut world,
        CASTER,
        VICTIM,
        3.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    combat::apply_physical_damage(
        &mut world,
        CASTER,
        NPC_OID,
        3.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );

    assert!(
        !abnormal::is_blocked_from_actions(&world, VICTIM),
        "a DoT tick still wakes a player"
    );
    assert!(
        abnormal::is_blocked_from_actions(&world, NPC_OID),
        "but a DoT tick alone does not rouse a mob"
    );
}
