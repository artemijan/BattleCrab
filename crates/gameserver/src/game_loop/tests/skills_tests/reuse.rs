//! Reuse: cooldowns, shared reuse groups, and the cool-time list.

use super::*;

/// A packet as its opcode and, for the messages, the system message id.
fn sent(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<(u8, Option<i16>)> {
    drain(rx).iter().map(|p| (p[0], sysmsg_id(p))).collect()
}

fn said(id: i16) -> (u8, Option<i16>) {
    (server_packets::opcodes::SYSTEM_MESSAGE, Some(id))
}

/// The full happy path of an offensive cast on another player, phase by
/// phase: exact Formulas.calcMagicDam damage, CP absorbed before HP, the SM
/// 2261/2262 damage messages, and every broadcast reaching the target.
#[test]
fn a_nuke_on_a_player_sends_its_packets_phase_by_phase() {
    use server_packets::{opcodes as op, sm_ids};
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    // The nuke carries Java's ±10 % `randomMod`; the damage below is exact.
    zero_random_damage(&mut world, 3001);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    drain(&mut a_rx);
    drain(&mut b_rx);

    // ExRotation (face target) + initial-MP StatusUpdate + MagicSkillUse to
    // everyone, YOU_USE_S1 + SetupGauge to the caster.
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

    // Launch at hit = 4000/1.0 − 500 = 3500 ms = 35 ticks.
    world.tick += 35;
    apply_due_tasks(&mut world);
    assert_eq!(sent(&mut a_rx), [(op::MAGIC_SKILL_LAUNCHED, None)]);
    assert_eq!(sent(&mut b_rx), [(op::MAGIC_SKILL_LAUNCHED, None)]);

    // Finish 500 ms later: MP consume, damage, messages, status updates.
    // Pin the two rolls the finish consumes: the magic crit (d1000) and the
    // `MagicFailures` success roll. PvP takes `calcMagicSuccess`' magic-accuracy
    // branch (both sides players, neither `isAttackable()`), which is only a
    // 98 % rate.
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
    // Being hit puts B in combat stance (CreatureAI.onEvtAttacked ->
    // clientStartAutoAttack broadcast), then B's CP/HP status;
    // `sendDamageMessage` closes `reduceCurrentHp`, after the HP cut. Nuking a
    // player flags the caster (SkillCaster: bad skill on a playable →
    // updatePvPStatus(target)): a PVP_FLAG StatusUpdate for the caster, then
    // their own stance, both broadcast.
    let a_out = drain(&mut a_rx);
    let about = |p: &[u8]| i32::from_le_bytes(p[1..5].try_into().unwrap());
    let opcodes: Vec<u8> = a_out.iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        [
            op::STATUS_UPDATE, // MP consume
            op::AUTO_ATTACK_START,
            op::STATUS_UPDATE, // B's CP/HP
            op::SYSTEM_MESSAGE,
            op::STATUS_UPDATE,
            op::AUTO_ATTACK_START,
        ]
    );
    assert_eq!(sm_id(&a_out[3]), sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2);
    assert_eq!(about(&a_out[4]), 3001, "caster's own pvp-flag update");
    assert_eq!(about(&a_out[5]), 3001, "caster's own stance");
    let b_out = drain(&mut b_rx);
    let opcodes: Vec<u8> = b_out.iter().map(|p| p[0]).collect();
    assert_eq!(
        opcodes,
        [
            op::SYSTEM_MESSAGE,
            op::AUTO_ATTACK_START,
            op::STATUS_UPDATE,
            op::STATUS_UPDATE, // A's pvp flag, and the relation it changes
            op::RELATION_CHANGED,
            op::AUTO_ATTACK_START,
        ]
    );
    assert_eq!(sm_id(&b_out[0]), sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2);
    assert_eq!(about(&b_out[5]), 3001, "B sees the caster's stance");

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

/// Two clicks that start no cast: without ctrl an unflagged player is not a
/// valid enemy target, and a skill cast again at once is still in its reuse
/// (SM 2303). The target hears of neither.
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
    world.force_rolls([999, 0]); // no crit, and the nuke lands
    world.tick += 5;
    apply_due_tasks(&mut world);
    assert!(!world.objects.has_component::<Casting>(&3001), "it is over");

    // The 10 s reuse still has 6 s left.
    refused(
        &mut world,
        true,
        sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME,
    );
}

/// `RequestSkillCoolTime` reports the remaining reuse of a just-cast
/// skill.
#[test]
fn skill_cool_time_lists_remaining_reuse() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(91, false));
    drain(&mut a_rx);

    on_packet(&mut world, 1, vec![cop::REQUEST_SKILL_COOL_TIME]);
    let pkt = a_rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::SKILL_COOL_TIME);
    assert_eq!(
        i32::from_le_bytes(pkt[1..5].try_into().unwrap()),
        0,
        "Slow Aura has no reuse delay"
    );

    // A reuse with 6 s left is reported with its total and remainder.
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
    on_packet(&mut world, 1, vec![cop::REQUEST_SKILL_COOL_TIME]);
    let pkt = a_rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::SKILL_COOL_TIME);
    assert_eq!(i32::from_le_bytes(pkt[1..5].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(pkt[5..9].try_into().unwrap()), 1177);
    assert_eq!(
        i32::from_le_bytes(pkt[9..13].try_into().unwrap()),
        1,
        "known level"
    );
    assert_eq!(
        i32::from_le_bytes(pkt[13..17].try_into().unwrap()),
        10,
        "total seconds"
    );
    assert_eq!(
        i32::from_le_bytes(pkt[17..21].try_into().unwrap()),
        6,
        "remaining seconds"
    );
}

/// Skills sharing a positive `reuseDelayGroup` share one cooldown entry
/// keyed by the group id: the `MagicSkillUse` broadcast carries the group,
/// casting one blocks the sibling (the seconds left: the group's reuse
/// timestamp is the sibling's, Java's `hasSkillReuse(getReuseHashCode())`), and
/// `SkillCoolTime` reports the group id with the cast level.
#[test]
fn shared_reuse_group_blocks_sibling_skill() {
    let (mut world, ..) = cast_test_world();

    // Two quick self-skills in shared group 9000 (potion-style), cloned
    // off Slow Aura (91) so only the reuse fields differ.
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

    // Cast the first: MagicSkillUse carries group 9000 + the 2000 ms
    // delay, and the reuse lands under the group key, not the skill id.
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(7001, false));
    let msu = drain(&mut a_rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
        .expect("MagicSkillUse broadcast");
    assert_eq!(
        i32::from_le_bytes(msu[25..29].try_into().unwrap()),
        9000,
        "reuse group"
    );
    assert_eq!(
        i32::from_le_bytes(msu[29..33].try_into().unwrap()),
        2000,
        "reuse delay"
    );
    let reuses = &world.comp::<Reuses>(3001).0;
    assert!(reuses.contains_key(&9000) && !reuses.contains_key(&7001));

    // The sibling is blocked by the shared cooldown (reuse gate fires
    // before the busy-casting-slot check, same as Java's useMagic order).
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(7002, false));
    assert_eq!(
        sm_id(&a_rx.try_recv().unwrap()),
        server_packets::sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );

    // SkillCoolTime reports the group id, cast level, 2 s total/remaining.
    on_packet(&mut world, 1, vec![cop::REQUEST_SKILL_COOL_TIME]);
    let pkt = a_rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::SKILL_COOL_TIME);
    assert_eq!(i32::from_le_bytes(pkt[1..5].try_into().unwrap()), 1);
    assert_eq!(
        i32::from_le_bytes(pkt[5..9].try_into().unwrap()),
        9000,
        "group id, not skill id"
    );
    assert_eq!(
        i32::from_le_bytes(pkt[9..13].try_into().unwrap()),
        1,
        "cast level"
    );
    assert_eq!(
        i32::from_le_bytes(pkt[13..17].try_into().unwrap()),
        2,
        "total seconds"
    );
    assert_eq!(
        i32::from_le_bytes(pkt[17..21].try_into().unwrap()),
        2,
        "remaining seconds"
    );
}

/// `StoreSkillCooltime` round-trip: a live cooldown is captured into the save
/// (as an absolute wall-clock end time) and, on relog, `restore_reuses` re-arms
/// it against the current game tick — the cooldown survives the trip.
#[test]
fn skill_reuse_cooldown_survives_relog() {
    use model::SkillReuse;

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    // A cooldown on reuse-key 1177, ending 500 ticks (50 s) out.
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

    // The save captures it (config default = on) as an absolute systime.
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

    // Relog: a fresh bundle from a CharData carrying that row, restored
    // against the current tick and a clock 20 s after the save.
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

    // With the config off, nothing is persisted (and the DB rows get cleared).
    world.cfg.character.store_skill_cooltime = false;
    assert!(
        build_save_data(&world, 3001)
            .unwrap()
            .skill_reuses
            .is_empty()
    );
}
