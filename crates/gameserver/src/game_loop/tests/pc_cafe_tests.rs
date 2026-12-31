use super::*;
use commons::config::IniSection;

use crate::game_loop::character::pc_cafe;
use network::server_packets::sm_ids;

const PLAYER: i32 = 6001;
const CID: u32 = 1;

fn enable(world: &mut World, retail_like: bool) {
    world.cfg.premium.pc_cafe_enabled = true;
    world.cfg.premium.pc_cafe_retail_like = retail_like;
    world.cfg.premium.pc_cafe_only_premium = false;
    world.cfg.premium.pc_cafe_enable_double_points = false;
    world.cfg.premium.pc_cafe_random_point = false;
    world.cfg.premium.pc_cafe_reward_low_exp_kills = false;
}

fn points(world: &World) -> i32 {
    pc_cafe::points_of(world, PLAYER)
}

#[test]
fn the_retail_timer_pays_on_every_period_and_keeps_going() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, true);
    world.cfg.premium.pc_cafe_reward_time = 5_000;

    pc_cafe::on_enter_world(&mut world, PLAYER);
    drain(&mut out);
    assert_eq!(points(&world), 0, "nothing before the first period elapses");

    advance_ticks(&mut world, 50);
    assert_eq!(points(&world), 10, "one period, one flat award");
    let msgs = drain(&mut out);
    assert!(
        has_system_message(&msgs, sm_ids::YOU_EARNED_S1_PA_POINT_S),
        "the single-point message, not the double one"
    );
    assert!(
        has_opcode(&msgs, server_packets::opcodes::EX),
        "and an ExPCCafePointInfo to refresh the counter"
    );

    advance_ticks(&mut world, 100);
    assert_eq!(points(&world), 30, "the task re-arms itself");
}

#[test]
fn re_arming_replaces_the_timer_rather_than_doubling_it() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, true);
    world.cfg.premium.pc_cafe_reward_time = 5_000;

    pc_cafe::run(&mut world, PLAYER);
    advance_ticks(&mut world, 10);
    pc_cafe::run(&mut world, PLAYER);
    drain(&mut out);

    advance_ticks(&mut world, 100);
    assert_eq!(
        points(&world),
        20,
        "two periods' worth from one timer, not four from two"
    );
}

#[test]
fn the_timer_is_not_armed_when_disabled_or_not_retail_like() {
    for (enabled, retail) in [(false, true), (true, false)] {
        let (mut world, _db, _l) = cast_test_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        enable(&mut world, retail);
        world.cfg.premium.pc_cafe_enabled = enabled;
        world.cfg.premium.pc_cafe_reward_time = 5_000;

        pc_cafe::on_enter_world(&mut world, PLAYER);
        // Check the scheduling itself: the payout re-checks the same flags, so
        // a payout assertion alone would pass without the guard in `run`.
        assert!(
            !world
                .scheduler
                .pending_tasks_for_test()
                .iter()
                .any(|t| matches!(
                    t,
                    crate::game_loop::scheduler::ScheduledTask::PcCafeReward { .. }
                )),
            "enabled={enabled} retail_like={retail} arms no task"
        );
        advance_ticks(&mut world, 200);
        assert_eq!(
            points(&world),
            0,
            "enabled={enabled} retail_like={retail} pays nothing"
        );
    }
}

#[test]
fn logging_in_arms_the_timer() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = entering_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.pc_cafe_enabled = true;
    world.cfg.premium.pc_cafe_retail_like = true;

    handle_enter_world(&mut world, CID);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(
                t,
                crate::game_loop::scheduler::ScheduledTask::PcCafeReward { player_object_id, .. }
                    if *player_object_id == PLAYER
            )),
        "enter-world armed the PA-point timer"
    );
}

#[test]
fn only_premium_gates_the_award() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, true);
    world.cfg.premium.pc_cafe_reward_time = 5_000;
    world.cfg.premium.pc_cafe_only_premium = true;
    world.cfg.premium.enabled = true;

    pc_cafe::on_enter_world(&mut world, PLAYER);
    advance_ticks(&mut world, 60);
    assert_eq!(points(&world), 0, "no premium, no points");

    let account = world.player(PLAYER).account.clone();
    crate::game_loop::admin::premium::add_premium_time(
        &mut world,
        &account,
        30 * crate::game_loop::admin::premium::DAY_MILLIS,
    );
    advance_ticks(&mut world, 60);
    assert_eq!(points(&world), 10);
}

/// `points = exp * 0.0001 * rate`, truncated.
#[test]
fn the_exp_award_is_a_ten_thousandth_of_the_exp() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, false);

    pc_cafe::give_point(&mut world, PLAYER, 100_000.0);
    assert_eq!(points(&world), 10);

    world.cfg.premium.pc_cafe_point_rate = 2.5;
    pc_cafe::give_point(&mut world, PLAYER, 100_000.0);
    assert_eq!(points(&world), 35);

    // The exp path sends the DOUBLE-points message here on purpose; the retail
    // path does not.
    let msgs = drain(&mut out);
    assert!(has_system_message(
        &msgs,
        sm_ids::DOUBLE_POINTS_YOU_EARNED_S1_PA_POINT_S
    ));
    assert!(
        !has_system_message(&msgs, sm_ids::YOU_EARNED_S1_PA_POINT_S),
        "the correct single-point string never appears on this path"
    );
}

#[test]
fn the_exp_award_is_refused_in_the_guarded_states() {
    use data::model::components::space::ZoneFlags;
    use data::zone_data::ZoneKind;

    for (label, retail_like, zone, jailed) in [
        ("retail-like", true, None, false),
        ("peace zone", false, Some(ZoneKind::Peace), false),
        ("PVP zone", false, Some(ZoneKind::Pvp), false),
        ("siege zone", false, Some(ZoneKind::Siege), false),
        ("jailed", false, None, true),
    ] {
        let (mut world, _db, _l) = cast_test_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        enable(&mut world, retail_like);
        if let Some(kind) = zone {
            world.comp_mut::<ZoneFlags>(PLAYER).mask |= kind.bit();
        }
        world.player_mut(PLAYER).jailed = jailed;
        pc_cafe::give_point(&mut world, PLAYER, 10_000_000.0);
        assert_eq!(points(&world), 0, "{label}");
    }
}

#[test]
fn a_low_exp_kill_can_still_pay_one_point() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, false);
    world.cfg.premium.pc_cafe_reward_low_exp_kills = true;
    world.cfg.premium.pc_cafe_low_exp_kills_chance = 50;

    world.force_rolls([49]);
    pc_cafe::give_point(&mut world, PLAYER, 500.0);
    assert_eq!(points(&world), 1);

    world.force_rolls([50]);
    pc_cafe::give_point(&mut world, PLAYER, 500.0);
    assert_eq!(points(&world), 1, "the losing roll pays nothing");

    pc_cafe::give_point(&mut world, PLAYER, 0.0);
    assert_eq!(points(&world), 1);
}

#[test]
fn double_points_doubles_the_award_and_the_message() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, true);
    world.cfg.premium.pc_cafe_enable_double_points = true;
    world.cfg.premium.pc_cafe_double_points_chance = 10;

    world.force_rolls([9]);
    pc_cafe::give_retail_point(&mut world, PLAYER);
    assert_eq!(points(&world), 20);
    let msgs = drain(&mut out);
    assert!(has_system_message(
        &msgs,
        sm_ids::DOUBLE_POINTS_YOU_EARNED_S1_PA_POINT_S
    ));

    world.force_rolls([10]);
    pc_cafe::give_retail_point(&mut world, PLAYER);
    assert_eq!(points(&world), 30);
    let msgs = drain(&mut out);
    assert!(has_system_message(&msgs, sm_ids::YOU_EARNED_S1_PA_POINT_S));
}

#[test]
fn the_award_is_clamped_to_the_ceiling() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, true);
    world.cfg.premium.pc_cafe_max_points = 105;
    world.player_mut(PLAYER).pccafe_points = 100;

    pc_cafe::give_retail_point(&mut world, PLAYER);
    assert_eq!(points(&world), 105, "10 offered, 5 taken");
    pc_cafe::give_retail_point(&mut world, PLAYER);
    assert_eq!(points(&world), 105, "already full");
}

#[test]
fn the_retail_max_check_reads_the_award_not_the_balance() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    enable(&mut world, true);
    world.cfg.premium.pc_cafe_max_points = 5;

    pc_cafe::give_retail_point(&mut world, PLAYER);
    assert_eq!(points(&world), 0, "refused although the balance is empty");
    assert!(has_system_message(
        &drain(&mut out),
        sm_ids::YOU_HAVE_EARNED_THE_MAXIMUM_NUMBER_OF_PA_POINTS
    ));

    enable(&mut world, false);
    world.cfg.premium.pc_cafe_max_points = 5;
    pc_cafe::give_point(&mut world, PLAYER, 30_000.0);
    assert_eq!(points(&world), 3);
}

#[test]
fn a_real_kill_pays_pa_points_even_with_vitality_off() {
    const NPC_OID: i32 = 6100;

    for vitality_on in [true, false] {
        let (mut world, _db, _l) = cast_test_world();
        let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        enable(&mut world, false);
        world.cfg.character.enable_vitality = vitality_on;
        drain(&mut out);

        let mut t = data::npc_data::default_template(20001);
        t.type_name = "Monster".into();
        t.level = 10;
        t.base_hp_max = 100.0;
        t.exp = 1_000_000.0;
        t.sp = 100.0;
        world.data.npc_data.insert_for_test(t);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 0, 0, 0);
        add_hate(&mut world, NPC_OID, PLAYER, 100.0, 100.0);
        world.vitals_mut(NPC_OID).cur_hp = 1.0;
        crate::game_loop::npc::death::npc_do_die(&mut world, NPC_OID, PLAYER);

        assert!(
            points(&world) > 0,
            "vitality on={vitality_on}: the kill still pays PA points"
        );
    }
}

#[test]
fn the_pc_cafe_block_is_read_from_premium_system_ini() {
    let files = [
        (
            "config/Custom/PremiumSystem.ini",
            "PcCafeEnabled = True\n\
             PcCafeOnlyPremium = True\n\
             PcCafeRetailLike = False\n\
             PcCafeRewardTime = 7000\n\
             MaxPcCafePoints = 900\n\
             DoublingAcquisitionPoints = True\n\
             DoublingAcquisitionPointsChance = 30\n\
             AcquisitionPointsRetailLikePoints = 4\n\
             AcquisitionPointsRate = 2.5\n\
             AcquisitionPointsRandom = True\n\
             RewardLowExpKills = False\n\
             RewardLowExpKillsChance = 60\n",
        ),
        (
            "config/Custom/PcCafe.ini",
            "PcCafeEnabled = False\nPcCafeRewardTime = 1\n",
        ),
    ];
    let cfg = premium_config("pc_cafe_keys", &files);
    assert!(cfg.pc_cafe_enabled);
    assert!(cfg.pc_cafe_only_premium);
    assert!(!cfg.pc_cafe_retail_like);
    assert_eq!(cfg.pc_cafe_reward_time, 7_000);
    assert_eq!(cfg.pc_cafe_max_points, 900);
    assert!(cfg.pc_cafe_enable_double_points);
    assert_eq!(cfg.pc_cafe_double_points_chance, 30);
    assert_eq!(cfg.acquisition_pc_cafe_retail_like_points, 4);
    assert_eq!(cfg.pc_cafe_point_rate, 2.5);
    assert!(cfg.pc_cafe_random_point);
    assert!(!cfg.pc_cafe_reward_low_exp_kills);
    assert_eq!(cfg.pc_cafe_low_exp_kills_chance, 60);
}

fn premium_config(_name: &str, files: &[(&str, &str)]) -> data::config::premium::PremiumConfig {
    data::dist::with_datapack_files(files, data::config::premium::PremiumConfig::load_from)
}

/// Outside 0..=100 the doubling chance falls back to 1 while the low-exp chance
/// is clamped; a negative max becomes 0 and a negative rate 1.
#[test]
fn the_out_of_range_rules_differ_between_the_two_chances() {
    let ini = "DoublingAcquisitionPointsChance = 500\n\
               RewardLowExpKillsChance = 500\n\
               MaxPcCafePoints = -7\n\
               AcquisitionPointsRate = -2.0\n";
    let cfg = premium_config("pc_cafe_range", &[("config/Custom/PremiumSystem.ini", ini)]);
    assert_eq!(cfg.pc_cafe_double_points_chance, 1, "reset, not clamped");
    assert_eq!(cfg.pc_cafe_low_exp_kills_chance, 100, "clamped, not reset");
    assert_eq!(cfg.pc_cafe_max_points, 0);
    assert!((cfg.pc_cafe_point_rate - 1.0).abs() < 1e-9);
}

#[test]
fn buying_premium_arms_the_timer_on_both_paths() {
    let armed = |world: &World, oid: i32| {
        world.scheduler.pending_tasks_for_test().iter().any(|t| {
            matches!(
                t,
                crate::game_loop::scheduler::ScheduledTask::PcCafeReward { player_object_id, .. }
                    if *player_object_id == oid
            )
        })
    };

    let (mut world, _db, _l) = cast_test_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.premium.enabled = true;
    world.cfg.premium.pc_cafe_enabled = true;
    world.cfg.premium.pc_cafe_retail_like = true;
    world.cfg.community_board.enabled = true;
    world.cfg.community_board.community_premium_system = true;
    world.cfg.community_board.premium_price_per_day = 0;
    drain(&mut out);
    assert!(!armed(&world, PLAYER), "nothing armed yet");

    crate::game_loop::community_board::handle_parse_command(&mut world, CID, "_bbspremium;7");
    assert!(armed(&world, PLAYER), "the board purchase armed the timer");

    // `admin_world` loads the access level and admin command tables, without
    // which `use_admin_command` refuses silently.
    let (mut world, _tx, _db, _l) = admin_world();
    let _out = ingame_player_access(&mut world, CID, PLAYER, 100);
    world.cfg.premium.enabled = true;
    world.cfg.premium.pc_cafe_enabled = true;
    world.cfg.premium.pc_cafe_retail_like = true;
    let account = world.player(PLAYER).account.clone();
    assert!(!armed(&world, PLAYER));

    crate::game_loop::admin::use_admin_command(
        &mut world,
        CID,
        &format!("admin_premium_add1 {account}"),
        false,
    );
    assert!(armed(&world, PLAYER), "the GM grant armed it too");
}

#[test]
fn a_party_kill_pays_each_member_from_their_own_share() {
    const OTHER: i32 = 6002;

    let (mut world, _db, _l) = cast_test_world();
    let _a = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _b = ingame_caster(&mut world, 2, OTHER, 0, 0);
    enable(&mut world, false);

    let mut t = data::npc_data::default_template(20002);
    t.type_name = "Monster".into();
    t.level = 10;
    world.data.npc_data.insert_for_test(t.clone());

    crate::game_loop::party::distribute_xp_and_sp(
        &mut world,
        &[(PLAYER, 10), (OTHER, 10)],
        10,
        200_000.0,
        0.0,
        &t,
        false, // not a raid or a raid minion
        true,  // not a champion kill, so vitality and PA points apply
    );

    let a = pc_cafe::points_of(&world, PLAYER);
    let b = pc_cafe::points_of(&world, OTHER);
    assert_eq!(a, b, "an even split pays both members alike");
    assert!(
        (10..20).contains(&a),
        "each member's share, not the party total: {a}"
    );
}
