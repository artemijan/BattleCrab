use super::*;

use data::model::components::space::Movement;
use data::model::components::stats::{PlayerVitals, Speeds, StatModifiers};
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::stats::{MoveType, Stat, StatModifierType};

use crate::game_loop::stats::regen::{move_type_of, movement_regen_multiplier, run_regen_tick};

const PLAYER: i32 = 4101;
const CID: u32 = 1;
const DIST: &str = data::DIST_GAME;

/// The synthetic test templates have zero `baseHpRegen`, so regen assertions
/// would pass vacuously without the real ones.
fn regen_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    world.data.player_templates = dist::player_templates_owned();
    world.data.stat_bonus = data::stat_bonus::StatBonus::load_from(DIST).into();
    (world, db, l)
}

fn wound(world: &mut World, oid: i32) {
    let v = world.vitals_mut(oid);
    v.cur_hp = 1.0;
    v.cur_mp = 1.0;
    world.comp_mut::<PlayerVitals>(oid).cur_cp = 0.0;
}

fn set_moving(world: &mut World, oid: i32, moving: bool, running: bool) {
    if moving {
        set_walking(world, oid, 0, 10_000, 1_000_000);
    } else {
        world.objects.remove_component::<Movement>(&oid);
    }
    world.comp_mut::<Speeds>(oid).running = running;
}

fn standing_player() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = with_caster(regen_world().0, PLAYER);
    set_moving(&mut world, PLAYER, false, false);
    (world, rx)
}

fn gain_per_tick(world: &mut World, pool: fn(&World, i32) -> f64) -> f64 {
    wound(world, PLAYER);
    let before = pool(world, PLAYER);
    run_regen_tick(world);
    pool(world, PLAYER) - before
}

fn cp_of(world: &World, oid: i32) -> f64 {
    pcp(world, oid).cur_cp
}

#[test]
fn move_type_follows_movement_and_run_flag() {
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    set_moving(&mut world, PLAYER, false, true);
    assert_eq!(
        move_type_of(&world, PLAYER),
        MoveType::Standing,
        "not moving → Standing, run flag irrelevant"
    );

    set_moving(&mut world, PLAYER, true, true);
    assert_eq!(move_type_of(&world, PLAYER), MoveType::Running);

    set_moving(&mut world, PLAYER, true, false);
    assert_eq!(move_type_of(&world, PLAYER), MoveType::Walking);
}

/// Walking gets no regen multiplier at all, so it regenerates slower than
/// standing still. This is intended.
#[test]
fn regen_rate_tracks_the_move_type() {
    assert_eq!(movement_regen_multiplier(MoveType::Walking), 1.0);
    let (mut world, _db, _l) = regen_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    set_moving(&mut world, PLAYER, true, false);
    let walking = gain_per_tick(&mut world, hp);
    assert!(walking > 0.0);

    for (label, moving, running, sitting, ratio) in [
        ("standing", false, false, false, 1.1),
        ("running", true, true, false, 0.7),
        ("sitting", false, false, true, 1.5),
    ] {
        set_moving(&mut world, PLAYER, moving, running);
        world.player_mut(PLAYER).sitting = sitting;
        let got = gain_per_tick(&mut world, hp) / walking;
        assert!((got - ratio).abs() < 1e-6, "{label}: {got} of walking");
    }
}

/// Regen is `mul * base + add + moveTypeValue`: a percent modifier multiplies
/// the base, not the flat bonus beside it.
#[test]
fn regen_stat_modifiers_reach_the_regen_tick() {
    let pools: [(Stat, fn(&World, i32) -> f64); 3] = [
        (Stat::RegenerateHpRate, hp),
        (Stat::RegenerateMpRate, mp_of),
        (Stat::RegenerateCpRate, cp_of),
    ];
    for (stat, pool) in pools {
        let (mut world, _rx) = standing_player();

        let bare = gain_per_tick(&mut world, pool);
        assert!(bare > 0.0, "{stat:?} regenerates");
        for (add, mul) in [(5.0, 1.0), (0.0, 2.0), (5.0, 2.0)] {
            set_add_modifier(&mut world, PLAYER, stat, add);
            set_mul_modifier(&mut world, PLAYER, stat, mul);
            let buffed = gain_per_tick(&mut world, pool);
            assert!(
                (buffed - (bare * mul + add)).abs() < 1e-6,
                "{stat:?} x{mul} +{add}: {bare} -> {buffed}"
            );
        }
    }
}

#[test]
fn move_type_effects_route_to_their_own_map() {
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    let mut mods = StatModifiers::default();
    model::stat_finalize::apply_modifier(
        &mut mods,
        &StatModifierEffect {
            qualifier: Some(model::stats::StatQualifier::MoveType(MoveType::Running)),
            ..stat_modifier(Stat::RegenerateHpRate, StatModifierType::Diff, 1.9)
        },
    );
    assert!(
        mods.add.is_empty(),
        "not folded into the unconditional add map"
    );
    assert_eq!(
        mods.move_type_value(Stat::RegenerateHpRate, MoveType::Running),
        1.9
    );
    assert_eq!(
        mods.move_type_value(Stat::RegenerateHpRate, MoveType::Standing),
        0.0,
        "and only in its own state"
    );
}

#[test]
fn stat_by_move_type_applies_only_in_its_own_state() {
    let (mut world, _db, _l) = regen_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    set_moving(&mut world, PLAYER, true, true);
    let running_bare = gain_per_tick(&mut world, hp);
    set_moving(&mut world, PLAYER, false, false);
    let standing_bare = gain_per_tick(&mut world, hp);

    world
        .comp_mut::<StatModifiers>(PLAYER)
        .by_move_type
        .insert((Stat::RegenerateHpRate, MoveType::Running), 50.0);

    set_moving(&mut world, PLAYER, true, true);
    let running_buffed = gain_per_tick(&mut world, hp);
    set_moving(&mut world, PLAYER, false, false);
    let standing_buffed = gain_per_tick(&mut world, hp);

    assert!(
        (running_buffed - running_bare - 50.0).abs() < 1e-6,
        "the RUNNING bonus applies while running"
    );
    assert!(
        (standing_buffed - standing_bare).abs() < 1e-6,
        "and not at all while standing"
    );
}

#[test]
fn a_learned_passive_folds_into_the_map_of_its_kind() {
    const SKILL: i32 = 9760;
    const STAT: Stat = Stat::RegenerateHpRate;
    use OperateType::{Active, Passive};
    use StatModifierType::{Diff, Per};
    let running = Some(model::stats::StatQualifier::MoveType(MoveType::Running));
    // (what, operate type, mode, qualifier, (add, mul, while running))
    let rows = [
        ("PER", Passive, Per, None, (None, Some(1.5), 0.0)),
        ("DIFF", Passive, Diff, None, (Some(50.0), None, 0.0)),
        ("RUNNING", Passive, Diff, running, (None, None, 50.0)),
        ("not a passive", Active, Diff, None, (None, None, 0.0)),
    ];
    let (mut world, ..) = test_world();
    for (what, operate_type, mode, qualifier, want) in rows {
        world.data.skill_data.insert_for_test(Skill {
            id: SKILL,
            level: 1,
            operate_type,
            effects: vec![SkillEffect::StatModifier(StatModifierEffect {
                qualifier,
                ..stat_modifier(STAT, mode, 50.0)
            })],
            ..Default::default()
        });
        let mut chr = dummy_char(4202, "Learned");
        chr.skills = vec![(SKILL, 1, 0)];
        let mods = Player::from_char(&world.data, &chr).stat_modifiers;
        let folded = (
            mods.add.get(&STAT).copied(),
            mods.mul.get(&STAT).copied(),
            mods.move_type_value(STAT, MoveType::Running),
        );
        assert_eq!(folded, want, "{what}");
    }
}

#[test]
fn the_config_regen_multipliers_scale_player_regen() {
    let (mut world, _rx) = standing_player();

    let base_hp = gain_per_tick(&mut world, hp);
    let base_mana = gain_per_tick(&mut world, mp_of);
    assert!(base_hp > 0.0 && base_mana > 0.0, "sanity: regen happens");

    world.cfg.npc.hp_regen_multiplier = 3.0;
    world.cfg.npc.mp_regen_multiplier = 0.5;

    let scaled_hp = gain_per_tick(&mut world, hp);
    let scaled_mana = gain_per_tick(&mut world, mp_of);
    assert!(
        (scaled_hp - base_hp * 3.0).abs() < 1e-6,
        "HP regen scales by HpRegenMultiplier ({base_hp} → {scaled_hp})"
    );
    assert!(
        (scaled_mana - base_mana * 0.5).abs() < 1e-6,
        "MP regen scales by MpRegenMultiplier ({base_mana} → {scaled_mana})"
    );
}
