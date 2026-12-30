//! `ResetInstanceEntry`, `VitalityPointUp` and `VitalityExpRate`, from the
//! Essence branch, and `RecoverVitalityInPeaceZone`.

use super::*;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Stat;

const PLAYER: i32 = 3001;
const CID: u32 = 1;

/// `ResetInstanceEntry` deletes the re-entry penalty of each listed instance
/// (`deleteInstanceTime`), in memory and in the database, and leaves the
/// others alone. It says `"<name> entry has been reset."` per id, the name
/// from `InstanceNames.xml` and `null` for an id it lacks.
#[test]
fn reset_instance_entry_lifts_and_names_each_listed_penalty() {
    const HALL_OF_THE_ABYSS: i32 = 57;
    const UNLISTED: i32 = 99;
    let (mut world, mut db, _l) = combat_test_world();
    world.data.instance_templates =
        data::instance_data::InstanceData::load_from(data::DIST_GAME).into();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    for id in [HALL_OF_THE_ABYSS, UNLISTED] {
        world.instances.set_reenter_penalty(PLAYER, id, i64::MAX);
    }
    drain(&mut rx);
    let _ = drain_db(&mut db);
    let pass = Skill {
        id: 9792,
        effects: vec![SkillEffect::ResetInstanceEntry {
            instance_ids: vec![HALL_OF_THE_ABYSS, 99_999],
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &pass);

    let mut penalty = |id| world.instances.instance_time(PLAYER, id, 0).0;
    assert_eq!(penalty(HALL_OF_THE_ABYSS), None);
    assert_eq!(penalty(UNLISTED), Some(i64::MAX), "not on the pass");
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteInstanceTime {
            char_id: PLAYER,
            instance_id: HALL_OF_THE_ABYSS
        }
    )));
    let lines: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert_eq!(
        lines,
        [
            "Kamaloka (Hall of the Abyss) entry has been reset.",
            "null entry has been reset."
        ]
    );
}

/// The potion adds its points without the gain rate.
#[test]
fn vitality_point_up_fills_the_pool_without_rates() {
    let (mut world, ..) = combat_test_world();
    world.cfg.character.enable_vitality = true;
    world.cfg.rates.rate_vitality_gain = 5.0;
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let points = |w: &World| w.player(PLAYER).vitality_points;
    world.player_mut(PLAYER).vitality_points = 1000;
    let skill = Skill {
        id: 9793,
        effects: vec![SkillEffect::VitalityPointUp { value: 500 }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(points(&world), 1500);
}

/// F29: a `VITALITY_EXP_RATE` buff scales the configured multiplier rather
/// than replacing it.
#[test]
fn vitality_exp_rate_scales_the_configured_multiplier() {
    let (mut world, ..) = combat_test_world();
    world.cfg.rates.rate_vitality_exp_multiplier = 2.0;
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.player_mut(PLAYER).vitality_points = 1000;
    let bonus = |w: &World| crate::game_loop::character::vitality::vitality_exp_bonus(w, PLAYER);
    assert_eq!(bonus(&world), 2.0);
    set_mul_modifier(&mut world, PLAYER, Stat::VitalityExpRate, 1.3);
    assert!((bonus(&world) - 2.6).abs() < 1e-9);
    // No points, no bonus, buff or not.
    world.player_mut(PLAYER).vitality_points = 0;
    assert_eq!(bonus(&world), 1.0);
}

/// `RecoverVitalityInPeaceZone`'s `amount × 100` lands when the buff runs its
/// course (J, fixed: Java's lookup in `onExit` always misses); a dispelled
/// carrier pays nothing.
#[test]
fn the_vitality_bonus_is_paid_only_when_the_buff_runs_out() {
    const BUFF: i32 = 9871;
    for (label, end, paid) in [
        ("dispelled", effects::FinishType::Removed, 0),
        ("run out", effects::FinishType::Normal, 500),
    ] {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        let buff = Skill {
            id: BUFF,
            is_continuous: true,
            abnormal_time: 600,
            abnormal_type: "VITALITY_BUFF".into(),
            effects: vec![SkillEffect::RecoverVitalityInPeaceZone {
                amount: 5.0,
                ticks: 0,
            }],
            ..Default::default()
        };
        world.data.skill_data.insert_for_test(buff.clone());
        assert!(
            effects::apply_continuous_effects(&mut world, PLAYER, PLAYER, &buff, None),
            "{label}"
        );
        world.player_mut(PLAYER).vitality_points = 0;

        effects::handle_buff_finish(&mut world, PLAYER, BUFF, end);

        assert_eq!(vitality_of(&world, PLAYER), paid, "{label}");
    }
}
