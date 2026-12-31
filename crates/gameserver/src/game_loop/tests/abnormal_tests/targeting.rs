use super::*;

#[test]
fn target_cancel_clears_the_target_and_aborts() {
    let (mut world, _db, _l) = cc2_world();
    let (_out, mut vout) = caster_and_victim(&mut world);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);

    world.comp_mut::<TargetRef>(VICTIM).0 = Some(NPC_OID);
    use_magic(&mut world, VICTIM_CID, VICTIM, 91, false, false);
    assert!(world.objects.has_component::<Casting>(&VICTIM));
    drain(&mut vout);

    // `TargetCancel` rolls `magicLevel + chance - targetLevel`, so even 100
    // chance can fail: force the magic-crit throwaway and a winning roll.
    world.force_rolls([0, 0]);
    land(&mut world, CASTER, VICTIM, TCANCEL_ID);
    assert_eq!(
        world.comp::<TargetRef>(VICTIM).0,
        None,
        "the target is dropped"
    );
    assert!(
        !world.objects.has_component::<Casting>(&VICTIM),
        "and the cast is aborted"
    );
}

fn selected_after_cancel(roll: i32, prepare: impl FnOnce(&mut World, &mut Skill)) -> Option<i32> {
    let (mut world, _db, _l) = cc2_world();
    let _rx = caster_and_victim(&mut world);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    world.comp_mut::<TargetRef>(VICTIM).0 = Some(NPC_OID);
    let mut skill = skill_by_id(&world, TCANCEL_ID, 1).unwrap();
    prepare(&mut world, &mut skill);
    world.force_roll(roll);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &skill);
    world.comp::<TargetRef>(VICTIM).0
}

#[test]
fn target_cancel_is_refused_by_invincibility_a_zero_chance_and_a_high_level() {
    assert_eq!(selected_after_cancel(0, |_, _| {}), None, "nothing refuses");
    for abnormal in [
        "ABNORMAL_INVINCIBILITY",
        "INVINCIBILITY_SPECIAL",
        "INVINCIBILITY",
    ] {
        let kept = selected_after_cancel(0, |world, _| {
            let shield = cc_skill(9320, SkillEffect::BlockControl, abnormal);
            world.data.skill_data.insert_for_test(shield);
            land(world, CASTER, VICTIM, 9320);
        });
        assert_eq!(kept, Some(NPC_OID), "{abnormal} vetoes the cancel");
    }
    let kept = selected_after_cancel(0, |_, skill| {
        skill.effects = vec![SkillEffect::TargetCancel { chance: 0 }];
    });
    assert_eq!(kept, Some(NPC_OID), "a 0 % cancel");
    let kept = selected_after_cancel(0, |world, _| set_level(world, VICTIM, 100));
    assert_eq!(kept, Some(NPC_OID), "a level-100 target");
}

#[test]
fn a_trait_or_element_resistance_lowers_the_target_cancel_chance() {
    use data::model::skill::traits::TraitType;
    use data::model::stats::Element;

    let shock = |resist: bool| {
        selected_after_cancel(60, |world, skill| {
            skill.trait_type = TraitType::Shock;
            if resist {
                effects::merge_defence_traits(world, VICTIM, &[(TraitType::Shock, 0.5)]);
            }
        })
    };
    // The attribute bonus floors at 0.75: about 71 against 95, so a roll of 80
    // separates them.
    let fire = |resist: bool| {
        selected_after_cancel(80, |world, skill| {
            skill.attribute_type = Some(Element::Fire);
            skill.attribute_value = 20;
            if resist {
                let mods = world.comp_mut::<model::components::stats::StatModifiers>(VICTIM);
                *mods.add.entry(Stat::FireRes).or_insert(0.0) += 300.0;
            }
        })
    };
    for (label, plain, resisted) in [
        ("trait", shock(false), shock(true)),
        ("element", fire(false), fire(true)),
    ] {
        assert_eq!(plain, None, "{label}: unresisted, the cancel lands");
        assert_eq!(resisted, Some(NPC_OID), "{label}: resisted");
    }
}

#[test]
fn untargetable_sits_on_the_target_and_targeting_disabled_on_the_clicker() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        9325,
        SkillEffect::Untargetable,
        "UNTARGETABLE",
    ));
    world.data.skill_data.insert_for_test(cc_skill(
        9326,
        SkillEffect::DisableTargeting,
        "TARGETING_DISABLED",
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let click = |world: &mut World| {
        world.comp_mut::<TargetRef>(CASTER).0 = None;
        handle_action(world, CID, &action_body(NPC_OID, 0));
        world.comp::<TargetRef>(CASTER).0
    };

    for (skill, bearer, why) in [
        (9325, NPC_OID, "an untargetable mob cannot be selected"),
        (
            9326,
            CASTER,
            "a player with targeting disabled selects nothing",
        ),
    ] {
        assert_eq!(click(&mut world), Some(NPC_OID), "selected without {skill}");
        land(&mut world, CASTER, bearer, skill);
        assert_eq!(click(&mut world), None, "{why}");
        effects::handle_buff_expire(&mut world, bearer, skill);
    }
    assert_eq!(click(&mut world), Some(NPC_OID), "and both end");

    land(&mut world, CASTER, NPC_OID, 9326);
    land(&mut world, CASTER, CASTER, 9325);
    assert_eq!(click(&mut world), Some(NPC_OID));
}

#[test]
fn targeting_effects_drop_the_selections_they_forbid() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        9327,
        SkillEffect::DisableTargeting,
        "TARGETING_DISABLED",
    ));
    world.data.skill_data.insert_for_test(cc_skill(
        9328,
        SkillEffect::Untargetable,
        "UNTARGETABLE",
    ));
    let _rx = caster_and_victim(&mut world);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);

    world.comp_mut::<TargetRef>(VICTIM).0 = Some(NPC_OID);
    world.objects.add_components(
        &VICTIM,
        Intent(model::PlayerIntent::Attack {
            target_object_id: NPC_OID,
        }),
    );
    land(&mut world, CASTER, VICTIM, 9327);
    assert_eq!(
        world.comp::<TargetRef>(VICTIM).0,
        None,
        "the disabled player lets go of the mob"
    );
    assert!(
        !world.objects.has_component::<Intent>(&VICTIM),
        "and stops attacking it"
    );

    effects::handle_buff_expire(&mut world, VICTIM, 9327);
    world.comp_mut::<TargetRef>(VICTIM).0 = Some(CASTER);
    land(&mut world, CASTER, CASTER, 9328);
    assert_eq!(
        world.comp::<TargetRef>(VICTIM).0,
        None,
        "nobody keeps an untargetable player selected"
    );
}

#[test]
fn target_me_locks_a_playable_and_ignores_a_monster() {
    let (mut world, _db, _l) = cc2_world();
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(9331, SkillEffect::TargetMe, "TARGET_ME"));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let victim = 5951;
    let _v = ingame_player_access(&mut world, 2, victim, 0);

    land(&mut world, CASTER, NPC_OID, 9331);
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::LockedTarget>(&NPC_OID),
        "Java's isPlayable() guard means a mob is never locked by TargetMe"
    );

    land(&mut world, CASTER, victim, 9331);
    assert_eq!(
        world.comp::<TargetRef>(victim).0,
        Some(CASTER),
        "the victim's selection is dragged onto the taunter"
    );
    assert_eq!(
        world
            .objects
            .get_component::<model::components::combat::LockedTarget>(&victim)
            .map(|l| l.0),
        Some(CASTER),
        "…and locked"
    );

    effects::handle_buff_expire(&mut world, victim, 9331);
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::LockedTarget>(&victim),
        "the lock must not outlive the taunt"
    );
}

#[test]
fn a_resisted_target_me_locks_nothing() {
    let (mut world, _db, _l) = cc2_world();
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(9333, SkillEffect::TargetMe, "TARGET_ME"));
    let _rx = caster_and_victim(&mut world);

    land(&mut world, CASTER, VICTIM, DBLOCK_ID);
    land(&mut world, CASTER, VICTIM, 9333);
    assert!(!has_buff(&world, VICTIM, 9333), "the taunt is refused");
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::LockedTarget>(&VICTIM),
        "and a refused taunt locks nothing"
    );
    assert_ne!(
        world.comp::<TargetRef>(VICTIM).0,
        Some(CASTER),
        "nor drags the selection"
    );
}

#[test]
fn a_locked_target_cannot_click_a_different_npc() {
    let (mut world, _db, _l) = cc2_world();
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(9332, SkillEffect::TargetMe, "TARGET_ME"));
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let other_npc = NPC_OID + 1;
    add_test_npc(&mut world, other_npc, 20001, "Monster", 5, 120, 0, 0);

    world
        .objects
        .add_components(&CASTER, model::components::combat::LockedTarget(NPC_OID));
    drain(&mut out);
    handle_action(&mut world, CID, &action_body(other_npc, 0));
    let pkts = drain(&mut out);
    assert!(
        has_system_message(&pkts, server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY),
        "the refusal is explained, not silent"
    );
    assert_ne!(
        world.comp::<TargetRef>(CASTER).0,
        Some(other_npc),
        "and the selection did not move"
    );

    handle_action(&mut world, CID, &action_body(NPC_OID, 0));
    assert_eq!(
        world.comp::<TargetRef>(CASTER).0,
        Some(NPC_OID),
        "the taunter is exactly who you are allowed to click"
    );
}

#[test]
fn a_locked_target_cannot_be_cancelled() {
    let (mut world, _db, _l) = cc2_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    handle_action(&mut world, CID, &action_body(NPC_OID, 0));
    world
        .objects
        .add_components(&CASTER, model::components::combat::LockedTarget(NPC_OID));
    drain(&mut out);

    handle_request_target_canceld(&mut world, CID, &target_canceld_body(true));

    assert!(
        has_system_message(
            &drain(&mut out),
            server_packets::sm_ids::FAILED_TO_REMOVE_ENMITY
        ),
        "the refusal is explained"
    );
    assert_eq!(
        world.comp::<TargetRef>(CASTER).0,
        Some(NPC_OID),
        "and the taunter stays selected"
    );
}

#[test]
fn an_undead_aura_spares_the_living_and_the_caster() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let ally = CASTER + 1;
    let _a = ingame_player(&mut world, CID + 1, ally, 40, 0, 0);

    let undead = NPC_OID;
    let living = NPC_OID + 1;
    add_test_npc(&mut world, undead, 90201, "Monster", 20, 60, 0, 0);
    add_test_npc(&mut world, living, 90202, "Monster", 20, 80, 0, 0);
    {
        let mut t = world.data.npc_data.get(90201).cloned().unwrap();
        t.race = Some(data::enums::Race::Undead.ordinal());
        world.data.npc_data.insert_for_test(t);
    }

    let passes = |world: &World, oid: i32| {
        affect::passes_affect_object(world, CASTER, oid, AffectObject::UndeadRealEnemy)
    };

    assert!(
        passes(&world, undead),
        "an undead mob is the intended target"
    );
    assert!(!passes(&world, living), "a living mob is not");
    assert!(!passes(&world, ally), "and neither is a friendly player");
    assert!(
        !passes(&world, CASTER),
        "\"you are not an enemy of yourself\""
    );
}

#[test]
fn the_others_target_type_refuses_the_caster_with_its_own_message() {
    const STANCE: i32 = 9335;
    let (mut world, _db, _l) = cc2_world();
    let mut stance = cc_skill(STANCE, SkillEffect::Root, "STANCE");
    stance.target_type = TargetType::Others;
    stance.effect_point = 100;
    stance.is_debuff = false;
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    learn_skill(&mut world, CASTER, &stance);
    let mut cast_on = |target: i32| {
        world.comp_mut::<TargetRef>(CASTER).0 = Some(target);
        drain(&mut out);
        use_magic(&mut world, CID, CASTER, STANCE, false, false);
        (
            world.objects.has_component::<Casting>(&CASTER),
            has_system_message(
                &drain(&mut out),
                server_packets::sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF,
            ),
        )
    };

    assert_eq!(cast_on(CASTER), (false, true), "refused, and told why");
    assert_eq!(cast_on(VICTIM), (true, false), "another player is fine");
}
