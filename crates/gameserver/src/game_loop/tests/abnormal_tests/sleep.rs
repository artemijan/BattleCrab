use super::*;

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
