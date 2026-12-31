use super::*;

fn sent(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<(u8, Option<i16>)> {
    drain(rx).iter().map(|p| (p[0], sysmsg_id(p))).collect()
}

#[track_caller]
fn cool_time_list(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<i32> {
    on_packet(world, 1, &[cop::REQUEST_SKILL_COOL_TIME]);
    let pkt = rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::SKILL_COOL_TIME);
    i32s(&pkt[1..])
}

fn said(id: i16) -> (u8, Option<i16>) {
    (server_packets::opcodes::SYSTEM_MESSAGE, Some(id))
}

#[test]
fn a_nuke_on_a_player_sends_its_packets_phase_by_phase() {
    use server_packets::{opcodes as op, sm_ids};
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    zero_random_damage(&mut world, 3001);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    drain(&mut a_rx);
    drain(&mut b_rx);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    let start = drain(&mut a_rx);
    let opcodes: Vec<u8> = start.iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        [
            op::EX,
            op::STATUS_UPDATE,
            op::MAGIC_SKILL_USE,
            op::SYSTEM_MESSAGE,
            op::SETUP_GAUGE
        ]
    );
    assert_eq!(
        i32::from_le_bytes(start[2][25..29].try_into().unwrap()),
        -1,
        "ungrouped skill must send reuse group -1 (0 greys every icon client-side)"
    );
    assert_eq!(sm_id(&start[3]), sm_ids::YOU_USE_S1);
    assert_eq!(
        sent(&mut b_rx),
        [(op::EX, None), (op::MAGIC_SKILL_USE, None)]
    );
    assert_eq!(mp_of(&world, 3001), 48.0, "50 - mpInitialConsume(2)");

    // Launch at hit = 4000/1.0 - 500 = 3500 ms = 35 ticks.
    world.tick += 35;
    apply_due_tasks(&mut world);
    assert_eq!(sent(&mut a_rx), [(op::MAGIC_SKILL_LAUNCHED, None)]);
    assert_eq!(sent(&mut b_rx), [(op::MAGIC_SKILL_LAUNCHED, None)]);

    // Rolls: magic crit d1000, then magic success; player against player that
    // is only a 98 % rate.
    world.force_rolls([999, 0]);
    world.tick += 5;
    apply_due_tasks(&mut world);

    let damage = formulas::magic::calc_magic_dam(
        pcs(&world, 3001).m_atk,
        pcs(&world, 3002).m_def,
        12.0,
        false,
        2.0,
        1.0,
        formulas::magic::MagicFailure::None,
        1.0,
    );
    assert!(
        damage > 100.0,
        "sanity: the nuke must overflow B's CP ({damage})"
    );
    assert_eq!(pcp(&world, 3002).cur_cp, 0.0, "CP absorbs first");
    assert!(
        (hp_of(&world, 3002) - (200.0 - damage)).abs() < 1e-9,
        "HP takes the rest"
    );
    let a_out = drain(&mut a_rx);
    let subject_of = |p: &[u8]| i32::from_le_bytes(p[1..5].try_into().unwrap());
    let opcodes: Vec<u8> = a_out.iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        [
            op::STATUS_UPDATE,
            op::AUTO_ATTACK_START,
            op::STATUS_UPDATE,
            op::SYSTEM_MESSAGE,
            op::STATUS_UPDATE,
            op::AUTO_ATTACK_START,
        ]
    );
    assert_eq!(sm_id(&a_out[3]), sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2);
    assert_eq!(subject_of(&a_out[4]), 3001, "caster's own pvp-flag update");
    assert_eq!(subject_of(&a_out[5]), 3001, "caster's own stance");
    let b_out = drain(&mut b_rx);
    let opcodes: Vec<u8> = b_out.iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        [
            op::SYSTEM_MESSAGE,
            op::AUTO_ATTACK_START,
            op::STATUS_UPDATE,
            op::STATUS_UPDATE,
            op::RELATION_CHANGED,
            op::AUTO_ATTACK_START,
        ]
    );
    assert_eq!(sm_id(&b_out[0]), sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2);
    assert_eq!(subject_of(&b_out[5]), 3001, "B sees the caster's stance");

    assert!(
        world
            .objects
            .get_component::<model::components::combat::AttackState>(&3001)
            .is_some_and(|st| st.stance_until_tick > world.tick),
        "caster is in combat stance → canLogout refuses relogin"
    );
    assert_eq!(
        world.comp::<model::components::combat::PvpState>(3001).flag,
        1,
        "caster is now flagged for attacking a player"
    );
    assert!(
        !world.objects.has_component::<Casting>(&3001),
        "coolTime 0 frees the slot"
    );
}

#[test]
fn a_nuke_is_refused_without_ctrl_and_inside_its_reuse() {
    use server_packets::{opcodes as op, sm_ids};
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    let mut refused = |world: &mut World, ctrl: bool, why: i16| {
        drain(&mut a_rx);
        drain(&mut b_rx);
        handle_request_magic_skill_use(world, 1, &magic_skill_use_body(1177, ctrl));
        assert_eq!(sent(&mut a_rx), [said(why), (op::ACTION_FAIL, None)]);
        assert!(!world.objects.has_component::<Casting>(&3001));
        assert!(
            sent(&mut b_rx).is_empty(),
            "rejected cast must not broadcast"
        );
    };
    refused(&mut world, false, sm_ids::INVALID_TARGET);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(world.objects.has_component::<Casting>(&3001));
    world.tick += 35;
    apply_due_tasks(&mut world);
    world.force_rolls([999, 0]);
    world.tick += 5;
    apply_due_tasks(&mut world);
    assert!(!world.objects.has_component::<Casting>(&3001), "it is over");

    refused(
        &mut world,
        true,
        sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
    );
}

#[test]
fn skill_cool_time_lists_remaining_reuse() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(91, false));
    drain(&mut a_rx);

    assert_eq!(
        cool_time_list(&mut world, &mut a_rx),
        [0],
        "Slow Aura has no reuse delay"
    );

    let until_tick = world.tick + 60;
    arm_reuse(
        &mut world,
        3001,
        1177,
        model::SkillReuse {
            skill_level: 1,
            until_tick,
            total_ms: 10_000,
        },
    );
    assert_eq!(
        cool_time_list(&mut world, &mut a_rx),
        [1, 1177, 1, 10, 6],
        "one: the skill, its known level, total and remaining seconds"
    );
}

#[test]
fn shared_reuse_group_blocks_sibling_skill() {
    let (mut world, ..) = cast_test_world();

    let base = world.data.skill_data.get(91, 1).unwrap().clone();
    for id in [7001, 7002] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            hit_time: 400,
            reuse_delay: 2000,
            reuse_delay_group: 9000,
            ..base.clone()
        });
    }

    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let skills = &mut world.comp_mut::<SkillBook>(3001).0;
    skills.insert(7001, 1);
    skills.insert(7002, 1);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(7001, false));
    let sent = drain(&mut a_rx);
    let msu = packet_of(&sent, server_packets::opcodes::MAGIC_SKILL_USE);
    assert_eq!(i32s(&msu[25..33]), [9000, 2000], "reuse group and delay");
    let reuses = &world.comp::<Reuses>(3001).0;
    assert!(reuses.contains_key(&9000) && !reuses.contains_key(&7001));

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(7002, false));
    assert_eq!(
        sm_id(&a_rx.try_recv().unwrap()),
        server_packets::sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );

    assert_eq!(
        cool_time_list(&mut world, &mut a_rx),
        [1, 9000, 1, 2, 2],
        "one: the group id and not the skill's, the cast level, total and remaining seconds"
    );
}

#[test]
fn skill_reuse_cooldown_survives_relog() {
    use model::SkillReuse;

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let until_tick = world.tick + 500;
    arm_reuse(
        &mut world,
        3001,
        1177,
        SkillReuse {
            skill_level: 3,
            until_tick,
            total_ms: 300_000,
        },
    );

    let before = commons::util::now_millis();
    let save = build_save_data(&world, 3001).expect("save data");
    let after = commons::util::now_millis();
    assert_eq!(save.skill_reuses.len(), 1);
    let row = save.skill_reuses[0];
    assert_eq!(
        (row.reuse_key, row.skill_level, row.reuse_delay),
        (1177, 3, 300_000)
    );
    assert!(
        (before + 50_000..=after + 50_000).contains(&row.systime_ms),
        "ends 50 s from the save"
    );

    let mut chr = dummy_char(3002, "Relog");
    chr.skill_reuses = vec![row];
    let mut bundle = Player::from_char(&world.data, &chr);
    bundle.restore_reuses(&chr, world.tick, row.systime_ms - 30_000);

    let restored = bundle.reuses.0.get(&1177).expect("cooldown restored");
    assert_eq!((restored.skill_level, restored.total_ms), (3, 300_000));
    assert_eq!(
        restored.until_tick - world.tick,
        300,
        "the 20 s offline counted, 30 s are left"
    );

    world.cfg.character.store_skill_cooltime = false;
    assert!(
        build_save_data(&world, 3001)
            .unwrap()
            .skill_reuses
            .is_empty()
    );
}
