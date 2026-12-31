use super::*;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::skill_by_id;

use crate::game_loop::character::sit_stand;
use crate::game_loop::helpers::stat_mul;
use data::model::components::stats::PlayerVitals;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{OperateType, TargetType};
use data::model::stats::{Stat, StatModifierType};

const CASTER: i32 = 2001;
const CID: u32 = 1;

fn periodic_skill(id: i32, effects: Vec<SkillEffect>, toggle: bool) -> Skill {
    let (operate_type, target_type) = if toggle {
        (OperateType::Toggle, TargetType::None_)
    } else {
        (OperateType::Active, TargetType::Self_)
    };
    Skill {
        id,
        name: format!("P{id}"),
        operate_type,
        target_type,
        magic_type: 1,
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: format!("PERIODIC{id}"),
        effects,
        ..Default::default()
    }
}

/// One tick of `power` with `ticks = 5` moves `power` times 5 * 0.666 seconds.
fn one_tick_of(power: f64) -> f64 {
    power * 5.0 * 0.666
}

/// A periodic tick comes every `ticks * 666 ms`; 5 ticks are about 34 game
/// ticks.
const ONE_TICK: u64 = 40;

#[test]
fn heal_over_time_restores_hp_and_caps_at_full() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(periodic_skill(
        9500,
        vec![SkillEffect::HealOverTime {
            power: 10.0,
            ticks: 5,
        }],
        false,
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let max_hp = f64::from(world.vitals(CASTER).max_hp);
    world.vitals_mut(CASTER).cur_hp = 10.0;

    land_skill_on_target(&mut world, 9500, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    let after = hp(&world, CASTER);
    assert!(
        (after - 10.0 - one_tick_of(10.0)).abs() < 1e-6,
        "one tick's worth: 10 -> {after}"
    );

    advance_ticks(&mut world, ONE_TICK * 40);
    assert_eq!(hp(&world, CASTER), max_hp, "full, and never over");
}

#[test]
fn negative_heal_over_time_drains_but_never_kills() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(periodic_skill(
        9501,
        vec![SkillEffect::HealOverTime {
            power: -20.0,
            ticks: 5,
        }],
        true,
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let before = hp(&world, CASTER);
    land_skill_on_target(&mut world, 9501, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    let after = hp(&world, CASTER);
    assert!(after < before, "the upkeep drained HP: {before} -> {after}");

    advance_ticks(&mut world, ONE_TICK * 60);
    let floored = hp(&world, CASTER);
    assert!(floored >= 1.0, "an HP upkeep floors at 1, got {floored}");
    assert!(!world.vitals(CASTER).dead, "and never kills its owner");
}

fn mp_upkeep_toggle(id: i32, power: f64) -> Skill {
    let upkeep = SkillEffect::ManaDamOverTime { power, ticks: 5 };
    periodic_skill(id, vec![upkeep], true)
}

#[test]
fn mana_dam_over_time_drains_mp() {
    let (mut world, _db, _l) = cast_test_world();
    let toggle = mp_upkeep_toggle(9510, 3.0);
    world.data.skill_data.insert_for_test(toggle);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let before = mp_of(&world, CASTER);
    land_skill_on_target(&mut world, 9510, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    assert!(mp_of(&world, CASTER) < before, "MP upkeep drained");
}

#[test]
fn toggle_deactivates_when_mp_runs_out() {
    let (mut world, _db, _l) = cast_test_world();
    let toggle = mp_upkeep_toggle(9511, 50.0);
    world.data.skill_data.insert_for_test(toggle);
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    world
        .objects
        .get_component_mut::<Vitals>(&CASTER)
        .unwrap()
        .cur_mp = 1.0;
    land_skill_on_target(&mut world, 9511, CASTER);
    assert!(
        has_buff(&world, CASTER, 9511),
        "the toggle is on to begin with"
    );
    drain(&mut out);

    advance_ticks(&mut world, ONE_TICK);
    assert!(
        !has_buff(&world, CASTER, 9511),
        "the toggle switched itself off"
    );
    let pkts = drain(&mut out);
    assert!(
        pkts.iter().any(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP
        }),
        "and the player is told why"
    );
}

#[test]
fn non_toggle_mp_drain_does_not_self_cancel() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(periodic_skill(
        9512,
        vec![SkillEffect::ManaDamOverTime {
            power: 50.0,
            ticks: 5,
        }],
        false,
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    world.vitals_mut(CASTER).cur_mp = 1.0;
    land_skill_on_target(&mut world, 9512, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    assert!(has_buff(&world, CASTER, 9512), "a non-toggle keeps ticking");
    assert_eq!(mp_of(&world, CASTER), 0.0, "MP floors at 0");
}

#[test]
fn heal_effect_scales_received_healing() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(periodic_skill(
        9520,
        vec![SkillEffect::StatModifier(stat_modifier(
            Stat::HealEffect,
            StatModifierType::Per,
            -50.0,
        ))],
        false,
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let heal_once = |world: &mut World| {
        world.vitals_mut(CASTER).cur_hp = 1.0;
        world
            .objects
            .get_component_mut::<Vitals>(&CASTER)
            .unwrap()
            .max_hp = 100_000;
        let skill = skill_by_id(world, 1015, 1).expect("heal skill");
        effects::apply_skill_effects(world, CASTER, CASTER, &skill);
        hp(world, CASTER) - 1.0
    };

    let unmodified = heal_once(&mut world);
    assert!(unmodified > 0.0, "baseline heal landed: {unmodified}");

    land_skill_on_target(&mut world, 9520, CASTER);
    let mul = stat_mul(&world, CASTER, Stat::HealEffect);
    assert!((mul - 0.5).abs() < 1e-9, "-50 PER → x0.5, got {mul}");

    let modified = heal_once(&mut world);
    assert!(
        (modified - unmodified * 0.5).abs() < 1e-6,
        "half the heal, applied once: {unmodified} -> {modified}"
    );
}

#[test]
fn cp_effect_restores_and_drains() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(periodic_skill(
        9530,
        vec![SkillEffect::Cp {
            amount: 50.0,
            percent: false,
        }],
        false,
    ));
    world.data.skill_data.insert_for_test(periodic_skill(
        9531,
        vec![SkillEffect::Cp {
            amount: -20.0,
            percent: false,
        }],
        false,
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let max_cp = f64::from(world.comp::<PlayerVitals>(CASTER).max_cp);
    world.comp_mut::<PlayerVitals>(CASTER).cur_cp = 0.0;

    land_skill_on_target(&mut world, 9530, CASTER);
    let restored = world.comp::<PlayerVitals>(CASTER).cur_cp;
    assert_eq!(restored, 50.0, "the flat amount");

    land_skill_on_target(&mut world, 9531, CASTER);
    let drained = world.comp::<PlayerVitals>(CASTER).cur_cp;
    assert_eq!(drained, 30.0, "a negative amount takes CP away");

    for _ in 0..20 {
        land_skill_on_target(&mut world, 9530, CASTER);
    }
    let capped = world.comp::<PlayerVitals>(CASTER).cur_cp;
    assert_eq!(capped, max_cp, "full, and never over");
}

const RELAX: i32 = 9560;
const CHAMELEON: i32 = 9561;

fn seating_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    let relax = SkillEffect::Relax {
        power: 1.0,
        ticks: 3,
    };
    let chameleon = SkillEffect::ChameleonRest {
        power: 2.0,
        ticks: 5,
    };
    for (id, effect) in [(RELAX, relax), (CHAMELEON, chameleon)] {
        let toggle = periodic_skill(id, vec![effect], true);
        world.data.skill_data.insert_for_test(toggle);
    }
    (world, db, l)
}

/// Wound the caster, or every Relax test ends on the "HP is full" stop instead.
fn wound(world: &mut World, oid: i32) {
    let v = world.vitals_mut(oid);
    v.cur_hp = 10.0;
}

#[test]
fn relax_seats_its_caster_and_drains_mp() {
    let (mut world, _db, _l) = seating_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    wound(&mut world, CASTER);
    assert!(!sit_stand::is_sitting(&world, CASTER));

    land_skill_on_target(&mut world, RELAX, CASTER);
    assert!(sit_stand::is_sitting(&world, CASTER), "seated");

    let before = mp_of(&world, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    let after = mp_of(&world, CASTER);
    assert!(after < before, "MP upkeep is paid: {before} -> {after}");
    assert!(
        has_buff(&world, CASTER, RELAX),
        "and the toggle is still on"
    );
}

#[test]
fn relax_switches_off_when_mp_runs_out() {
    let (mut world, _db, _l) = seating_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    wound(&mut world, CASTER);
    land_skill_on_target(&mut world, RELAX, CASTER);
    world.vitals_mut(CASTER).cur_mp = 0.0;
    drain(&mut out);

    advance_ticks(&mut world, ONE_TICK);

    assert!(!has_buff(&world, CASTER, RELAX), "the toggle switched off");
    assert!(
        ids_after_opcode(&drain(&mut out), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP),
        "and said why"
    );
}

#[test]
fn relax_switches_off_at_full_hp_with_its_own_message() {
    let (mut world, _db, _l) = seating_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    wound(&mut world, CASTER);
    land_skill_on_target(&mut world, RELAX, CASTER);
    let max_hp = f64::from(world.vitals(CASTER).max_hp);
    world.vitals_mut(CASTER).cur_hp = max_hp;
    drain(&mut out);

    advance_ticks(&mut world, ONE_TICK);

    assert!(!has_buff(&world, CASTER, RELAX), "the toggle switched off");
    let sms = ids_after_opcode(&drain(&mut out), server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(
        sms.contains(
            &server_packets::sm_ids::THAT_SKILL_HAS_BEEN_DE_ACTIVATED_AS_HP_WAS_FULLY_RECOVERED
        ),
        "with the full-HP message, not the out-of-MP one"
    );
    assert!(
        !sms.contains(&server_packets::sm_ids::YOUR_SKILL_WAS_DEACTIVATED_DUE_TO_LACK_OF_MP),
        "and not both"
    );
}

const MANA_HOT: i32 = 9562;

#[test]
fn chameleon_rest_keeps_running_at_full_hp_where_relax_would_stop() {
    let (mut world, _db, _l) = seating_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    assert_eq!(
        hp(&world, CASTER),
        world
            .objects
            .get_component::<Vitals>(&CASTER)
            .map(|v| f64::from(v.max_hp))
            .unwrap(),
        "the caster starts at full HP"
    );

    land_skill_on_target(&mut world, CHAMELEON, CASTER);
    assert!(
        sit_stand::is_sitting(&world, CASTER),
        "it seats its caster, like Relax"
    );

    let before = mp_of(&world, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    assert!(
        has_buff(&world, CASTER, CHAMELEON),
        "full HP does not retire it — that stop belongs to Relax alone"
    );
    assert!(
        mp_of(&world, CASTER) < before,
        "and the upkeep is still being paid: {before} -> {}",
        mp_of(&world, CASTER)
    );
}

#[test]
fn standing_up_ends_relax_and_chameleon_rest_immediately() {
    for skill in [RELAX, CHAMELEON] {
        let (mut world, _db, _l) = seating_world();
        let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
        wound(&mut world, CASTER);
        land_skill_on_target(&mut world, skill, CASTER);
        assert!(has_buff(&world, CASTER, skill), "{skill}");

        sit_stand::handle_sit_down_finish(&mut world, CASTER);
        sit_stand::stand_up(&mut world, CASTER);
        assert!(!has_buff(&world, CASTER, skill), "{skill} without a tick");
    }
}

#[test]
fn mana_heal_over_time_restores_mp_and_stops_at_full() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.skill_data.insert_for_test(periodic_skill(
        MANA_HOT,
        vec![SkillEffect::ManaHealOverTime {
            power: 10.0,
            ticks: 5,
        }],
        false,
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let max_mp = world
        .objects
        .get_component::<Vitals>(&CASTER)
        .map(|v| f64::from(v.max_mp))
        .unwrap();
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&CASTER) {
        v.cur_mp = 1.0;
    }

    land_skill_on_target(&mut world, MANA_HOT, CASTER);
    advance_ticks(&mut world, ONE_TICK);
    let after_one = mp_of(&world, CASTER);
    assert!(
        (after_one - 1.0 - one_tick_of(10.0)).abs() < 1e-6,
        "one tick's worth of MP: 1 -> {after_one}"
    );

    for _ in 0..40 {
        advance_ticks(&mut world, ONE_TICK);
    }
    assert_eq!(mp_of(&world, CASTER), max_mp, "full, and never over");
}
