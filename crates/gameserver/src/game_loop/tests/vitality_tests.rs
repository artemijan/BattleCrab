//! Vitality (G16): the pool's clamp/notify behaviour, the kill-cost formula,
//! the exp/sp bonus multiplier it feeds, and the premium reward rates.

use super::*;

use crate::game_loop::character::vitality;
use data::model::{MAX_VITALITY_POINTS, MIN_VITALITY_POINTS};
use network::server_packets::sm_ids;

const CID: u32 = 1;
const OID: i32 = 268_500_001;

/// A world with vitality switched on, matching this dist's `Player.ini`.
fn vitality_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, tx, rx, link) = test_world();
    // `for_test` ships an empty experience table, which caps exp at -1; give
    // the world a real ladder so the reward assertions mean something.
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

// ---------------------------------------------------------------------------
// The pool itself (`PlayerStat.setVitalityPoints` / `updateVitalityPoints`)
// ---------------------------------------------------------------------------

/// Setting the pool clamps to `0..=140_000` and announces a gain plus the "at
/// maximum" / "exhausted" edge line. Java would also send
/// `YOUR_VITALITY_HAS_DECREASED`; it is suppressed on purpose (every monster
/// kill drains the pool), so a plain drain says nothing. `quiet = true` (what
/// `//set_vitality` uses) drops the messages too; the gauge packet goes out in
/// every case (Java sends it outside the quiet guard). The same value again
/// returns false and sends nothing.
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

/// `updateVitalityPoints` applies a signed delta and floors at 0.
/// `RateVitalityLost` scales a consumption, `RateVitalityGain` a restore, and
/// `useRates = false` bypasses both. With `EnableVitality = False` the whole
/// path is inert (Java's first guard).
#[test]
fn an_update_applies_the_rated_delta_and_floors_at_zero() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let _out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    // Rates (lost, gain), then the pool, the delta, `useRates` and the result.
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

// ---------------------------------------------------------------------------
// The exp/sp bonus (`getVitalityExpBonus` / `getExpBonusMultiplier`)
// ---------------------------------------------------------------------------

/// Any remaining point buys the full `RateVitalityExpMultiplier`; an empty
/// pool buys nothing. Java's test is `getVitalityPoints() > 0`, not a ratio.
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

/// The multiplier reaches the reward: the same kill pays double while vitality
/// lasts, and the acquisition message reports the surplus in its bonus slot.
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

    // SM params: [finalExp, expBonus, finalSp, spBonus] — the bonus half is
    // the surplus over base, i.e. 1000 exp / 100 sp.
    let expected = server_packets::system_message_with(
        sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4,
        &[2000, 1000, 200, 100].map(server_packets::SmParam::Long),
    );
    assert!(drain(&mut out).contains(&expected));

    // Drained pool: the same call now pays base only.
    set_vitality(&mut world, OID, 0);
    let before = world.player(OID).exp;
    crate::game_loop::death::add_exp_and_sp(&mut world, OID, 1000.0, 100.0, true);
    let gained = world.player(OID).exp - before;
    assert_eq!(gained, 1000);
}

/// `use_bonuses = false` — the quest / `//add_exp_sp` overload — never applies
/// the multiplier, even on a full pool.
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

// ---------------------------------------------------------------------------
// The kill cost (`Attackable.getVitalityPoints`)
// ---------------------------------------------------------------------------

/// Below level 85 the divisor is a hard-coded 1000 and the level gap is
/// floored at 1: `-(exp / 1000 * max(playerLvl - npcLvl, 1))`. Any
/// positive-exp kill costs at least one point (Java's `Math.max(…, 1)`), and a
/// mob with no level or no exp reward costs nothing.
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

/// From level 85 the divisor is `VitalityConsumeByBoss` for anything Java
/// flags `_isRaid` — which `Monster.onSpawn` sets on a raid's minion — and
/// `VitalityConsumeByMob` otherwise. The minion is still a plain `Monster`,
/// so the kill is a charge, not the boss classes' restore.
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

    // exp 11 250 at level 85, gap floored to 1: 11250 / 2250 = 5 as a mob.
    set_vitality(&mut world, OID, 10_000);
    crate::game_loop::death::consume_kill_vitality(&mut world, OID, 85, &t, 11_250.0, false);
    assert_eq!(vitality_of(&world, OID), 9_995);

    // The same monster as a raid's minion: 11250 / 1125 = 10, still a charge.
    set_vitality(&mut world, OID, 10_000);
    crate::game_loop::death::consume_kill_vitality(&mut world, OID, 85, &t, 11_250.0, true);
    assert_eq!(vitality_of(&world, OID), 9_990);

    // A `RaidBoss` restores by the boss amount (`-super.getVitalityPoints`).
    t.type_name = "RaidBoss".into();
    set_vitality(&mut world, OID, 10_000);
    crate::game_loop::death::consume_kill_vitality(&mut world, OID, 85, &t, 11_250.0, true);
    assert_eq!(vitality_of(&world, OID), 10_010);
}

/// A real kill drains the killer's pool through the full `calculate_rewards`
/// path: 5000 exp, before the vitality bonus, costs 5 points.
#[test]
fn killing_a_monster_drains_vitality() {
    let (mut world, _tx, _rx, _l) = vitality_world();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    set_vitality(&mut world, OID, 10_000);
    drain(&mut out);

    // Register the template first, with a real exp reward — the kill is only
    // worth vitality when `getExpReward() > 0`.
    let mut t = data::npc_data::default_template(20001);
    t.type_name = "Monster".into();
    t.level = 10;
    t.base_hp_max = 100.0;
    t.base_mp_max = 50.0;
    t.exp = 5000.0;
    t.sp = 100.0;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 0, 0, 0);

    // Rewards are shared by *damage dealt*, so the killer needs an aggro-list
    // entry — the real path fills this in from `Attackable.addDamage`.
    add_hate(&mut world, NPC_OID, OID, 100.0, 100.0);
    world.vitals_mut(NPC_OID).cur_hp = 1.0;
    crate::game_loop::npc::death::npc_do_die(&mut world, NPC_OID, OID);

    assert_eq!(vitality_of(&world, OID), 10_000 - 5);
}
