use super::*;
use crate::game_loop::skills::abnormal::has_buff;
use commons::number::ToNumber;

use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;

use crate::game_loop::combat::death::{do_revive_with, handle_revive_answer, revive_request};

const REVIVER: i32 = 9601;
const CORPSE: i32 = 9602;
const CID: u32 = 1;
const TCID: u32 = 2;
const DIST: &str = data::DIST_GAME;

fn kill(world: &mut World, oid: i32, lost_exp: i64) {
    world.vitals_mut(oid).dead = true;
    // Deep inside level 40, so a restore does not relevel them.
    let exp = world.data.experience.exp_for_level(KILL_LEVEL) + BASE_EXP;
    let p = &mut *world.player_mut(oid);
    p.level = KILL_LEVEL;
    p.lost_exp_on_death = lost_exp;
    p.exp = exp;
}

const KILL_LEVEL: i32 = 40;

const BASE_EXP: i64 = 100;

fn level_floor(world: &World, oid: i32) -> i64 {
    let level = world.player(oid).level;
    world.data.experience.exp_for_level(level)
}

fn is_dead(world: &World, oid: i32) -> bool {
    world.vitals(oid).dead
}

/// Once the WIT bonus has added more than 20, the restore percent gets a
/// further flat +20.
#[test]
fn restore_percent_matches_javas_formula_including_the_plus_twenty_jump() {
    use data::model::formulas::land_rate::calc_resurrect_restore_percent;

    for (base, bonus, expected, why) in [
        (0.0, 5.0, 0.0, "0 short-circuits before any scaling"),
        (100.0, 5.0, 100.0, "so does 100"),
        (80.0, 2.0, 90.0, "clamped at 90"),
        (50.0, 0.5, 50.0, "never below the declared base"),
    ] {
        let restored = calc_resurrect_restore_percent(base, bonus);
        assert_eq!(restored, expected, "{why}");
    }
    // A modest bonus scales: 40 * 1.2 = 48, and 48 - 40 = 8 ≤ 20, no jump.
    assert!((calc_resurrect_restore_percent(40.0, 1.2) - 48.0).abs() < 1e-9);
    // A big one jumps: 40 * 1.6 = 64; 64 - 40 = 24 > 20, so +20 → 84.
    assert!((calc_resurrect_restore_percent(40.0, 1.6) - 84.0).abs() < 1e-9);
}

#[test]
fn a_proposal_waits_on_a_corpse_and_keeps_out_the_next() {
    let (mut world, _db, _l) = cast_test_world();
    let _r = ingame_caster(&mut world, CID, REVIVER, 0, 0);
    let _c = ingame_caster(&mut world, TCID, CORPSE, 40, 0);

    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1016, 0);
    assert!(
        world.player(CORPSE).revive_request.is_none(),
        "a living player gets no proposal"
    );

    kill(&mut world, CORPSE, 10_000);
    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1016, 0);
    assert!(is_dead(&world, CORPSE), "still dead until they accept");
    let first = world.player(CORPSE).revive_request;
    assert!(first.is_some(), "but the proposal is recorded");

    revive_request(&mut world, REVIVER, CORPSE, 90, 10, 10, 0, 1016, 0);
    assert_eq!(
        world.player(CORPSE).revive_request,
        first,
        "the pending proposal is untouched by the second attempt"
    );
}

#[test]
fn accepting_revives_with_the_skills_percentages_and_restores_xp() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.experience = data::ExperienceData::load_from(DIST).into();
    let _r = ingame_caster(&mut world, CID, REVIVER, 0, 0);
    let _c = ingame_caster(&mut world, TCID, CORPSE, 40, 0);
    kill(&mut world, CORPSE, 10_000);
    revive_request(&mut world, REVIVER, CORPSE, 40, 50, 30, 20, 1016, 0);
    let request = world.player(CORPSE).revive_request.expect("proposed");
    assert!((40.0..=90.0).contains(&request.restore_percent));

    let dialog = network::server_packets::sm_ids::C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT;
    send(
        &mut world,
        TCID,
        cop::DLG_ANSWER,
        dlg_answer_body(i32::from(dialog), 1, 0),
    );

    assert!(!is_dead(&world, CORPSE), "back up");
    let v = pvit(&world, CORPSE);
    let cp = pcp(&world, CORPSE);
    let share = |cur: f64, max: i32| (cur * 100.0 / f64::from(max)).round().to_i32();
    assert_eq!(
        (
            share(v.cur_hp, v.max_hp),
            share(v.cur_mp, v.max_mp),
            share(cp.cur_cp, cp.max_cp)
        ),
        (50, 30, 20),
        "the skill's HP, MP and CP, not the config defaults"
    );
    let p = world.player(CORPSE);
    assert_eq!(
        p.exp,
        level_floor(&world, CORPSE)
            + BASE_EXP
            + (10_000.0 * request.restore_percent / 100.0)
                .round()
                .to_i64(),
        "the proposal's share of the 10 000 lost XP is given back"
    );
    assert_eq!(p.lost_exp_on_death, 0, "and the debt is cleared");
    assert_eq!(p.revive_request, None, "and the proposal is used up");
}

#[test]
fn restored_exp_relevels_and_works_off_karma() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.experience = data::ExperienceData::load_from(DIST).into();
    let _c = ingame_caster(&mut world, TCID, CORPSE, 40, 0);
    let lvl40 = world.data.experience.exp_for_level(40);
    let lost = world.data.experience.exp_for_level(41) - lvl40;
    {
        let p = &mut *world.player_mut(CORPSE);
        p.level = 39;
        p.exp = lvl40 - 1;
        p.lost_exp_on_death = lost;
        p.reputation = -100;
    }
    world.vitals_mut(CORPSE).dead = true;

    do_revive_with(&mut world, CORPSE, 50, 30, 0, 100.0);

    let p = world.player(CORPSE);
    assert_eq!(p.exp, lvl40 - 1 + lost);
    assert_eq!(p.level, 40, "the level comes back with the exp");
    assert!(p.reputation > -100, "karma worked off: {}", p.reputation);
}

fn corpse_asked_to_rise() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, rxs) = with_two_casters(cast_test_world().0, REVIVER, CORPSE, 40);
    kill(&mut world, CORPSE, 10_000);
    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1016, 0);
    (world, rxs)
}

#[test]
fn declining_leaves_the_corpse_dead() {
    let (mut world, _rxs) = corpse_asked_to_rise();

    assert!(
        handle_revive_answer(&mut world, CORPSE, false),
        "the reply was claimed by the revive flow"
    );
    assert!(is_dead(&world, CORPSE), "still dead");
    assert!(
        world.player(CORPSE).revive_request.is_none(),
        "and the proposal is consumed, so a new one can be made"
    );
}

#[test]
fn an_unrelated_answer_is_not_claimed() {
    let (mut world, _db, _l) = cast_test_world();
    let _r = ingame_caster(&mut world, CID, REVIVER, 0, 0);
    assert!(
        !handle_revive_answer(&mut world, REVIVER, true),
        "no proposal, not ours"
    );
}

#[test]
fn accepting_after_already_respawning_does_nothing() {
    let (mut world, _rxs) = corpse_asked_to_rise();

    world
        .objects
        .get_component_mut::<Vitals>(&CORPSE)
        .unwrap()
        .dead = false;
    let exp_before = world.player(CORPSE).exp;

    assert!(handle_revive_answer(&mut world, CORPSE, true), "claimed");
    assert_eq!(
        world.player(CORPSE).exp,
        exp_before,
        "no second helping of XP"
    );
}

const SIEGE_POS: (i32, i32, i32) = (-17964, 110_730, -1000);
const SIEGE_CASTLE: i32 = 1;

fn battlefield() -> (World, UnboundedReceiver<bytes::Bytes>) {
    use data::model::siege::{Siege, SiegeClanType};
    let (mut world, _db, _l) = cast_test_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST).into();
    let (x, y, z) = SIEGE_POS;
    let rx = ingame_caster(&mut world, CID, REVIVER, x, y);
    let _c = ingame_caster(&mut world, TCID, CORPSE, x, y);
    for oid in [REVIVER, CORPSE] {
        world.position_mut(oid).z = z;
    }
    assert_eq!(
        world.data.zone_data.siege_castle_at(x, y, z),
        Some(SIEGE_CASTLE),
        "the fixture really stands on a battlefield"
    );
    let mut siege = Siege::new(SIEGE_CASTLE);
    siege.in_progress = true;
    siege.add_clan(500, SiegeClanType::Owner);
    siege.add_clan(700, SiegeClanType::Attacker);
    siege.control_tower_count = 2;
    world.sieges.insert(SIEGE_CASTLE, siege);
    kill(&mut world, CORPSE, 10_000);
    (world, rx)
}

fn proposed(world: &World) -> bool {
    world.player(CORPSE).revive_request.is_some()
}

#[test]
fn a_normal_resurrection_is_refused_during_a_siege() {
    use network::server_packets::sm_ids;

    for (corpse, clan) in [
        ("clanless", 0),
        ("the owner's", 500),
        ("an attacker's", 700),
    ] {
        let (mut world, mut rx) = battlefield();
        world.player_mut(CORPSE).clan_id = clan;
        drain(&mut rx);
        revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1016, 0);
        assert!(
            !proposed(&world),
            "no dialog was put in front of the corpse: {corpse}"
        );
        assert!(
            has_sm(
                &drain(&mut rx),
                sm_ids::IT_IS_NOT_POSSIBLE_TO_RESURRECT_IN_BATTLEGROUNDS_WHERE_A_SIEGE_WAR_IS_TAKING_PLACE
            ),
            "{corpse}"
        );
    }
}

#[test]
fn the_battleground_scroll_and_mass_resurrection_still_work() {
    let (mut world, _rx) = battlefield();
    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 2393, 0);
    assert!(proposed(&world), "the battleground scroll is the exception");

    let (mut world, _rx) = battlefield();
    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1254, 400);
    assert!(
        proposed(&world),
        "an area resurrection is not aimed through PcBody"
    );
}

#[test]
fn a_resurrection_outside_a_running_siege_is_untouched() {
    let (mut world, _rx) = battlefield();
    world.sieges.get_mut(&SIEGE_CASTLE).unwrap().in_progress = false;
    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1016, 0);
    assert!(proposed(&world), "a pending siege blocks nothing");

    let (mut world, _rx) = battlefield();
    {
        let p = world.position_mut(CORPSE);
        p.x = 0;
        p.y = 0;
        p.z = 0;
    }
    revive_request(&mut world, REVIVER, CORPSE, 40, 70, 70, 0, 1016, 0);
    assert!(proposed(&world), "the block is the *zone*, not the siege");
}

fn auto_resurrect(id: i32, abnormal_time: i32, slot: &str, instance_ids: Vec<i32>) -> Skill {
    Skill {
        id,
        level: 1,
        target_type: TargetType::Self_,
        abnormal_time,
        abnormal_type: slot.into(),
        effects: vec![SkillEffect::ResurrectionSpecial {
            power: 100,
            hp_percent: 0,
            mp_percent: 0,
            cp_percent: 0,
            instance_ids,
        }],
        ..Default::default()
    }
}

fn salvation_skill() -> Skill {
    auto_resurrect(1410, 1200, "SALVATION", Vec::new())
}

fn burning_blood_skill() -> Skill {
    auto_resurrect(15401, 2400, "RESURRECTION_SPECIAL", vec![205, 206, 207])
}

fn die_under_burning_blood(template: Option<i32>) -> bool {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CORPSE, 0, 0);
    if let Some(template) = template {
        let instance = world.instances.create(template);
        world.objects.add_components(
            &CORPSE,
            data::model::components::space::InstanceId(instance),
        );
    }
    self_buff_the_corpse(&mut world, &burning_blood_skill());
    kill(&mut world, CORPSE, 10_000);
    effects::handle_buff_expire(&mut world, CORPSE, 15401);
    proposed(&world)
}

#[test]
fn an_instance_listed_auto_resurrect_fires_only_in_those_instances() {
    assert!(
        die_under_burning_blood(Some(206)),
        "inside a listed instance template it proposes"
    );
    assert!(
        !die_under_burning_blood(Some(208)),
        "another instance template is refused"
    );
    assert!(
        !die_under_burning_blood(None),
        "`instance == null` — the overworld — is refused"
    );
}

fn self_buff_the_corpse(world: &mut World, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_skill_effects(world, CORPSE, CORPSE, skill);
}

/// `ResurrectionSpecial` does nothing while the buff is up: it proposes the
/// revive when death strips the buff (on exit, not on start).
#[test]
fn salvation_proposes_its_revive_when_death_strips_the_buff() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CORPSE, 0, 0);

    self_buff_the_corpse(&mut world, &salvation_skill());

    assert!(
        !proposed(&world),
        "while the buff is up it does nothing at all"
    );

    kill(&mut world, CORPSE, 10_000);
    effects::handle_buff_expire(&mut world, CORPSE, 1410);

    assert!(
        proposed(&world),
        "losing the buff is what proposes the revive"
    );
}

#[test]
fn salvation_does_not_fire_inside_an_olympiad_match() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CORPSE, 0, 0);

    self_buff_the_corpse(&mut world, &salvation_skill());

    start_olympiad_match(&mut world, CORPSE, CORPSE + 1);

    kill(&mut world, CORPSE, 10_000);
    effects::handle_buff_expire(&mut world, CORPSE, 1410);

    assert!(
        !proposed(&world),
        "no auto-resurrect inside an olympiad match"
    );
}

#[test]
fn salvation_spares_the_rest_of_the_buffs_through_death() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CORPSE, 0, 0);

    let haste = Skill {
        id: 9430,
        abnormal_time: 1200,
        abnormal_type: "HASTE".into(),
        effects: vec![SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat: Stat::RunSpeed,
                mode: model::stats::StatModifierType::Diff,
                amount: 30.0,
                ..Default::default()
            },
        )],
        ..Default::default()
    };
    for s in [salvation_skill(), haste] {
        self_buff_the_corpse(&mut world, &s);
    }

    let has = |world: &World, id: i32| has_buff(world, CORPSE, id);
    assert!(has(&world, 1410) && has(&world, 9430), "both are up");

    crate::game_loop::death::stop_effects_on_death_for_test(&mut world, CORPSE);

    assert!(!has(&world, 1410), "Salvation itself is consumed");
    assert!(
        has(&world, 9430),
        "but everything else survives — that is what the flag buys"
    );
}
