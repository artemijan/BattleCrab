use super::*;

use crate::game_loop::combat::death::add_exp_and_sp;
use crate::game_loop::combat::pvp;
use data::model::components::combat::PvpState;
use data::model::components::space::ZoneFlags;

const KILLER: i32 = 2001;
const VICTIM: i32 = 2002;
const KILLER_CID: u32 = 1;
const VICTIM_CID: u32 = 2;

fn two_players(world: &mut World) {
    let _k = ingame_caster(world, KILLER_CID, KILLER, 0, 0);
    let _v = ingame_caster(world, VICTIM_CID, VICTIM, 50, 0);
}

fn record(world: &World, oid: i32) -> (i32, i32, i32) {
    let p = player(world, oid);
    (p.pvp_kills, p.pk_kills, p.reputation)
}

fn stand_in_an_arena(world: &mut World, oid: i32) {
    world.comp_mut::<ZoneFlags>(oid).mask = data::zone_data::ZoneKind::Pvp.bit();
}

fn flag(world: &mut World, oid: i32) {
    let flagged = PvpState {
        flag: 1,
        ..Default::default()
    };
    world.objects.add_components(&oid, flagged);
}

fn kill(world: &mut World) {
    pvp::on_kill_update_pvp_reputation(world, KILLER, VICTIM);
}

#[test]
fn karma_gain_follows_the_pk_count_brackets() {
    // < 99: ((pk * 0.5 + 1) * 60) * 12
    assert_eq!(pvp::calculate_karma_gain(0), 720);
    assert_eq!(pvp::calculate_karma_gain(1), 1080);
    assert_eq!(pvp::calculate_karma_gain(98), 36_000);
    // < 180: ((pk * 0.125 + 37.75) * 60) * 12
    assert_eq!(pvp::calculate_karma_gain(99), 36_090);
    // >= 180: flat.
    assert_eq!(pvp::calculate_karma_gain(180), 43_200);
    assert_eq!(pvp::calculate_karma_gain(500), 43_200);
    assert!(pvp::calculate_karma_gain(50) > pvp::calculate_karma_gain(10));
}

#[test]
fn a_lawful_kill_is_a_pvp_kill_without_karma() {
    for victim in ["flagged", "a PK", "on the dark side"] {
        let (mut world, _db, _l) = cast_test_world();
        two_players(&mut world);
        world.cfg.pvp.reputation_increase = 100;
        world.cfg.pvp.max_reputation = 500;
        match victim {
            "flagged" => flag(&mut world, VICTIM),
            "a PK" => world.player_mut(VICTIM).reputation = -5000,
            _ => {
                world.castles = vec![castle_row(8, "Rune")];
                world.castles[0].side = data::model::castle::CastleSide::Dark;
                let mut clan = test_clan(77, VICTIM);
                clan.castle_id = 8;
                world.clans.insert(77, clan);
                world.player_mut(VICTIM).clan_id = 77;
            }
        }

        kill(&mut world);

        let earned = if victim == "a PK" { 100 } else { 0 };
        assert_eq!(record(&world, KILLER), (1, 0, earned), "victim {victim}");
    }
}

#[test]
fn first_offence_resets_positive_reputation() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);
    world.player_mut(KILLER).reputation = 500;

    kill(&mut world);

    assert_eq!(record(&world, KILLER), (0, 1, 0));
}

#[test]
fn killing_a_clean_player_costs_karma() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);

    kill(&mut world);
    let first = -pvp::calculate_karma_gain(0);
    assert_eq!(record(&world, KILLER), (0, 1, first));

    kill(&mut world);
    let second = first - pvp::calculate_karma_gain(1);
    assert_eq!(record(&world, KILLER), (0, 2, second));
}

#[test]
fn pvp_zone_kills_count_for_nothing() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);
    for oid in [KILLER, VICTIM] {
        stand_in_an_arena(&mut world, oid);
    }

    kill(&mut world);

    assert_eq!(record(&world, KILLER), (0, 0, 0));
}

#[test]
fn monster_kills_move_no_counters() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);

    pvp::on_kill_update_pvp_reputation(&mut world, NPC_OID, VICTIM);

    let p = player(&world, VICTIM);
    assert_eq!((p.pk_kills, p.reputation), (0, 0));
}

#[test]
fn check_if_pvp_classifies_targets() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);

    assert!(
        !pvp::check_if_pvp(&world, KILLER, VICTIM),
        "a clean stranger is not a lawful target"
    );
    assert!(
        !pvp::check_if_pvp(&world, KILLER, KILLER),
        "self is never PvP"
    );

    flag(&mut world, VICTIM);
    assert!(
        pvp::check_if_pvp(&world, KILLER, VICTIM),
        "a flagged target is lawful"
    );

    world.objects.add_components(&VICTIM, PvpState::default());
    world.player_mut(VICTIM).reputation = -1;
    assert!(pvp::check_if_pvp(&world, KILLER, VICTIM), "a PK is lawful");
}

#[test]
fn blessing_of_protection_blocks_the_pk_both_ways() {
    use data::model::components::combat::Intent;
    use data::model::skill::BuffSlot;
    use data::model::skill::active_buff::ActiveBuff;

    let (mut world, ..) = combat_test_world();
    two_players(&mut world);
    {
        let p = world.player_mut(KILLER);
        p.level = 30;
        p.reputation = -500;
    }
    set_level(&mut world, VICTIM, 15);
    world.objects.add_components(
        &VICTIM,
        Buffs(vec![ActiveBuff {
            skill_id: 5182,
            abnormal_type: "PK_PROTECT".to_string(),
            abnormal_level: 1,
            slot: BuffSlot::Uncapped,
            ..test_buff()
        }]),
    );

    combat::start_attack_intent(&mut world, KILLER_CID, KILLER, VICTIM);
    assert!(
        !world.objects.has_component::<Intent>(&KILLER),
        "the chaotic attacker is refused"
    );

    combat::start_attack_intent(&mut world, VICTIM_CID, VICTIM, KILLER);
    assert!(
        !world.objects.has_component::<Intent>(&VICTIM),
        "the shield is symmetric"
    );

    world.player_mut(KILLER).reputation = 0;
    combat::start_attack_intent(&mut world, KILLER_CID, KILLER, VICTIM);
    assert!(
        world.objects.has_component::<Intent>(&KILLER),
        "no karma, no protection"
    );
    world.objects.remove_component::<Intent>(&KILLER);

    world.player_mut(KILLER).reputation = -500;
    stand_in_an_arena(&mut world, VICTIM);
    combat::start_attack_intent(&mut world, KILLER_CID, KILLER, VICTIM);
    assert!(
        world.objects.has_component::<Intent>(&KILLER),
        "a PVP zone suspends the blessing"
    );
}

fn pk_at(world: &mut World, oid: i32, level: i32, reputation: i32) {
    world.data.karma.insert_for_test(10, 2.0);
    world.data.karma.insert_for_test(70, 200.0);
    let p = world.player_mut(oid);
    p.level = level;
    p.reputation = reputation;
}

/// 30 * 2.0 * 6000 = 360 000 exp buys 6000 karma back at level 10.
#[test]
fn hunting_works_a_pks_karma_off() {
    for (label, before, cursed_weapon, after) in [
        ("a PK", -50_000, 0, -44_000),
        ("a PK nearly clean", -100, 0, 0),
        ("a good name", 500, 0, 500),
        ("a cursed weapon's bearer", -50_000, 8190, -50_000),
    ] {
        let (mut world, ..) = test_world();
        two_players(&mut world);
        pk_at(&mut world, KILLER, 10, before);
        world.player_mut(KILLER).cursed_weapon_equipped_id = cursed_weapon;

        add_exp_and_sp(&mut world, KILLER, 360_000.0, 0.0, false);

        assert_eq!(player(&world, KILLER).reputation, after, "{label}");
    }
}

#[test]
fn karma_decay_slows_down_with_level() {
    let redeemed = |level: i32| {
        let (mut world, ..) = test_world();
        two_players(&mut world);
        pk_at(&mut world, KILLER, level, -1_000_000);
        add_exp_and_sp(&mut world, KILLER, 360_000.0, 0.0, false);
        player(&world, KILLER).reputation + 1_000_000
    };
    let (low, high) = (redeemed(10), redeemed(70));
    assert!(low > 0 && high > 0, "both redeem something ({low}, {high})");
    assert_eq!(
        low / high,
        100,
        "the level-70 divisor is 100x the level-10 one, so redemption is 100x slower"
    );
}

#[test]
fn a_pvp_zone_exempts_an_ordinary_player_but_not_a_gm() {
    let in_arena_redeems = |gm: bool| {
        let (mut world, ..) = test_world();
        two_players(&mut world);
        pk_at(&mut world, KILLER, 10, -50_000);
        stand_in_an_arena(&mut world, KILLER);
        if gm {
            // `is_gm` needs `AccessLevels.xml`, which the fixture world ships
            // empty; without it the branch never runs.
            world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
            world.player_mut(KILLER).access_level = 100;
        }
        add_exp_and_sp(&mut world, KILLER, 360_000.0, 0.0, false);
        player(&world, KILLER).reputation != -50_000
    };
    assert!(!in_arena_redeems(false), "an arena grind buys nothing");
    assert!(in_arena_redeems(true), "a GM is exempt from the exemption");
}

/// `RateKarmaLost` -1 means `RateXp`: it divides the exp before the per-level
/// divisor, so the XP rate cancels out.
#[test]
fn the_xp_rate_does_not_make_redemption_cheaper() {
    let redeemed = |rate: f64| {
        let (mut world, ..) = test_world();
        two_players(&mut world);
        world.cfg.rates.rate_karma_lost = rate;
        pk_at(&mut world, KILLER, 10, -1_000_000);
        add_exp_and_sp(&mut world, KILLER, 360_000.0 * rate, 0.0, false);
        player(&world, KILLER).reputation + 1_000_000
    };
    assert!(redeemed(1.0) > 0, "the baseline actually redeems something");
    assert_eq!(
        redeemed(1.0),
        redeemed(10.0),
        "ten times the exp at ten times the rate redeems the same karma"
    );
}

#[test]
fn pvp_flag_durations_follow_the_config() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);
    world.cfg.pvp.pvp_normal_time_ms = 30_000;
    world.cfg.pvp.pvp_pvp_time_ms = 5_000;
    world.tick = 1_000;

    pvp::update_pvp_status_target(&mut world, KILLER, VICTIM);
    let st = world.comp::<PvpState>(KILLER);
    assert_eq!(st.flag, 1, "attacker is flagged");
    assert_eq!(
        st.expires_tick,
        1_000 + 300,
        "the clean-target flag lasts PvPVsNormalTime"
    );

    world.comp_mut::<PvpState>(VICTIM).flag = 1;
    world.tick = 2_000;
    pvp::update_pvp_status_target(&mut world, KILLER, VICTIM);
    assert_eq!(
        world.comp::<PvpState>(KILLER).expires_tick,
        2_000 + 50,
        "against a flagged target it is PvPVsPvPTime"
    );
}

#[test]
fn reputation_is_clamped_to_the_configured_maximum() {
    let (mut world, _db, _l) = cast_test_world();
    two_players(&mut world);
    world.cfg.pvp.reputation_increase = 500;
    world.cfg.pvp.max_reputation = 100;
    world.player_mut(VICTIM).reputation = -1;

    kill(&mut world);

    assert_eq!(
        player(&world, KILLER).reputation,
        100,
        "500 earned, clamped to MaxReputation"
    );
}
