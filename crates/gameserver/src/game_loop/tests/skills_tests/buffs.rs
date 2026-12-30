//! Landing and expiring a buff: stacking by abnormal type, the slot cap,
//! dances and toggles, relog survival, and transformation.

use super::*;

/// Defense Aura's shape: P. Def. +8 % for 20 s, 0.4 s to cast, 1 + 4 MP.
const DEFENSE_AURA: i32 = 91;

/// A level-5 player with 200 SP and 50 MP, whose class learns
/// [`DEFENSE_AURA`]. Base P. Def. 80, no gear.
fn defense_aura_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    use model::skill::effects::SkillEffect;
    use model::stats::{Stat, StatModifierType};

    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, _db_rx) = tokio::sync::mpsc::unbounded_channel();
    let at_level_5 = |value: f64| {
        let mut table = vec![0.0; 90];
        table[5] = value;
        table
    };
    let template = data::player_template::PlayerTemplate {
        class_id: 0,
        base_str: 40,
        base_dex: 30,
        base_con: 43,
        base_int: 21,
        base_wit: 11,
        base_men: 25,
        hp_table: at_level_5(100.0),
        mp_table: at_level_5(50.0),
        cp_table: at_level_5(20.0),
        base_p_def: 80,
        ..Default::default()
    };
    let mut data = GameData::for_test();
    data.player_templates = data::PlayerTemplateData::from_vec(vec![template]).into();
    data.skill_trees
        .insert_for_test(0, skill_learn(DEFENSE_AURA, 1, "Defense Aura", 5, 100));
    data.skill_data.insert_for_test(Skill {
        id: DEFENSE_AURA,
        magic_type: 1,
        hit_time: 400,
        reuse_delay: 2000,
        mp_consume: 4,
        mp_initial_consume: 1,
        abnormal_time: 20,
        abnormal_level: 1,
        abnormal_type: "PD_UP".into(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalDefence,
            StatModifierType::Per,
            8.0,
        ))],
        ..Default::default()
    });
    let mut world = new_world(link_tx, 7, 3, 0, data, db_tx);
    let mut chr = dummy_char(2001, "Def");
    chr.level = 5;
    chr.sp = 200;
    chr.cur_mp = 50.0;
    let bundle = Player::from_char(&world.data, &chr);
    let rx = ingame_bundle(&mut world, 1, vec![], bundle);
    (world, rx)
}

/// `RequestAcquireSkill` of the class type spends the SP and fills the book.
/// Java then sends the SP `UserInfo`, "You have earned", the item list, the
/// shortcuts, the action list, `SkillList` and `AcquireSkillList`; no
/// `AcquireSkillDone`.
#[test]
fn learning_a_class_skill_spends_sp_and_sends_the_skill_list() {
    let (mut world, mut rx) = defense_aura_world();
    handle_request_acquire_skill(
        &mut world,
        1,
        &acquire_skill_body(DEFENSE_AURA, 1, cp::combat::RequestAcquireSkill::CLASS),
    );
    assert_eq!(world.comp::<SkillBook>(2001).0.get(&DEFENSE_AURA), Some(&1));
    assert_eq!(world.player(2001).sp, 100, "200 SP - levelUpSp(100)");
    let learned = drain(&mut rx);
    assert!(has_opcode(&learned, 0x5F), "SkillList");
    assert!(!has_opcode(
        &learned,
        server_packets::opcodes::ACQUIRE_SKILL_DONE
    ));
}

/// The whole cast of a self-buff, packet by packet: the initial MP at the
/// start, the rest at the finish, the buff pumping P. Def. until its
/// `abnormalTime` is over.
#[test]
fn a_cast_self_buff_pumps_its_stat_until_it_expires() {
    use server_packets::opcodes as op;
    /// `AbnormalStatusUpdate`.
    const BUFF_LIST: u8 = 0x85;
    // base(80) × levelMod((5+89)/100 = 0.94), stored unrounded.
    const NAKED: f64 = 75.2;
    let (mut world, mut rx) = defense_aura_world();
    world.comp_mut::<SkillBook>(2001).0.insert(DEFENSE_AURA, 1);
    let p_def = |world: &World| pcs(world, 2001).p_def;
    assert!((p_def(&world) - NAKED).abs() < 1e-9, "{}", p_def(&world));
    drain(&mut rx);
    let mut sent = move || -> Vec<u8> { drain(&mut rx).iter().map(|p| p[0]).collect() };

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(DEFENSE_AURA, false));
    assert!(world.objects.has_component::<Casting>(&2001));
    assert_eq!(
        sent(),
        [
            op::STATUS_UPDATE, // the initial MP
            op::MAGIC_SKILL_USE,
            op::SYSTEM_MESSAGE, // YOU_USE_S1
            op::SETUP_GAUGE
        ]
    );
    assert_eq!(pvit(&world, 2001).cur_mp, 49.0, "50 - mpInitialConsume(1)");

    // Launch: hit = max(400/factor(1.0) − cancel(500), 0) = 0 ms, so the
    // launch task is already due; the finish follows 500 ms later.
    apply_due_tasks(&mut world);
    assert_eq!(sent(), [op::MAGIC_SKILL_LAUNCHED]);
    assert!(world.comp::<Casting>(2001).0.launched);

    world.tick += 5;
    apply_due_tasks(&mut world);
    let finished = sent();
    // The rest of the MP, "The effect of S1 can be felt.", the buff list, then
    // the `UserInfo` with the new P. Def.
    assert_eq!(
        finished[..3],
        [op::STATUS_UPDATE, op::SYSTEM_MESSAGE, BUFF_LIST]
    );
    assert!(finished.len() > 3, "and the UserInfo");
    assert!(
        !world.objects.has_component::<Casting>(&2001),
        "coolTime 0 frees the cast slot inline"
    );
    assert_eq!(pbuffs(&world, 2001), 1);
    assert!((p_def(&world) - NAKED * 1.08).abs() < 1e-9, "+8 %");
    assert_eq!(pvit(&world, 2001).cur_mp, 45.0, "49 - mpConsume(4)");

    world.tick += 200;
    apply_due_tasks(&mut world);
    // The `UserInfo` first, then the emptied list.
    assert_eq!(sent().get(1), Some(&BUFF_LIST));
    assert_eq!(pbuffs(&world, 2001), 0);
    assert!((p_def(&world) - NAKED).abs() < 1e-9, "restored");
}

/// A buff cast on another player lands on the *target*: their stats pump,
/// their client gets the AbnormalStatusUpdate, and the expiry restores.
#[test]
fn buff_on_other_player_lands_on_target() {
    let (mut world, ..) = cast_test_world();
    let mut _a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    drain(&mut b_rx);
    let base_p_atk = pcs(&world, 3002).p_atk;

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1068, false));
    advance_ticks(&mut world, 10);

    {
        assert_eq!(pbuffs(&world, 3002), 1);
        assert!(
            pcs(&world, 3002).p_atk > base_p_atk,
            "P.Atk pumped by Might (+8%)"
        );
    }
    let b_packets = drain(&mut b_rx);
    assert!(
        b_packets.iter().any(|p| p[0] == 0x85),
        "target's client gets the AbnormalStatusUpdate"
    );
    assert_eq!(pbuffs(&world, 3001), 0, "nothing lands on the caster");

    advance_ticks(&mut world, 200);
    assert_eq!(pbuffs(&world, 3002), 0);
    assert_eq!(pcs(&world, 3002).p_atk, base_p_atk, "restored after expiry");
}

/// `Target.java` asks for no Ctrl, but `SkillCaster.castSkill` does: "You
/// should not heal/buff monsters without pressing the ctrl button" —
/// INVALID_TARGET for a positive-effect skill on a monster unless forced
/// (round 38; round 11 had read only the target handler).
#[test]
fn buff_on_monster_needs_ctrl() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 20;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 50);
    drain(&mut a_rx);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1068, false));
    assert!(!world.objects.has_component::<Casting>(&3001));
    assert_eq!(
        ids_after_opcode(&drain(&mut a_rx), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::INVALID_TARGET]
    );

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1068, true));
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "forced, the cast starts on the mob"
    );
}

/// Might forced onto a monster raises its P. Atk. until it expires, as on a
/// character, and shows in the target window of those who have it selected
/// (`ExAbnormalStatusUpdateFromTarget`, 0xFE:0xE6).
#[test]
fn a_buff_on_a_monster_pumps_it_and_shows_in_the_target_window() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 21;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 50);
    let p_atk = |world: &World| world.comp::<CombatStats>(npc_oid).p_atk;
    let base = p_atk(&world);
    assert!(base > 0.0, "sanity: the mob has a base pAtk");

    // It lands after hit_time (10 ticks).
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1068, true));
    advance_ticks(&mut world, 12);
    let buffed = p_atk(&world);
    assert!((buffed - base * 1.08).abs() < 1e-6, "{base} -> {buffed}");
    assert_eq!(all_buff_ids(&world, npc_oid), [1068]);
    let window = drain(&mut a_rx)
        .into_iter()
        .find(|p| p.len() >= 13 && is_ex(p, 0x00E6))
        .expect("the target window's buffs");
    let shown = [
        npc_oid.to_le_bytes().to_vec(),
        1i16.to_le_bytes().to_vec(),
        1068i32.to_le_bytes().to_vec(),
    ];
    assert_eq!(window[3..13], shown.concat(), "the mob, one buff, Might");

    // abnormal_time 20 s = 200 ticks.
    advance_ticks(&mut world, 205);
    assert!((p_atk(&world) - base).abs() < 1e-6, "reverted on expiry");
    assert!(all_buff_ids(&world, npc_oid).is_empty());
}

/// A live buff is captured into the save as its **remaining seconds** and comes
/// back on relog with that time intact (Java `storeEffect`/`restoreEffects`,
/// buff half). The countdown is frozen while offline: the restored buff gets
/// its full stored duration measured off the *new* tick, however long the
/// character was away.
#[test]
fn buff_survives_relog_without_offline_countdown() {
    use crate::game_loop::skills::effects::{apply_skill_effects, restore_persisted_buffs};

    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // `synthetic_buff` has `abnormal_time` 100 s; burn 30 s of it.
    let buff = synthetic_buff(9500, 2, "RELOG", 1, 1);
    world.data.skill_data.insert_for_test(buff.clone());
    apply_skill_effects(&mut world, 3001, 3001, &buff);
    world.tick += 300;

    // The save captures the *remaining* 70 s, not the skill's full duration.
    let save = build_save_data(&world, 3001).expect("save data");
    assert_eq!(save.skill_buffs.len(), 1, "the live buff is captured");
    let row = save.skill_buffs[0];
    assert_eq!(
        (row.skill_id, row.skill_level, row.remaining_time_secs),
        (9500, 2, 70)
    );

    // Relog after a long "offline" gap — modelled by advancing the tick well past
    // where the buff would have expired had it kept counting down.
    world.tick += 100_000;
    let _rx2 = ingame_caster(&mut world, 2, 3002, 0, 0);
    restore_persisted_buffs(&mut world, 3002, &[row]);

    let restored = world
        .objects
        .get_component::<Buffs>(&3002)
        .and_then(|b| b.0.iter().find(|x| x.skill_id == 9500).cloned())
        .expect("buff restored");
    assert_eq!(
        restored.skill_level, 2,
        "the stored level came back, not the skill's level 1"
    );
    // 70 s off the *current* tick: the offline gap consumed none of the buff.
    assert_eq!(restored.expires_at_tick - world.tick, 700);

    // With the config off, buffs aren't persisted (and the DB rows get cleared).
    world.cfg.character.store_skill_cooltime = false;
    assert!(
        build_save_data(&world, 3001)
            .unwrap()
            .skill_buffs
            .is_empty()
    );
}

/// Java `storeEffect`'s skip list: a dance/song is dropped at logout unless
/// `AltStoreDances`, and a toggle (no expiry) is never stored at all.
#[test]
fn dances_and_toggles_are_not_stored_by_default() {
    use crate::game_loop::skills::effects::apply_skill_effects;

    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // magic_type 3 = dance/song.
    let dance = synthetic_buff(9600, 1, "DANCE", 1, 3);
    // A toggle: no expiry (the `u64::MAX` sentinel).
    let mut toggle = synthetic_buff(9601, 1, "TOGGLE", 1, 1);
    toggle.abnormal_time = 0;
    toggle.operate_type = OperateType::Toggle;
    world.data.skill_data.insert_for_test(toggle.clone());
    apply_skill_effects(&mut world, 3001, 3001, &dance);
    apply_skill_effects(&mut world, 3001, 3001, &toggle);
    assert_eq!(pbuffs(&world, 3001), 2, "both landed");

    world.cfg.character.alt_store_dances = false;
    let save = build_save_data(&world, 3001).expect("save data");
    assert!(
        save.skill_buffs.is_empty(),
        "dance dropped, toggle never stored"
    );

    // AltStoreDances=True (this dist) keeps the dance — but still not the toggle.
    world.cfg.character.alt_store_dances = true;
    let save = build_save_data(&world, 3001).expect("save data");
    assert_eq!(save.skill_buffs.len(), 1);
    assert_eq!(
        save.skill_buffs[0].skill_id, 9600,
        "only the dance came through"
    );

    // `AltStoreToggles`, or a necessary toggle (the Feoh stances), keeps the
    // toggle too, with no remaining time to speak of.
    world.cfg.character.alt_store_toggles = true;
    let save = build_save_data(&world, 3001).expect("save data");
    assert_eq!(save.skill_buffs.len(), 2);
    world.cfg.character.alt_store_toggles = false;
    toggle.necessary_toggle = true;
    world.data.skill_data.insert_for_test(toggle);
    let save = build_save_data(&world, 3001).expect("save data");
    let stored = save.skill_buffs.iter().find(|b| b.skill_id == 9601);
    assert_eq!(stored.map(|b| b.remaining_time_secs), Some(-1));

    // …and it comes back as the toggle it was, not as a timed buff.
    let rows = save.skill_buffs.clone();
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, 3001, 9601);
    crate::game_loop::skills::effects::restore_persisted_buffs(&mut world, 3001, &rows);
    let buffs = world.comp::<Buffs>(3001);
    let back = buffs.0.iter().find(|b| b.skill_id == 9601).expect("back");
    assert_eq!(back.expires_at_tick, u64::MAX);
}

/// One slot per abnormal type: an equal or higher level replaces what is
/// there, of the same skill or of another, and a lower one is refused.
#[test]
fn a_buff_of_the_same_type_replaces_unless_it_is_weaker() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    // Skill, its level (the abnormal level too), and what is on afterwards.
    for (label, id, level, on) in [
        ("the first", 9001, 1, (9001, 1)),
        ("a higher level", 9001, 3, (9001, 3)),
        ("a lower level", 9001, 1, (9001, 3)),
        ("the same level", 9001, 3, (9001, 3)),
        ("a stronger skill", 9102, 4, (9102, 4)),
        ("a weaker skill", 9001, 3, (9102, 4)),
    ] {
        let buff = synthetic_buff(id, level, "MYBUFF", level, 1);
        effects::apply_skill_effects(&mut world, 3001, 3001, &buff);
        let landed: Vec<(i32, i32)> = world
            .comp::<Buffs>(3001)
            .0
            .iter()
            .map(|b| (b.skill_id, b.skill_level))
            .collect();
        assert_eq!(landed, [on], "{label}");
    }
}

/// The good-buff slot cap (`MaxBuffAmount`) drops the oldest buff to make room;
/// dances count against their own cap, not the buff cap.
#[test]
fn buff_slot_cap_drops_oldest() {
    use crate::game_loop::skills::effects::apply_skill_effects;
    let (mut world, ..) = cast_test_world();
    world.data.combat_caps.max_buff_count = 2; // shrink the cap for the test
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // Three distinct-type buffs; the cap is 2.
    apply_skill_effects(&mut world, 3001, 3001, &synthetic_buff(9201, 1, "A", 1, 1));
    apply_skill_effects(&mut world, 3001, 3001, &synthetic_buff(9202, 1, "B", 1, 1));
    assert_eq!(pbuffs(&world, 3001), 2, "at the buff cap");

    apply_skill_effects(&mut world, 3001, 3001, &synthetic_buff(9203, 1, "C", 1, 1));
    assert_eq!(pbuffs(&world, 3001), 2, "cap holds after a third");
    assert!(!has_buff(&world, 3001, 9201), "oldest buff (A) dropped");
    assert!(has_buff(&world, 3001, 9203), "newest buff (C) present");

    // A dance uses its own pool, so it lands on top of the 2 buffs.
    apply_skill_effects(&mut world, 3001, 3001, &synthetic_buff(9301, 1, "D", 1, 3));
    assert_eq!(
        pbuffs(&world, 3001),
        3,
        "the dance is counted separately, not against the buff cap"
    );
    assert!(has_buff(&world, 3001, 9301), "dance landed");
}

/// Transform Doom Wraith: `transformationId` 2, granting [`ROLLING_ATTACK`].
const DOOM_WRAITH: i32 = 618;
const ROLLING_ATTACK: i32 = 586;

/// The real datapack (the cast prechecks need a class's HP/MP tables), and a
/// player who knows [`DOOM_WRAITH`].
fn doom_wraith_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let mut rx = ingame_player_access(&mut world, 1, 5001, 0);
    world.comp_mut::<SkillBook>(5001).0.insert(DOOM_WRAITH, 1);
    drain(&mut rx);
    (world, rx)
}

/// The `Transformation` effect through the ordinary cast pipeline, exactly
/// like `//transform`: the ids, the form's speed and its granted skill, all
/// gone when the `TRANSFORM` buff ends (expiry, dispel and death share the
/// path).
#[test]
fn a_transform_skill_polymorphs_until_its_buff_ends() {
    let (mut world, _rx) = doom_wraith_world();
    let run_speed = |world: &World| world.comp::<Speeds>(5001).run_spd;
    let base_run = run_speed(&world);
    // The transform and display ids (equal on this dist), the granted skill,
    // the buffs up.
    let state = |world: &World| {
        let p = world.player(5001);
        (
            (p.transform_id, p.transform_display_id),
            knows(world, ROLLING_ATTACK, 5001),
            pbuffs(world, 5001),
        )
    };

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(DOOM_WRAITH, false));
    advance_world(&mut world, 40); // hitTime 2500 ms + finish
    assert_eq!(state(&world), ((2, 2), true, 1), "transformed");
    assert_ne!(run_speed(&world), base_run, "the form's speed");

    effects::handle_buff_expire(&mut world, 5001, DOOM_WRAITH);
    assert_eq!(state(&world), ((0, 0), false, 0), "reverted");
    assert_eq!(run_speed(&world), base_run);
}

/// The transform gates down the cast path. Java's `Skill.checkCondition` sends
/// `CanTransform`'s own line **and** the generic one. A seated caster is
/// turned away earlier, by `Player.useMagic`'s blanket SM 31, so the
/// condition's own sitting leg (SM 2283) is unreachable here. An event entrant
/// (`isRegisteredOnEvent()`) gets a plain text line.
#[test]
fn a_transform_skill_is_refused_in_each_blocked_state() {
    use crate::game_loop::admin::mounts::{dismount, mount_player};
    use crate::game_loop::admin::transforms::{apply_transform_state, remove_transform_state};
    use server_packets::sm_ids;
    type Step = fn(&mut World);
    let (mut world, mut rx) = doom_wraith_world();
    let rows: [(&str, Step, &[i16], Step); 4] = [
        (
            "transformed",
            |world| apply_transform_state(world, 5001, 2, true),
            &[
                sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
                sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            ],
            |world| {
                remove_transform_state(world, 5001);
            },
        ),
        (
            "in a TvT",
            |world| world.events.tvt.player_list.push(5001),
            &[],
            |world| world.events.tvt.player_list.clear(),
        ),
        (
            // A real mount sets `mount_type`, not `transform_id`.
            "mounted",
            |world| {
                mount_player(world, 5001, 12526, 1);
            },
            &[sm_ids::YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET],
            |world| dismount(world, 5001),
        ),
        (
            "sitting",
            |world| world.player_mut(5001).sitting = true,
            &[sm_ids::YOU_CANNOT_MOVE_WHILE_SITTING],
            |world| world.player_mut(5001).sitting = false,
        ),
    ];
    let click = magic_skill_use_body(DOOM_WRAITH, false);
    for (label, enter, lines, leave) in rows {
        enter(&mut world);
        let form = world.player(5001).transform_id;
        drain(&mut rx);
        handle_request_magic_skill_use(&mut world, 1, &click);
        let refused = drain(&mut rx);
        for &line in lines {
            assert!(has_system_message(&refused, line), "{label}: SM {line}");
        }
        assert!(
            !world.objects.has_component::<Casting>(&5001),
            "{label}: no cast starts"
        );
        assert_eq!(world.player(5001).transform_id, form, "{label}: the form");
        leave(&mut world);
    }
    handle_request_magic_skill_use(&mut world, 1, &click);
    assert!(
        world.objects.has_component::<Casting>(&5001),
        "in none of them, the cast starts"
    );
}

/// G19 `MpConsumePerLevel` effect, the fighter-toggle upkeep beside a stat
/// bonus. Toggling it on lands the stat *and* starts a periodic MP drain;
/// running the MP pool dry switches the toggle back off (Java's
/// `false`-return-cancels-a-toggle path, SM 140) and reverts the stat, exactly
/// like the DoT/ManaDamOverTime tick chain this effect shares.
#[test]
fn mp_consume_per_level_toggle_drains_mp_and_self_deactivates() {
    use model::skill::effects::{SkillEffect, StatModifierEffect};
    use model::stats::{Stat, StatModifierType};
    const PLAYER: i32 = 5101;
    const STANCE: i32 = 92_560;
    let (mut world, ..) = combat_test_world();
    // 4 effect ticks of 500 ms: an upkeep of `8 × 4 × 0.5` = 16 MP every 2 s
    // (20 game ticks), out of the caster's 50.
    world.cfg.character.effect_tick_ratio_ms = 500;
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let toggle = Skill {
        id: STANCE,
        level: 1,
        operate_type: OperateType::Toggle,
        abnormal_type: "TEST_STANCE".into(),
        effects: vec![
            SkillEffect::StatModifier(StatModifierEffect {
                stat: Stat::AccuracyCombat,
                mode: StatModifierType::Diff,
                amount: 7.0,
                ..Default::default()
            }),
            SkillEffect::MpConsumePerLevel {
                power: 8.0,
                ticks: 4,
            },
        ],
        ..Default::default()
    };
    learn_skill(&mut world, PLAYER, &toggle);
    let base_accuracy = pcs(&world, PLAYER).accuracy;
    // Accuracy gained, MP, buffs up.
    let state = |world: &World| {
        (
            pcs(world, PLAYER).accuracy - base_accuracy,
            pvit(world, PLAYER).cur_mp,
            pbuffs(world, PLAYER),
        )
    };
    assert_eq!(state(&world), (0, 50.0, 0));

    // Toggle on: instant (no cast bar), the stat lands at once and no MP goes.
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(STANCE, false));
    assert_eq!(state(&world), (7, 50.0, 1), "switched on");

    advance_world(&mut world, 19);
    assert_eq!(state(&world), (7, 50.0, 1), "before the first upkeep");
    advance_world(&mut world, 1);
    assert_eq!(state(&world), (7, 34.0, 1), "the first upkeep");
    drain(&mut rx);
    advance_world(&mut world, 59);
    assert_eq!(state(&world), (7, 2.0, 1), "three paid, still on");

    // The fourth costs more than what is left: Java's `false` return.
    advance_world(&mut world, 1);
    assert_eq!(state(&world), (0, 2.0, 0), "switched itself off");
    assert!(
        has_system_message(
            &drain(&mut rx),
            server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP
        ),
        "deactivation SystemMessage sent"
    );
}

/// Soul Guard (1283, real dist data) moves P. Def. and nothing else: switching
/// it on and off leaves the current and the max MP alone (a toggle takes no
/// initial MP; its price is the `ManaDamOverTime` tick). The `UserInfo` each
/// switch sends carries the changed stat's block without the current or max
/// vitals, so a client has to keep the MP of the last `StatusUpdate`.
#[test]
fn soul_guard_switched_on_and_off_leaves_mp_alone() {
    const SOUL_GUARD: i32 = 1283;
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let mut rx = ingame_player_access(&mut world, 1, 5102, 0);
    world.comp_mut::<SkillBook>(5102).0.insert(SOUL_GUARD, 1);
    let before = pvit(&world, 5102);
    let p_def = pcs(&world, 5102).p_def;

    for on in [true, false] {
        drain(&mut rx);
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(SOUL_GUARD, false));
        assert_eq!(pbuffs(&world, 5102), usize::from(on), "switched: on = {on}");
        assert_eq!(pcs(&world, 5102).p_def > p_def, on, "P. Def.: on = {on}");
        let now = pvit(&world, 5102);
        assert_eq!(now.cur_mp, before.cur_mp, "current MP: on = {on}");
        assert_eq!(now.max_mp, before.max_mp, "max MP: on = {on}");

        let packets = drain(&mut rx);
        let info = packets
            .iter()
            .find(|p| p[0] == 0x32)
            .expect("a UserInfo with the changed stat");
        // Opcode, object id, size, mask bit count, then the mask bytes.
        // MAX_HPCPMP is bit 3 and CURRENT_HPMPCP_EXP_SP bit 4, from the top.
        assert_eq!(info[11] & 0x18, 0, "no vitals in it: on = {on}");
    }
}

/// A world whose class table has a second class to take as a subclass.
fn class_switch_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let base = world.data.player_templates.get(0).unwrap().clone();
    let mut other = base.clone();
    other.class_id = 3;
    world.data.player_templates = data::PlayerTemplateData::from_vec(vec![base, other]).into();
    (world, db, l)
}

/// Java `setActiveClass` stores the outgoing class with
/// `store(SUBCLASS_STORE_SKILL_COOLTIME)`: with the option off (the default)
/// only the reuses are written, and a logout's buff rows are deleted by the
/// login that restores them. So an inactive class index never holds a buff
/// row; one that an older build of this server left behind must not bring
/// its buff back on the first switch to that class. `restoreEffects` ends
/// with `DELETE_SKILL_SAVE` for the index either way.
#[test]
fn a_stale_buff_row_of_an_inactive_class_does_not_come_back_on_a_switch() {
    use crate::game_loop::character::subclass::{add_subclass, set_active_class};
    use data::model::components::skills::ClassBank;

    let (mut world, mut db, _l) = class_switch_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    assert!(!world.cfg.character.subclass_store_skill_cooltime);
    world
        .data
        .skill_data
        .insert_for_test(synthetic_buff(9500, 1, "STALE", 1, 1));
    add_subclass(&mut world, 3001, 3).unwrap();
    let stale = data::model::rows::SkillBuffRow {
        skill_id: 9500,
        skill_level: 1,
        remaining_time_secs: 70,
        suppressed_secs: 0,
    };
    if !world.objects.has_component::<ClassBank>(&3001) {
        world.objects.add_components(&3001, ClassBank::default());
    }
    world
        .comp_mut::<ClassBank>(3001)
        .effects
        .insert(1, (vec![stale], Vec::new()));
    let _ = drain_db(&mut db);

    assert!(set_active_class(&mut world, 3001, 1));

    assert!(
        !world
            .objects
            .get_component::<Buffs>(&3001)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == 9500)),
        "the stale row's buff is not applied"
    );
    assert!(
        drain_db(&mut db).iter().any(|c| matches!(
            c,
            db::DbCommand::DeleteSkillSave {
                char_id: 3001,
                class_index: 1
            }
        )),
        "restoreEffects deletes the incoming index's rows"
    );
}

/// With `SubclassStoreSkillCooltime` the outgoing class's buffs are stored
/// and come back, with the time they had left, on the switch back; the rows
/// are deleted once restored.
#[test]
fn a_class_switch_stores_and_restores_buffs_when_configured() {
    use crate::game_loop::character::subclass::{add_subclass, set_active_class};
    use crate::game_loop::skills::effects::apply_skill_effects;
    use data::model::components::skills::ClassBank;

    let (mut world, mut db, _l) = class_switch_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.cfg.character.subclass_store_skill_cooltime = true;
    // `synthetic_buff` lasts 100 s; 30 s of it are gone at the switch.
    let buff = synthetic_buff(9500, 1, "SWITCH", 1, 1);
    world.data.skill_data.insert_for_test(buff.clone());
    add_subclass(&mut world, 3001, 3).unwrap();
    apply_skill_effects(&mut world, 3001, 3001, &buff);
    world.tick += 300;

    assert!(set_active_class(&mut world, 3001, 1));
    assert!(
        !world
            .objects
            .get_component::<Buffs>(&3001)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == 9500)),
        "the base class's buff does not follow onto the subclass"
    );
    let _ = drain_db(&mut db);

    assert!(set_active_class(&mut world, 3001, 0));

    let restored = world
        .objects
        .get_component::<Buffs>(&3001)
        .and_then(|b| b.0.iter().find(|x| x.skill_id == 9500).cloned())
        .expect("the buff is back with the base class");
    assert_eq!(restored.expires_at_tick - world.tick, 700);
    assert!(
        drain_db(&mut db).iter().any(|c| matches!(
            c,
            db::DbCommand::DeleteSkillSave {
                char_id: 3001,
                class_index: 0
            }
        )),
        "the restored rows are deleted"
    );
    assert!(
        !world
            .objects
            .get_component::<ClassBank>(&3001)
            .is_some_and(|b| b.effects.contains_key(&0)),
        "and are gone from the in-memory bank"
    );
}
