use super::*;

use crate::game_loop::character::vitality;
use data::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS};
use network::server_packets::sm_ids;

const CID: u32 = 1;
const OID: i32 = 268_500_001;

fn vitality_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, tx, rx, link) = test_world();
    // `for_test` ships an empty experience table, which caps exp at -1.
    world.data.experience = data::ExperienceData::from_table(
        vec![
            0, 0, 1000, 5000, 20_000, 100_000, 500_000, 2_000_000, 10_000_000,
        ],
        8,
    )
    .into();
    world.cfg.character.enable_vitality = true;
    world.cfg.rates.rate_vitality_exp_multiplier = 2.0;
    world.cfg.rates.rate_vitality_gain = 1.0;
    world.cfg.rates.rate_vitality_lost = 1.0;
    (world, tx, rx, link)
}

#[test]
fn setting_the_pool_clamps_and_announces() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    let lines = [
        sm_ids::YOUR_VITALITY_HAS_INCREASED,
        sm_ids::YOUR_VITALITY_IS_AT_MAXIMUM,
        sm_ids::YOUR_VITALITY_HAS_DECREASED,
        sm_ids::YOUR_VITALITY_IS_FULLY_EXHAUSTED,
    ];
    for (case, from, to, quiet, lands, heard) in [
        (
            "over the cap",
            1000,
            999_999,
            false,
            MAX_VITALITY_POINTS,
            &lines[..2],
        ),
        (
            "below empty",
            1000,
            -50,
            false,
            MIN_VITALITY_POINTS,
            &lines[3..],
        ),
        (
            "an ordinary drain",
            50_000,
            49_000,
            false,
            49_000,
            &lines[..0],
        ),
        ("a quiet gain", 1000, 5000, true, 5000, &lines[..0]),
    ] {
        set_vitality(&mut world, OID, from);
        drain(&mut out);
        assert!(
            vitality::set_vitality_points(&mut world, OID, to, quiet),
            "{case}"
        );
        assert_eq!(vitality_of(&world, OID), lands, "{case}");
        let packets = drain(&mut out);
        for line in lines {
            assert_eq!(
                has_sm(&packets, line),
                heard.contains(&line),
                "{case}: message {line}"
            );
        }
        assert!(
            packets.iter().any(|p| is_ex(p, 0xA1)),
            "{case}: expected ExVitalityPointInfo"
        );
    }

    assert!(!vitality::set_vitality_points(&mut world, OID, 5000, false));
    assert!(drain(&mut out).is_empty(), "the same value");
}

#[test]
fn an_update_applies_the_rated_delta_and_floors_at_zero() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let _out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    for (case, lost, gain, from, delta, use_rates, lands) in [
        ("rates of 1", 1.0, 1.0, 500, -200, true, 300),
        (
            "an overdraw",
            1.0,
            1.0,
            300,
            -9999,
            true,
            MIN_VITALITY_POINTS,
        ),
        ("lost ×3", 3.0, 10.0, 1000, -100, true, 700),
        ("gain ×10", 3.0, 10.0, 700, 30, true, 1000),
        ("no rates", 3.0, 10.0, 1000, -100, false, 900),
    ] {
        world.cfg.rates.rate_vitality_lost = lost;
        world.cfg.rates.rate_vitality_gain = gain;
        set_vitality(&mut world, OID, from);
        vitality::update_vitality_points(&mut world, OID, delta, use_rates, true);
        assert_eq!(vitality_of(&world, OID), lands, "{case}");
    }

    world.cfg.character.enable_vitality = false;
    set_vitality(&mut world, OID, 500);
    assert!(!vitality::update_vitality_points(
        &mut world, OID, -200, true, true
    ));
    assert_eq!(vitality_of(&world, OID), 500, "the system is off");
}

#[test]
fn exp_bonus_is_all_or_nothing() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let _out = ingame_player(&mut world, CID, OID, 0, 0, 0);

    set_vitality(&mut world, OID, 1);
    assert_eq!(vitality::vitality_exp_bonus(&world, OID), 2.0);
    assert_eq!(vitality::exp_bonus_multiplier(&world, OID), 2.0);

    set_vitality(&mut world, OID, 0);
    assert_eq!(vitality::vitality_exp_bonus(&world, OID), 1.0);
    assert_eq!(vitality::exp_bonus_multiplier(&world, OID), 1.0);
}

#[test]
fn vitality_doubles_awarded_exp_and_reports_the_bonus() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    set_vitality(&mut world, OID, 10_000);
    drain(&mut out);

    let before = world.player(OID).exp;
    crate::game_loop::death::add_exp_and_sp(&mut world, OID, 1000.0, 100.0, true);
    let gained = world.player(OID).exp - before;
    assert_eq!(gained, 2000, "×2 vitality multiplier");

    // SM params: [finalExp, expBonus, finalSp, spBonus]; the bonus is the
    // surplus over base.
    let expected = server_packets::system_message_with(
        sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4,
        &[2000, 1000, 200, 100].map(server_packets::SmParam::Long),
    );
    assert!(drain(&mut out).contains(&expected));

    set_vitality(&mut world, OID, 0);
    let before = world.player(OID).exp;
    crate::game_loop::death::add_exp_and_sp(&mut world, OID, 1000.0, 100.0, true);
    let gained = world.player(OID).exp - before;
    assert_eq!(gained, 1000);
}

#[test]
fn quest_rewards_skip_the_vitality_bonus() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    set_vitality(&mut world, OID, MAX_VITALITY_POINTS);
    drain(&mut out);

    let before = world.player(OID).exp;
    crate::game_loop::death::add_exp_and_sp(&mut world, OID, 1000.0, 0.0, false);
    assert_eq!(world.player(OID).exp - before, 1000);
}

#[test]
fn kill_cost_uses_the_sub_85_formula() {
    let (world, _tx, _rx, _l) = vitality_world();
    for (case, npc_level, exp_reward, player_level, exp, cost) in [
        ("same level: the gap is 1", 20, 100.0, 20, 5000.0, -5),
        ("five levels above", 20, 100.0, 25, 5000.0, -25),
        ("below the mob", 40, 100.0, 20, 5000.0, -5),
        ("tiny exp truncates to 0", 10, 100.0, 10, 1.0, -1),
        ("no exp reward", 10, 0.0, 10, 500.0, 0),
        ("a level-less NPC", 0, 100.0, 10, 500.0, 0),
    ] {
        assert_eq!(
            vitality::kill_vitality_delta(&world, npc_level, exp_reward, player_level, exp, false),
            cost,
            "{case}"
        );
    }
}

#[test]
fn a_raid_minion_is_charged_at_the_boss_divisor() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    world.cfg.npc.vitality_consume_by_mob = 2250;
    world.cfg.npc.vitality_consume_by_boss = 1125;
    drain(&mut out);

    let mut t = data::npc_data::default_template(20003);
    t.type_name = "Monster".into();
    t.level = 85;
    t.exp = 5000.0;

    // 11250 exp at level 85, gap floored to 1: 11250 / 2250 = 5 as a mob.
    set_vitality(&mut world, OID, 10_000);
    crate::game_loop::death::consume_kill_vitality(&mut world, OID, 85, &t, 11_250.0, false);
    assert_eq!(vitality_of(&world, OID), 9_995);

    // As a raid's minion: 11250 / 1125 = 10, still a charge.
    set_vitality(&mut world, OID, 10_000);
    crate::game_loop::death::consume_kill_vitality(&mut world, OID, 85, &t, 11_250.0, true);
    assert_eq!(vitality_of(&world, OID), 9_990);

    t.type_name = "RaidBoss".into();
    set_vitality(&mut world, OID, 10_000);
    crate::game_loop::death::consume_kill_vitality(&mut world, OID, 85, &t, 11_250.0, true);
    assert_eq!(vitality_of(&world, OID), 10_010);
}

#[test]
fn killing_a_monster_drains_vitality() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    set_vitality(&mut world, OID, 10_000);
    drain(&mut out);

    register_npc_with(&mut world, 20001, "Monster", 10, 100.0, |t| {
        (t.base_mp_max, t.exp, t.sp) = (50.0, 5000.0, 100.0);
    });
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 0, 0, 0);

    add_hate(&mut world, NPC_OID, OID, 100.0, 100.0);
    world.vitals_mut(NPC_OID).cur_hp = 1.0;
    crate::game_loop::npc::death::npc_do_die(&mut world, NPC_OID, OID);

    assert_eq!(vitality_of(&world, OID), 10_000 - 5);
}
