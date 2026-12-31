use super::*;
use commons::number::ToNumber;

#[test]
fn a_stun_blocks_actions_and_a_root_only_movement_while_they_last() {
    for (label, skill, blocks_actions) in [("stun", STUN_ID, true), ("root", ROOT_ID, false)] {
        let (mut world, _db, _l) = cc_world();
        let _rx = caster_and_victim(&mut world);

        land(&mut world, CASTER, VICTIM, skill);
        assert!(has_buff(&world, VICTIM, skill), "{label}: lands as a buff");
        assert_eq!(
            abnormal::is_blocked_from_actions(&world, VICTIM),
            blocks_actions,
            "{label}: actions"
        );
        assert!(
            abnormal::is_movement_disabled(&world, VICTIM),
            "{label}: movement stops"
        );

        effects::handle_buff_expire(&mut world, VICTIM, skill);
        assert_eq!(abnormal::flags_of(&world, VICTIM), 0, "{label}: mask clear");
        assert!(
            !abnormal::is_blocked_from_actions(&world, VICTIM),
            "{label}: free to act"
        );
    }
}

#[test]
fn a_stun_and_a_root_stop_a_walk_and_refuse_the_next() {
    for (label, skill) in [("stun", STUN_ID), ("root", ROOT_ID)] {
        let (mut world, _db, _l) = cc_world();
        let (_out, mut vout) = caster_and_victim(&mut world);
        let walks = |world: &mut World, x: i32| {
            handle_move_to_location(world, VICTIM_CID, &move_body((x, 0, 0), (50, 0, 0), 1));
            world.objects.has_component::<Movement>(&VICTIM)
        };
        assert!(walks(&mut world, 500), "{label}: walks when unimpaired");

        land(&mut world, CASTER, VICTIM, skill);
        assert!(
            !world.objects.has_component::<Movement>(&VICTIM),
            "{label}: halts the walk in flight"
        );
        drain(&mut vout);

        assert!(!walks(&mut world, 900), "{label}: the request is refused");
        if skill == STUN_ID {
            let pkts = drain(&mut vout);
            assert!(!has_opcode(&pkts, server_packets::opcodes::STOP_MOVE));
            assert!(pkts.contains(&server_packets::action_failed()));
        }
    }
}

#[test]
fn stun_blocks_casting_but_root_does_not() {
    let (mut world, _db, _l) = cc_world();
    let (_out, mut vout) = caster_and_victim(&mut world);
    drain(&mut vout);

    land(&mut world, CASTER, VICTIM, STUN_ID);
    use_magic(&mut world, VICTIM_CID, VICTIM, 91, false, false);
    assert!(
        !world.objects.has_component::<Casting>(&VICTIM),
        "a stunned player cannot cast"
    );

    effects::handle_buff_expire(&mut world, VICTIM, STUN_ID);
    land(&mut world, CASTER, VICTIM, ROOT_ID);
    use_magic(&mut world, VICTIM_CID, VICTIM, 91, false, false);
    assert!(
        world.objects.has_component::<Casting>(&VICTIM),
        "a rooted player can still cast"
    );
}

#[test]
fn stun_interrupts_an_in_flight_cast_and_movement() {
    let (mut world, _db, _l) = cc_world();
    let (_out, mut vout) = caster_and_victim(&mut world);
    drain(&mut vout);

    use_magic(&mut world, VICTIM_CID, VICTIM, 91, false, false);
    handle_move_to_location(
        &mut world,
        VICTIM_CID,
        &move_body((900, 0, 0), (50, 0, 0), 1),
    );
    assert!(world.objects.has_component::<Casting>(&VICTIM));

    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(
        !world.objects.has_component::<Casting>(&VICTIM),
        "the in-flight cast is aborted"
    );
    assert!(
        !world.objects.has_component::<Movement>(&VICTIM),
        "and the victim is frozen in place"
    );
}

#[test]
fn a_stun_mid_swing_drops_the_hit_that_was_already_in_flight() {
    use crate::game_loop::combat::{abort_attack, do_auto_attack, handle_attack_hit};
    use data::model::components::combat::AttackState;
    use network::server_packets::sm_ids;

    let (mut world, _db, _l) = cc_world();
    let (_out, mut vout) = caster_and_victim(&mut world);

    do_auto_attack(&mut world, VICTIM, CASTER);
    let queued = world.comp::<AttackState>(VICTIM).swing_seq;
    land(&mut world, CASTER, VICTIM, STUN_ID);
    let after_stun = world.comp::<AttackState>(VICTIM).swing_seq;
    assert_ne!(
        after_stun, queued,
        "the stun aborts the swing — Java's `abortAttack()` inside `startStunning`"
    );

    let landed = |w: &mut World, rx: &mut _, seq: u64| {
        drain(rx);
        handle_attack_hit(w, VICTIM, CASTER, 25, false, false, seq);
        has_system_message(&drain(rx), sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2)
    };
    assert!(
        !landed(&mut world, &mut vout, queued),
        "the pre-stun swing is discarded when it fires"
    );
    assert!(
        landed(&mut world, &mut vout, after_stun),
        "…and the guard is the *stale counter*, not a blanket refusal to hit"
    );

    drain(&mut vout);
    abort_attack(&mut world, VICTIM);
    assert!(drain(&mut vout).contains(&network::server_packets::action_failed()));
    assert!(
        !landed(&mut world, &mut vout, after_stun),
        "any `abort_attack` invalidates the hits queued before it"
    );
}

#[test]
fn a_stun_broadcasts_magic_skill_canceled_to_stop_the_animation() {
    use server_packets::opcodes::MAGIC_SKILL_CANCELED;
    let (mut world, _db, _l) = cc_world();
    let (mut out, mut vout) = caster_and_victim(&mut world);

    use_magic(&mut world, VICTIM_CID, VICTIM, 91, false, false);
    assert!(world.objects.has_component::<Casting>(&VICTIM));
    drain(&mut out);
    drain(&mut vout);

    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(
        subject_ids(&drain(&mut vout), MAGIC_SKILL_CANCELED).contains(&VICTIM),
        "the victim's own client must be told to drop the cast animation"
    );
    assert!(
        subject_ids(&drain(&mut out), MAGIC_SKILL_CANCELED).contains(&VICTIM),
        "and so must everyone watching (the broadcast includes self)"
    );

    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let mob_skill = skill_by_id(&world, 91, 1).expect("registered");
    // On itself: a monster refuses a self-buff aimed at a player.
    crate::game_loop::npc::cast::start_cast(&mut world, NPC_OID, NPC_OID, &mob_skill);
    assert!(
        world.objects.has_component::<Casting>(&NPC_OID),
        "the mob is mid-cast"
    );
    drain(&mut out);

    land(&mut world, CASTER, NPC_OID, STUN_ID);
    assert!(
        !world.objects.has_component::<Casting>(&NPC_OID),
        "the mob's cast is dropped"
    );
    assert!(
        subject_ids(&drain(&mut out), MAGIC_SKILL_CANCELED).contains(&NPC_OID),
        "and the observer is told to stop drawing it"
    );
}

#[test]
fn stunned_monster_stops_acting() {
    let (mut world, _db, _l) = cc_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    let mut swings = |world: &mut World| {
        drain(&mut out);
        advance_world(world, 30);
        drain(&mut out)
            .iter()
            .filter(|p| is_for(p, server_packets::opcodes::ATTACK, NPC_OID))
            .count()
    };

    hit(&mut world, CASTER, NPC_OID);
    assert!(swings(&mut world) > 0, "baseline: it fights back");

    land(&mut world, CASTER, NPC_OID, STUN_ID);
    assert_eq!(swings(&mut world), 0, "no swing while stunned");
    assert!(
        !world.objects.has_component::<Movement>(&NPC_OID),
        "a stunned mob neither chases nor wanders"
    );

    effects::handle_buff_expire(&mut world, NPC_OID, STUN_ID);
    assert!(
        swings(&mut world) > 0,
        "and it fights on when the stun ends"
    );
}

#[test]
fn aoe_stun_blocks_the_whole_cluster() {
    let (mut world, _db, _l) = cc_world();
    let mut aoe = cc_skill(
        9302,
        SkillEffect::BlockActions {
            allowed_skills: vec![],
        },
        "STUN",
    );
    aoe.affect_scope = AffectScope::PointBlank;
    aoe.affect_object = AffectObject::NotFriend;
    aoe.affect_range = 300;
    aoe.target_type = TargetType::Self_;
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    learn_skill(&mut world, CASTER, &aoe);

    let (a, b) = (NPC_OID, NPC_OID + 1);
    add_test_npc(&mut world, a, 20001, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, b, 20001, "Monster", 5, 200, 0, 0);
    let far = NPC_OID + 2;
    add_test_npc(&mut world, far, 20001, "Monster", 5, 5000, 0, 0);
    drain(&mut out);

    use_magic(&mut world, CID, CASTER, 9302, false, false);
    advance_ticks(&mut world, 60);

    assert!(
        abnormal::is_blocked_from_actions(&world, a),
        "mob in the sweep is stunned"
    );
    assert!(
        abnormal::is_blocked_from_actions(&world, b),
        "so is the second one"
    );
    assert!(
        !abnormal::is_blocked_from_actions(&world, far),
        "the one outside is not"
    );
}

#[test]
fn mute_blocks_magic_and_physical_mute_blocks_the_rest() {
    const MAGIC: i32 = 91;
    const PHYSICAL: i32 = 9334;
    let (mut world, _db, _l) = cc2_world();
    let mut physical = cc_skill(PHYSICAL, SkillEffect::Root, "PHYSICAL_SELF");
    physical.magic_type = 0;
    physical.target_type = TargetType::Self_;
    physical.effect_point = 100;
    physical.is_debuff = false;
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    learn_skill(&mut world, CASTER, &physical);
    let casts = |world: &mut World, skill: i32| {
        use_magic(world, CID, CASTER, skill, false, false);
        let started = world.objects.has_component::<Casting>(&CASTER);
        stop_casting(world, CASTER);
        started
    };

    land(&mut world, CASTER, CASTER, MUTE_ID);
    assert!(
        !casts(&mut world, MAGIC),
        "a silenced caster can't cast magic"
    );
    assert!(
        casts(&mut world, PHYSICAL),
        "but the silence leaves a physical skill alone"
    );
    effects::handle_buff_expire(&mut world, CASTER, MUTE_ID);
    assert!(casts(&mut world, MAGIC), "and can once the silence ends");

    land(&mut world, CASTER, CASTER, PMUTE_ID);
    assert!(
        !casts(&mut world, PHYSICAL),
        "the physical mute refuses a physical skill"
    );
    assert!(
        casts(&mut world, MAGIC),
        "physical mute must not block a magic skill"
    );
    effects::handle_buff_expire(&mut world, CASTER, PMUTE_ID);
    assert!(
        casts(&mut world, PHYSICAL),
        "and the physical skill is back when it ends"
    );
}

#[test]
fn a_mute_interrupts_a_cast_in_flight_and_a_physical_mute_does_not() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    use_magic(&mut world, CID, CASTER, 91, false, false);
    let casting = |world: &World| world.objects.has_component::<Casting>(&CASTER);
    assert!(casting(&world));

    land(&mut world, CASTER, CASTER, PMUTE_ID);
    assert!(has_buff(&world, CASTER, PMUTE_ID));
    assert!(casting(&world), "a physical mute: the cast keeps going");

    land(&mut world, CASTER, CASTER, MUTE_ID);
    assert!(!casting(&world), "a mute aborts it");
}

#[test]
fn raid_bosses_ignore_the_mute_interrupt() {
    const RAID: i32 = NPC_OID;
    const MOB: i32 = NPC_OID + 1;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register_npc_vitals(&mut world, 20050, "RaidBoss", 40, 5000.0, 500.0);
    add_test_npc(&mut world, RAID, 20050, "RaidBoss", 40, 100, 0, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 200, 0, 0);

    let spell = skill_by_id(&world, 91, 1).expect("registered");
    for oid in [RAID, MOB] {
        crate::game_loop::npc::cast::start_cast(&mut world, oid, oid, &spell);
        assert!(
            world.objects.has_component::<Casting>(&oid),
            "{oid} is mid-cast"
        );
        land(&mut world, CASTER, oid, MUTE_ID);
        assert!(
            abnormal::flags_of(&world, oid) & effect_flag::MUTED != 0,
            "{oid} is muted"
        );
    }
    assert!(
        world.objects.has_component::<Casting>(&RAID),
        "the raid boss casts on"
    );
    assert!(
        !world.objects.has_component::<Casting>(&MOB),
        "an ordinary monster loses its cast"
    );
}

/// The stun still lands on a raid boss and gates its next action; only the cast
/// and the swing under way go on.
#[test]
fn raid_bosses_ignore_the_stun_interrupt() {
    use data::model::components::space::Movement;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    register_npc_hp(&mut world, 20051, "RaidBoss", 40, 5000.0);
    let mut plain = data::npc_data::default_template(20052);
    plain.level = 40;
    plain.base_hp_max = 5000.0;
    world.data.npc_data.insert_for_test(plain);

    // Object ids must be in the NPC range: `is_npc_oid` is a range test, and a
    // player-range id takes the player branch.
    let raid = NPC_OID;
    let mob = NPC_OID + 1;
    add_test_npc(&mut world, raid, 20051, "RaidBoss", 40, 100, 0, 0);
    add_test_npc(&mut world, mob, 20052, "Monster", 40, 200, 0, 0);
    assert!(
        world
            .data
            .npc_data
            .get(20051)
            .is_some_and(data::npc_data::NpcTemplate::is_raid)
            && !world
                .data
                .npc_data
                .get(20052)
                .is_some_and(data::npc_data::NpcTemplate::is_raid),
        "the fixture has to straddle `isRaid()` for this to mean anything"
    );

    let stun_and_check_frozen = |world: &mut World, oid: i32| -> bool {
        set_walking(world, oid, 0, 500, 50);
        land(world, CASTER, oid, STUN_ID);
        assert!(
            abnormal::flags_of(world, oid) & effect_flag::BLOCK_ACTIONS != 0,
            "the flag lands either way — only `onStart` is skipped"
        );
        !world.objects.has_component::<Movement>(&oid)
    };

    assert!(
        stun_and_check_frozen(&mut world, mob),
        "an ordinary monster is frozen by the stun"
    );
    assert!(
        !stun_and_check_frozen(&mut world, raid),
        "a raid boss keeps moving — Java returns before `startParalyze()`"
    );
}

const ATKMUTE_ID: i32 = 9323;

fn attack_mute_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        ATKMUTE_ID,
        SkillEffect::PhysicalDamageMute,
        "ATTACK_MUTE",
    ));
    with_caster(world, CASTER)
}

#[test]
fn physical_attack_mute_blocks_attacking_not_casting() {
    let (mut world, _out) = attack_mute_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 5, 0, 0);
    handle_action(&mut world, CID, &action_body(NPC_OID, 0));

    land(&mut world, CASTER, CASTER, ATKMUTE_ID);
    handle_attack_request(&mut world, CID, &attack_request_body(NPC_OID));
    assert!(
        !world.objects.has_component::<Intent>(&CASTER),
        "the attack is refused"
    );
    assert!(
        !abnormal::is_physical_muted(&world, CASTER),
        "…and it is NOT the skill lock — two distinct flags"
    );
    use_magic(&mut world, CID, CASTER, 91, false, false);
    assert!(
        world.objects.has_component::<Casting>(&CASTER),
        "…nor the magic one"
    );
    stop_casting(&mut world, CASTER);

    effects::handle_buff_expire(&mut world, CASTER, ATKMUTE_ID);
    handle_attack_request(&mut world, CID, &attack_request_body(NPC_OID));
    assert!(
        world.objects.has_component::<Intent>(&CASTER),
        "the same request is taken once the mute ends"
    );
}

#[test]
fn physical_attack_mute_aborts_the_swing_in_flight() {
    let (mut world, _out) = attack_mute_world();
    world.objects.add_components(
        &CASTER,
        data::model::components::combat::AttackState {
            attack_end_tick: world.tick + 100,
            stance_until_tick: world.tick + 200,
            swing_seq: 7,
            finish_cancelled: false,
            auto_attacking: true,
        },
    );

    land(&mut world, CASTER, CASTER, ATKMUTE_ID);
    assert_eq!(
        world
            .objects
            .get_component::<data::model::components::combat::AttackState>(&CASTER)
            .map(|st| st.swing_seq),
        Some(8),
        "the pending hit belongs to an aborted swing"
    );
}

#[test]
fn bluff_turns_the_target_but_not_a_raid_boss_or_the_headquarters() {
    const BLUFF: i32 = 9402;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.position_mut(CASTER).heading = 12_000;
    world.data.skill_data.insert_for_test(cc_skill(
        BLUFF,
        SkillEffect::Bluff { chance: 100 },
        "NONE",
    ));
    for (i, (label, npc_id, kind, heading)) in [
        ("a mob", 20001, "Monster", 12_000),
        ("a raid boss", 29001, "RaidBoss", 0),
        ("the Headquarters", 35062, "Monster", 0),
    ]
    .into_iter()
    .enumerate()
    {
        let oid = NPC_OID + i.to_i32();
        add_test_npc(&mut world, oid, npc_id, kind, 20, 100, 0, 0);
        world.position_mut(oid).heading = 0;
        world.clear_forced_rolls();
        world.force_rolls([0; 8]);
        land(&mut world, CASTER, oid, BLUFF);
        assert_eq!(world.position(oid).heading, heading, "{label}");
    }
}

#[test]
fn a_stun_breaks_on_the_one_in_fourteen_roll_and_a_sleep_never() {
    use crate::game_loop::skills::effects::try_break_stun;
    const SLEEP: i32 = 9302;

    let (mut world, _db, _l) = cc_world();
    world.data.skill_data.insert_for_test(cc_skill(
        SLEEP,
        SkillEffect::BlockActions {
            allowed_skills: vec![],
        },
        "SLEEP",
    ));
    let _rx = caster_and_victim(&mut world);
    let held = |world: &World| [STUN_ID, SLEEP].map(|id| has_buff(world, VICTIM, id));
    land(&mut world, CASTER, VICTIM, SLEEP);
    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert_eq!(held(&world), [true, true]);

    for (roll, left, why) in [
        (1, [true, true], "`Rnd.get(14) != 0` frees nobody"),
        (0, [false, true], "0 shakes the stun off, not the sleep"),
        (0, [false, true], "nor does it take a sleep on its own"),
    ] {
        world.force_roll(roll);
        try_break_stun(&mut world, VICTIM);
        assert_eq!(held(&world), left, "{why}");
        assert_eq!(world.forced_rolls_len(), 0, "{why}: rolled");
    }

    world.cfg.character.alt_game_stun_break = false;
    land(&mut world, CASTER, VICTIM, STUN_ID);
    world.force_roll(0);
    try_break_stun(&mut world, VICTIM);
    assert_eq!(held(&world), [true, true], "BreakStun=False");
    assert_eq!(world.forced_rolls_len(), 1, "the key is checked first");
}

#[test]
fn a_stun_stops_a_running_attack_loop() {
    use data::model::components::combat::Intent;
    let (mut world, _db, _l) = cc_world();
    let mut vout = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 5, 0, 0);
    world.objects.add_components(
        &VICTIM,
        Intent(model::PlayerIntent::Attack {
            target_object_id: NPC_OID,
        }),
    );
    advance_world(&mut world, 1);
    assert!(
        has_opcode(&drain(&mut vout), server_packets::opcodes::ATTACK),
        "baseline: the loop swings"
    );

    land(&mut world, CASTER, VICTIM, STUN_ID);
    drain(&mut vout);
    advance_world(&mut world, 30);
    assert!(
        !has_opcode(&drain(&mut vout), server_packets::opcodes::ATTACK),
        "no swing while stunned"
    );

    effects::handle_buff_expire(&mut world, VICTIM, STUN_ID);
    assert!(
        !world.objects.has_component::<Intent>(&VICTIM),
        "the stun's end drops the attack order"
    );
    advance_world(&mut world, 30);
    assert!(
        !has_opcode(&drain(&mut vout), server_packets::opcodes::ATTACK),
        "and the player does not swing on their own"
    );
}

#[test]
fn a_skill_castable_while_disabled_needs_the_stuns_whitelist() {
    use crate::game_loop::skills::cast::is_skill_disabled;
    const PLAIN_STUN: i32 = 9310;
    const LISTED_STUN: i32 = 9311;
    const CRYSTAL_FORM: i32 = 11093;
    const REBORN_FROM_ASHES: i32 = 19562;

    let (mut world, _db, _l) = cc_world();
    let stun = |id: i32, allowed_skills: Vec<i32>| {
        cc_skill(id, SkillEffect::BlockActions { allowed_skills }, "STUN")
    };
    world
        .data
        .skill_data
        .insert_for_test(stun(PLAIN_STUN, vec![]));
    world
        .data
        .skill_data
        .insert_for_test(stun(LISTED_STUN, vec![10279, CRYSTAL_FORM]));
    let castable_while_disabled = |id: i32| {
        let mut s = cc_skill(id, SkillEffect::Root, "NONE");
        s.can_cast_while_disabled = true;
        s
    };
    let crystal_form = castable_while_disabled(CRYSTAL_FORM);
    let reborn = castable_while_disabled(REBORN_FROM_ASHES);
    let ordinary = cc_skill(9312, SkillEffect::Root, "NONE");
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    assert!(!is_skill_disabled(&world, CASTER, &ordinary), "free to act");

    land(&mut world, CASTER, CASTER, PLAIN_STUN);
    assert!(abnormal::is_blocked_from_actions(&world, CASTER));
    assert!(is_skill_disabled(&world, CASTER, &ordinary));
    assert!(!is_skill_disabled(&world, CASTER, &crystal_form));
    assert!(!is_skill_disabled(&world, CASTER, &reborn));

    land(&mut world, CASTER, CASTER, LISTED_STUN);
    assert!(is_skill_disabled(&world, CASTER, &ordinary));
    assert!(
        !is_skill_disabled(&world, CASTER, &crystal_form),
        "on the list"
    );
    assert!(
        is_skill_disabled(&world, CASTER, &reborn),
        "not on the list"
    );
}
