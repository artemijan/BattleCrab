use super::*;
use crate::game_loop::skills::abnormal::has_buff;

use data::model::components::skills::SkillBook;
use data::model::skill::effects::{DamageTrigger, SkillEffect};

const PLAYER: i32 = 8001;
const CID: u32 = 1;
pub(super) const MOB_ID: i32 = 48000;
const MOB_OID: i32 = NPC_OID;
const CARRIER: i32 = 9900;
const TRIGGERED: i32 = 9901;

pub(super) fn trigger_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    combat_world_of(10.0, [(MOB_ID, "Monster", 5, 5000.0)])
}

fn install(world: &mut World, effect: SkillEffect) {
    use data::model::skill::Skill;

    use data::model::skill::target::OperateType;
    use data::model::stats::{Stat, StatModifierType};
    let base = |id: i32, effects: Vec<SkillEffect>, abnormal_time: i32, op: OperateType| Skill {
        id,
        name: format!("T{id}"),
        operate_type: op,
        magic_level: 1,
        abnormal_time,
        abnormal_level: 1,
        abnormal_type: format!("TRIG{id}"),
        effects,
        ..Default::default()
    };
    world
        .data
        .skill_data
        .insert_for_test(base(CARRIER, vec![effect], 0, OperateType::Passive));
    world.data.skill_data.insert_for_test(base(
        TRIGGERED,
        vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Diff,
            10.0,
        ))],
        60,
        OperateType::Active,
    ));
}

fn a_trigger(chance: i32, is_critical: bool) -> SkillEffect {
    dealt(
        DamageTrigger {
            chance,
            ..damage_trigger(TRIGGERED)
        },
        is_critical,
    )
}

fn dealt(trigger: DamageTrigger, is_critical: bool) -> SkillEffect {
    SkillEffect::TriggerSkillByDamageDealt {
        trigger,
        is_critical,
        allow_normal_attack: true,
        allow_skill_attack: false,
        allow_reflect: false,
        allow_weapons: 0,
    }
}

fn triggered(world: &World, oid: i32) -> bool {
    has_buff(world, oid, TRIGGERED)
}

fn swing(world: &mut World, damage: i32, crit: bool) {
    combat::handle_attack_hit(world, PLAYER, MOB_OID, damage, false, crit, 0);
}

#[test]
fn a_hit_fires_the_trigger_unless_a_gate_stops_it() {
    for (label, carrier, min_damage, damage, target, fires) in [
        ("a plain hit", true, 0, 50, MOB_OID, true),
        ("no carrier", false, 0, 50, MOB_OID, false),
        ("99 of minDamage 100", true, 100, 99, MOB_OID, false),
        ("100 of minDamage 100", true, 100, 100, MOB_OID, true),
        ("a self-hit", true, 0, 50, PLAYER, false),
    ] {
        let (mut world, _db, _l) = armed(dealt(
            DamageTrigger {
                min_damage,
                ..damage_trigger(TRIGGERED)
            },
            false,
        ));
        if !carrier {
            world.comp_mut::<SkillBook>(PLAYER).0.remove(&CARRIER);
        }
        assert!(!triggered(&world, PLAYER), "{label}: nothing up before");
        combat::handle_attack_hit(&mut world, PLAYER, target, damage, false, false, 0);
        assert_eq!(triggered(&world, PLAYER), fires, "{label}");
    }
}

#[test]
fn is_critical_matches_the_hit_exactly() {
    for is_critical in [false, true] {
        let (mut world, _db, _l) = armed(a_trigger(100, is_critical));
        swing(&mut world, 50, !is_critical);
        assert!(
            !triggered(&world, PLAYER),
            "isCritical={is_critical} must not fire on the other kind of hit"
        );
        swing(&mut world, 50, is_critical);
        assert!(triggered(&world, PLAYER), "but does on its own");
    }
}

#[test]
fn a_zero_chance_trigger_never_fires() {
    let (mut world, _db, _l) = armed(a_trigger(0, false));

    // 1-damage hits: the dummy has 100 HP, and a corpse fires nothing.
    world.force_rolls([0; 16]);
    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "chance 0 never fires");

    install(&mut world, a_trigger(1, false));
    world.clear_forced_rolls();
    world.force_rolls([0; 16]);
    swing(&mut world, 1, false);
    assert!(
        triggered(&world, PLAYER),
        "the same roll wins a chance of 1"
    );
}

#[test]
fn an_already_active_trigger_is_not_recast() {
    let (mut world, _db, _l) = armed(a_trigger(100, false));
    let expiry = |world: &World| {
        world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .and_then(|b| b.0.iter().find(|e| e.skill_id == TRIGGERED))
            .map(|e| e.expires_at_tick)
    };

    swing(&mut world, 1, false);
    let first = expiry(&world);
    assert_eq!(first, Some(world.tick + 600), "the buff landed for 60 s");
    for _ in 0..5 {
        advance_ticks(&mut world, 20);
        swing(&mut world, 1, false);
    }
    assert_eq!(expiry(&world), first, "the hits did not renew it");

    advance_ticks(&mut world, 500);
    assert_eq!(expiry(&world), None, "it ran out on time");
    swing(&mut world, 1, false);
    assert_eq!(
        expiry(&world),
        Some(world.tick + 600),
        "once it is gone, a hit fires it again"
    );
}

fn pump(world: &mut World, id: i32, level: i32, edit: impl FnOnce(&mut data::model::skill::Skill)) {
    use data::model::skill::Skill;

    use data::model::stats::StatModifierType;
    let mut s = Skill {
        id,
        level,
        name: format!("T{id}"),
        magic_level: 1,
        abnormal_time: 60,
        abnormal_level: level,
        abnormal_type: format!("TRIG{id}"),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Diff,
            10.0,
        ))],
        ..Default::default()
    };
    edit(&mut s);
    world.data.skill_data.insert_for_test(s);
}

fn armed(effect: SkillEffect) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = trigger_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB_OID, MOB_ID, "Monster", 5, 40, 0, 0);
    install(&mut world, effect);
    world.comp_mut::<SkillBook>(PLAYER).0.insert(CARRIER, 1);
    (world, db, l)
}

fn land_hit(world: &mut World, hit: combat::DamageHit) {
    combat::apply_physical_damage(world, PLAYER, MOB_OID, 1.0, hit);
}

#[test]
fn allow_flags_split_swings_from_skill_hits() {
    let (mut world, _db, _l) = armed(a_trigger(100, false));
    land_hit(&mut world, combat::DamageHit::SKILL);
    assert!(
        !triggered(&world, PLAYER),
        "default: a skill hit is ignored"
    );

    let skill_only = SkillEffect::TriggerSkillByDamageDealt {
        trigger: damage_trigger(TRIGGERED),
        is_critical: false,
        allow_normal_attack: false,
        allow_skill_attack: true,
        allow_reflect: false,
        allow_weapons: 0,
    };
    let (mut world, _db, _l) = armed(skill_only);
    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "skill-only: a swing is ignored");
    land_hit(&mut world, combat::DamageHit::SKILL);
    assert!(triggered(&world, PLAYER), "skill-only: a skill hit fires");
}

#[test]
fn reflect_and_dot_hits_are_gated() {
    let reflect = combat::DamageHit {
        reflect: true,
        ..Default::default()
    };
    let (mut world, _db, _l) = armed(a_trigger(100, false));
    land_hit(&mut world, reflect);
    assert!(!triggered(&world, PLAYER), "reflect is off by default");
    land_hit(
        &mut world,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert!(!triggered(&world, PLAYER), "a DoT tick never fires");

    let allow = SkillEffect::TriggerSkillByDamageDealt {
        trigger: damage_trigger(TRIGGERED),
        is_critical: false,
        allow_normal_attack: true,
        allow_skill_attack: false,
        allow_reflect: true,
        allow_weapons: 0,
    };
    let (mut world, _db, _l) = armed(allow);
    land_hit(&mut world, reflect);
    assert!(
        triggered(&world, PLAYER),
        "allowReflect admits reflected damage"
    );
}

#[test]
fn attacker_level_and_type_gate_the_attacker() {
    let (mut world, _db, _l) = armed(dealt(
        DamageTrigger {
            min_attacker_level: 99,
            ..damage_trigger(TRIGGERED)
        },
        false,
    ));
    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "below minAttackerLevel");

    let (mut world, _db, _l) = armed(dealt(
        DamageTrigger {
            attacker_type: data::model::skill::effects::AttackerType::Attackable,
            ..damage_trigger(TRIGGERED)
        },
        false,
    ));
    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "a player is no Attackable");

    let (mut world, _db, _l) = armed(dealt(
        DamageTrigger {
            attacker_type: data::model::skill::effects::AttackerType::Playable,
            ..damage_trigger(TRIGGERED)
        },
        false,
    ));
    swing(&mut world, 1, false);
    assert!(triggered(&world, PLAYER), "but is a Playable");
}

#[test]
fn target_type_target_lands_on_the_creature_hit() {
    let (mut world, _db, _l) = armed(dealt(
        DamageTrigger {
            target_type: TargetType::Target,
            ..damage_trigger(TRIGGERED)
        },
        false,
    ));
    swing(&mut world, 1, false);
    assert!(has_buff(&world, MOB_OID, TRIGGERED), "on the mob");
    assert!(!triggered(&world, PLAYER), "not on the attacker");
}

#[test]
fn a_triggered_reuse_locks_the_skill_without_a_timestamp() {
    let (mut world, _db, _l) = armed(a_trigger(100, false));
    pump(&mut world, TRIGGERED, 1, |s| s.reuse_delay = 10_000);

    swing(&mut world, 1, false);
    assert!(triggered(&world, PLAYER), "first fire lands");
    let has_timestamp = world
        .objects
        .get_component::<data::model::components::skills::Reuses>(&PLAYER)
        .is_some_and(|r| r.0.contains_key(&TRIGGERED));
    assert!(!has_timestamp, "disableSkill writes no reuse timestamp");

    crate::game_loop::skills::effects::expire_buffs_where(&mut world, PLAYER, |_, b| {
        b.skill_id == TRIGGERED
    });
    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "still disabled");

    world.tick += data::model::ticks::ms_to_ticks(10_000) + 1;
    swing(&mut world, 1, false);
    assert!(triggered(&world, PLAYER), "fires again once the lock lifts");
}

#[test]
fn trigger_skills_climb_a_ladder() {
    const RUNG2: i32 = 9902;
    let (mut world, _db, _l) = armed(dealt(
        DamageTrigger {
            trigger_skills: vec![(TRIGGERED, 1), (RUNG2, 1)],
            ..damage_trigger(0)
        },
        false,
    ));
    pump(&mut world, RUNG2, 1, |_| {});

    swing(&mut world, 1, false);
    assert!(triggered(&world, PLAYER), "first rung");
    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "first rung removed…");
    assert!(has_buff(&world, PLAYER, RUNG2), "…for the second");
    swing(&mut world, 1, false);
    assert!(has_buff(&world, PLAYER, RUNG2), "the top rung stays");
    assert!(
        !triggered(&world, PLAYER),
        "and nothing restarts the ladder"
    );
}

#[test]
fn skill_level_scale_to_steps_up_to_the_cap() {
    let (mut world, _db, _l) = armed(dealt(
        DamageTrigger {
            skill_level_scale_to: 3,
            ..damage_trigger(TRIGGERED)
        },
        false,
    ));
    for level in 1..=3 {
        pump(&mut world, TRIGGERED, level, |_| {});
    }
    let level = |world: &World| {
        crate::game_loop::skills::effects::maybe_buff_level(world, PLAYER, TRIGGERED)
    };
    let mut seen = Vec::new();
    for _ in 0..4 {
        swing(&mut world, 1, false);
        seen.push(level(&world));
    }
    assert_eq!(seen, vec![Some(1), Some(2), Some(3), Some(3)]);
}

#[test]
fn a_passive_carrier_off_its_conditions_does_not_fire() {
    let (mut world, _db, _l) = armed(a_trigger(100, false));
    let mut carrier = world.data.skill_data.get(CARRIER, 1).cloned().unwrap();
    carrier.passive_conditions = vec![data::model::skill::condition::SkillCondition::EquipWeapon {
        mask: data::item_data::kinds::WeaponType::Dagger.mask_bit(),
    }];
    world.data.skill_data.insert_for_test(carrier);

    swing(&mut world, 1, false);
    assert!(!triggered(&world, PLAYER), "no dagger, no listener");
}

#[test]
fn a_received_trigger_picks_its_caster_by_the_fired_skills_target_type() {
    use data::model::components::skills::DisabledSkills;
    let locked = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<DisabledSkills>(&oid)
            .is_some_and(|d| d.0.contains_key(&TRIGGERED))
    };
    for (fired_type, caster) in [(TargetType::Self_, PLAYER), (TargetType::Target, MOB_OID)] {
        let (mut world, _db, _l) = armed(SkillEffect::TriggerSkillByDamageReceived {
            trigger: damage_trigger(TRIGGERED),
            hp_percent: 100,
        });
        pump(&mut world, TRIGGERED, 1, |s| {
            s.reuse_delay = 10_000;
            s.target_type = fired_type;
        });
        combat::apply_attack_damage(&mut world, MOB_OID, PLAYER, 1.0, false, false, None, 0);
        assert!(
            triggered(&world, PLAYER),
            "{fired_type:?}: lands on the bearer"
        );
        assert!(locked(&world, caster), "{fired_type:?}: cast by {caster}");
    }
}

#[test]
fn an_hp_blocked_mob_still_hears_the_hit() {
    let (mut world, _db, _l) = armed(a_trigger(100, false));
    let mut shield = data::model::skill::active_buff::ActiveBuff::passive_pump(9999, 1, Vec::new());
    shield.effect_flags = data::model::skill::effect_flag::HP_BLOCK;
    world
        .comp_mut::<data::model::components::skills::Buffs>(MOB_OID)
        .0
        .push(shield);
    let hp_before = nvit(&world, MOB_OID).cur_hp;

    swing(&mut world, 1, false);
    assert_eq!(nvit(&world, MOB_OID).cur_hp, hp_before, "no HP taken");
    assert!(triggered(&world, PLAYER), "the damage event still fired");
    let hate = world
        .objects
        .get_component::<AggroList>(&MOB_OID)
        .and_then(|a| a.0.get(&PLAYER).map(|i| i.hate))
        .unwrap_or(0.0);
    assert!(hate > 0.0, "and the hit still drew hate: {hate}");
}

#[test]
fn a_received_trigger_reads_the_hp_percent_as_an_int() {
    for (share, fires) in [(0.509, true), (0.515, false)] {
        let (mut world, _db, _l) = armed(SkillEffect::TriggerSkillByDamageReceived {
            trigger: damage_trigger(TRIGGERED),
            hp_percent: 50,
        });
        pump(&mut world, TRIGGERED, 1, |s| {
            s.target_type = TargetType::Self_;
        });
        let v = world.vitals_mut(PLAYER);
        v.cur_hp = f64::from(v.max_hp) * share;
        combat::apply_attack_damage(&mut world, MOB_OID, PLAYER, 1.0, false, false, None, 0);
        assert_eq!(triggered(&world, PLAYER), fires, "at {share}");
    }
}
