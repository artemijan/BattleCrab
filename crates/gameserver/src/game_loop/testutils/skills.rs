//! Made-up skills, learning and landing them.

use super::*;
use data::model::skill::NextAction;

/// The buffs on `oid`, in the order they are held — passive stat-pump markers
/// included. None when the object has no `Buffs` component.
pub(crate) fn buffs_on(
    world: &World,
    oid: i32,
) -> impl Iterator<Item = &model::skill::active_buff::ActiveBuff> {
    world.comp_opt::<Buffs>(oid).into_iter().flat_map(|b| &b.0)
}

/// The ids of every buff on `oid`, the passives too.
pub(crate) fn all_buff_ids(world: &World, oid: i32) -> Vec<i32> {
    buffs_on(world, oid).map(|b| b.skill_id).collect()
}

/// Whether `skill_id`'s passive stat pump is up on `oid`.
pub(crate) fn pumped(world: &World, oid: i32, skill_id: i32) -> bool {
    buffs_on(world, oid).any(|b| b.passive && b.skill_id == skill_id)
}

/// [`all_buff_ids`] without the passives — what a player would call "my buffs".
pub(crate) fn live_buffs(world: &World, oid: i32) -> Vec<i32> {
    buffs_on(world, oid)
        .filter(|b| !b.passive)
        .map(|b| b.skill_id)
        .collect()
}

/// Component peek helpers for assertions (stage-2 shape).
/// A damage trigger with Java's constructor defaults, firing `skill_id` at
/// level 1.
pub(crate) fn damage_trigger(skill_id: i32) -> model::skill::effects::DamageTrigger {
    model::skill::effects::DamageTrigger {
        min_attacker_level: 1,
        max_attacker_level: i32::MAX,
        min_damage: 1,
        chance: 100,
        skill_id,
        skill_level: 1,
        target_type: model::skill::target::TargetType::Self_,
        attacker_type: model::skill::effects::AttackerType::Creature,
        skill_level_scale_to: 0,
        trigger_skills: Vec::new(),
    }
}

/// A `SkillLearn` row: `skill_id` at `skill_level`, learnable from character
/// level `get_level` for `level_up_sp` SP. Not auto-granted and with no item
/// requirement — the two fields a test overrides when it is testing them.
/// A bare skill-data entry, so a made-up tree entry names a skill that
/// exists (`RequestAcquireSkill` drops a learn of an unknown skill).
pub(crate) fn stub_skill(world: &mut World, id: i32, level: i32) {
    world.data.skill_data.insert_for_test(Skill {
        id,
        level,
        ..Default::default()
    });
}

pub(crate) fn skill_learn(
    skill_id: i32,
    skill_level: i32,
    name: &str,
    get_level: i32,
    level_up_sp: i64,
) -> data::skill_tree::SkillLearn {
    data::skill_tree::SkillLearn {
        skill_id,
        skill_level,
        name: name.into(),
        get_level,
        level_up_sp,
        auto_get: false,
        required_items: Vec::new(),
        ..Default::default()
    }
}

/// The lines a refused cast condition sends of its own, in order — empty for
/// a pass or a silent refusal. A plain-text line counts as `S1_2`.
pub(crate) fn refusal_sms(
    r: &Result<(), crate::game_loop::skills::conditions::Refusal>,
) -> Vec<i16> {
    use crate::game_loop::skills::conditions::RefusalLine;
    fn flat(line: &RefusalLine, out: &mut Vec<i16>) {
        match line {
            RefusalLine::Sm(id) | RefusalLine::SmPc(id, _) => out.push(*id),
            RefusalLine::Text(_) => out.push(server_packets::sm_ids::S1_2),
            RefusalLine::Lines(lines) => lines.iter().for_each(|l| flat(l, out)),
        }
    }
    let mut out = Vec::new();
    if let Err(crate::game_loop::skills::conditions::Refusal(Some(line))) = r {
        flat(line, &mut out);
    }
    out
}

/// Land a buff straight onto the target, bypassing the cast pipeline.
pub(crate) fn land_skill_on_target(world: &mut World, skill_id: i32, target: i32) {
    let skill = skill_by_id(world, skill_id, 1).expect("registered");
    effects::apply_skill_effects(world, target, target, &skill);
}

pub(crate) fn pbuffs(world: &World, oid: i32) -> usize {
    all_buff_ids(world, oid).len()
}

pub(crate) fn knows(world: &World, skill_id: i32, who: i32) -> bool {
    game_loop::skills::known_level(world, who, skill_id).is_some()
}

/// The skill every [`cast_test_world`] skill is built from with `..base`:
/// an active, single-target, 600-range magic skill with a 4 s cast.
/// The level of a skill an item's options give `oid`.
pub(crate) fn option_skill(world: &World, oid: i32, id: i32) -> Option<i32> {
    let skills = world.comp_opt::<model::components::skills::OptionSkills>(oid)?;
    skills.0.get(&id).copied()
}

pub(crate) fn cast_test_base_skill() -> data::model::skill::Skill {
    data::model::skill::Skill {
        effect_names: Vec::new(),
        self_continuous: false,
        synergy: false,
        not_broadcastable: false,
        necessary_toggle: false,
        attach_toggle_group_id: -1,
        attach_skills: Vec::new(),
        fly: None,
        basic_property: model::skill::BasicProperty::None,
        conditions: Vec::new(),
        target_conditions: Vec::new(),
        passive_conditions: Vec::new(),
        without_action: false,
        is_suicide_attack: false,
        is_mentoring: false,
        is_recovery_herb: false,
        icon: String::from("icon.skill0000"),
        trait_type: model::skill::traits::TraitType::None,
        static_reuse: false,
        item_consume_id: 0,
        item_consume_count: 0,
        id: 0,
        level: 1,
        name: String::new(),
        display_id: None,
        operate_type: OperateType::Active,
        is_continuous: false,
        target_type: TargetType::Other,
        magic_type: 1,
        magic_level: 0,
        effect_point: 0,
        blocked_in_olympiad: false,
        cast_range: 600,
        effect_range: 1100,
        hit_time: 4000,
        next_action: NextAction::default(),
        abnormal_resists: Vec::new(),
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 7,
        mp_initial_consume: 2,
        hp_consume: 0,
        abnormal_time: 0,
        abnormal_level: 0,
        abnormal_type: "NONE".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        magic_critical_rate: 0.0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        fan_range: [0; 4],
        attribute_type: None,
        sub_level: 0,
        attribute_value: 0,
        end_effects: Vec::new(),
        start_effects: Vec::new(),
        channeling_effects: Vec::new(),
        mp_per_channeling: 0,
        channeling_skill_id: 0,
        channeling_tick_ms: 0,
        channeling_start_ms: 0,
        can_be_dispelled: true,
        is_debuff: false,
        excluded_from_check: false,
        shared_with_summon: true,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        can_cast_while_disabled: false,
        removed_on_damage: false,
        removed_on_any_action_except_move: false,
        abnormal_instant: false,
        irreplaceable_buff: false,
        subordination_abnormal_type: "NONE".into(),
        fame_point_consume: 0,
        clan_rep_consume: 0,
        block_action_use_skill: false,
        display_in_list: true,
        hiding_messages: false,
        operate_code: String::new(),
        self_effects: Vec::new(),
        pve_effects: Vec::new(),
        pvp_effects: Vec::new(),
        effects: vec![],
    }
}

/// Seed [`cast_test_world`]'s castable skills, each `..base`.
pub(crate) fn insert_cast_test_skills(data: &mut GameData, base: data::model::skill::Skill) {
    use data::model::skill::Skill;
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::{Stat, StatModifierType};

    data.skill_data.insert_for_test(Skill {
        id: 1177,
        name: "Wind Strike".into(),
        // ENEMY, as Wind Strike from level 2: level 1's ENEMY_ONLY refuses a
        // neutral player even under Ctrl, and these tests nuke one.
        target_type: TargetType::Enemy,
        effect_point: -92,
        blocked_in_olympiad: false,
        reuse_delay: 10_000,
        effects: vec![SkillEffect::MagicalDamage {
            power: 12.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..base.clone()
    });
    data.skill_data.insert_for_test(Skill {
        id: 1015,
        name: "Battle Heal".into(),
        target_type: TargetType::Target,
        effect_point: 100,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::Heal { power: 83.0 }],
        ..base.clone()
    });
    data.skill_data.insert_for_test(Skill {
        id: 1068,
        name: "Might".into(),
        target_type: TargetType::Target,
        effect_point: 100,
        blocked_in_olympiad: false,
        hit_time: 1000,
        abnormal_time: 20,
        abnormal_level: 1,
        abnormal_type: "PA_UP".into(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalAttack,
            StatModifierType::Per,
            8.0,
        ))],
        ..base.clone()
    });
    // Power Strike 3 — the canonical physical attack skill (`magic_type: 0`).
    data.skill_data.insert_for_test(Skill {
        id: 3,
        name: "Power Strike".into(),
        target_type: TargetType::EnemyOnly,
        magic_type: 0,
        magic_level: 0,
        effect_point: -52,
        blocked_in_olympiad: false,
        hit_time: 1000,
        reuse_delay: 3000,
        effects: vec![SkillEffect::PhysicalDamage {
            power: 30.0,
            p_atk_mod: 1.0,
            p_def_mod: 1.0,
            critical_chance: 10.0,
            ignore_shield_defence: false,
            abnormals: Vec::new(),
            abnormal_damage_mod: 1.0,
            abnormal_power_mod: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..base.clone()
    });
    // Decrease Speed 1160 — a single-target debuff: Speed -20% (PER) on an
    // enemy. `effect_point` negative → `is_bad`. The magic-level/activate/
    // lvl-bonus trio matches dist level 1 so the landing-rate roll and its
    // caster-facing chance line compute the real 90 (constrained) vs a low-level mob.
    data.skill_data.insert_for_test(Skill {
        id: 1160,
        name: "Decrease Speed".into(),
        target_type: TargetType::EnemyOnly,
        magic_level: 35,
        activate_rate: 80,
        lvl_bonus_rate: 30,
        magic_critical_rate: 0.0,
        effect_point: -331,
        blocked_in_olympiad: false,
        hit_time: 1000,
        abnormal_time: 60,
        abnormal_type: "SPEED_DOWN".into(),
        effects: [
            Stat::RunSpeed,
            Stat::WalkSpeed,
            Stat::SwimRunSpeed,
            Stat::SwimWalkSpeed,
        ]
        .into_iter()
        .map(|stat| SkillEffect::StatModifier(stat_modifier(stat, StatModifierType::Per, -20.0)))
        .collect(),
        ..base.clone()
    });
    // Vampiric Touch 1147 — HpDrain: magic damage + 40% self-heal.
    data.skill_data.insert_for_test(Skill {
        id: 1147,
        name: "Vampiric Touch".into(),
        target_type: TargetType::Enemy,
        effect_point: -143,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::HpDrain {
            power: 18.0,
            percentage: 40.0,
        }],
        ..base.clone()
    });
    // Backstab 30 — a dagger blow requiring a flank (backstab: true).
    data.skill_data.insert_for_test(Skill {
        id: 30,
        name: "Backstab".into(),
        target_type: TargetType::Enemy,
        magic_type: 0,
        magic_level: 0,
        effect_point: -305,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::Blow {
            power: 1107.0,
            chance_boost: 400.0,
            critical_chance: Some(5.0),
            backstab: true,
            abnormals: Vec::new(),
            abnormal_power: 0.0,
        }],
        ..base.clone()
    });
    // Mortal Blow 16 — a FatalBlow (no flank requirement).
    data.skill_data.insert_for_test(Skill {
        id: 16,
        name: "Mortal Blow".into(),
        target_type: TargetType::Enemy,
        magic_type: 0,
        magic_level: 0,
        effect_point: -52,
        blocked_in_olympiad: false,
        hit_time: 1000,
        effects: vec![SkillEffect::Blow {
            power: 73.0,
            chance_boost: 200.0,
            critical_chance: Some(0.0),
            backstab: false,
            abnormals: Vec::new(),
            abnormal_power: 0.0,
        }],
        ..base.clone()
    });
    // A slow self-buff (10 s cast) used as the interruptible victim cast.
    data.skill_data.insert_for_test(Skill {
        id: 91,
        name: "Slow Aura".into(),
        target_type: TargetType::Self_,
        cast_range: 0,
        effect_range: 0,
        hit_time: 10_000,
        abnormal_time: 20,
        abnormal_type: "PD_UP".into(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalDefence,
            StatModifierType::Per,
            8.0,
        ))],
        ..base.clone()
    });
    // Venomous Poison — a *monster* skill, seeded here because quest 421's
    // trees cast it for real. `SkillData::empty()` means an unregistered id
    // makes `npc_cast` return false and emit nothing, which is
    // indistinguishable from a working port that simply did not fire. Any
    // test asserting an NPC cast needs its skill present.
    data.skill_data.insert_for_test(Skill {
        id: 4243,
        name: "Venomous Poison".into(),
        target_type: TargetType::EnemyOnly,
        abnormal_time: 30,
        abnormal_type: "POISON".into(),
        is_debuff: true,
        effects: vec![SkillEffect::DamOverTime {
            power: 10.0,
            ticks: 5,
            can_kill: false,
        }],
        ..base
    });
}

/// The base every test buff starts from: landed, displayed, non-passive, never
/// expiring, with no abnormal state, visuals or blocks. Tests name only what
/// they care about and inherit the rest —
/// `ActiveBuff { skill_id: FOO, ..test_buff() }`.
///
/// [`model::skill::active_buff::ActiveBuff::passive_pump`] is the production sibling for the
/// synthetic stat pumps; this one is the *timed buff* shape that tests hand-roll.
pub(crate) fn test_buff() -> model::skill::active_buff::ActiveBuff {
    model::skill::active_buff::ActiveBuff {
        displayed: true,
        skill_id: 0,
        skill_level: 1,
        abnormal_type_client_id: 0,
        abnormal_type: "NONE".to_string(),
        abnormal_level: 0,
        slot: model::skill::BuffSlot::Buff,
        expires_at_tick: u64::MAX,
        abnormal_time: 0,
        passive: false,
        effect_flags: 0,
        item_potion: false,
        abnormal_visuals: Vec::new(),
        blocked_abnormals: Vec::new(),
        effector_oid: 0,
        in_use: true,
        hide_start_message: false,
        sub_level: 0,
        aura: false,
        effects: Vec::new(),
    }
}

/// Stamp a [`test_buff`] carrying `flags` straight onto an existing `Buffs`
/// component — the state a flag gate reads, without going through a real cast.
/// Pass `0` for a buff that is only there to be counted or snapshotted.
///
/// The creature must already carry `Buffs`; a target that does not (a pet, a
/// freshly spawned mob) needs `add_components` with a built list instead.
pub(crate) fn give_flag_buff(world: &mut World, oid: i32, skill_id: i32, flags: u64) {
    world
        .comp_mut::<Buffs>(oid)
        .0
        .push(model::skill::active_buff::ActiveBuff {
            skill_id,
            effect_flags: flags,
            ..test_buff()
        });
}

/// Arm `reuse` on an existing `Reuses` component under `key` — Java's reuse
/// hash, which spans skill *and* sub-level, so it is not always the skill id.
///
/// The creature must already carry `Reuses`; build the map and `add_components`
/// it for one that does not.
pub(crate) fn arm_reuse(world: &mut World, oid: i32, key: i32, reuse: model::SkillReuse) {
    world.comp_mut::<Reuses>(oid).0.insert(key, reuse);
}

pub(crate) fn test_stat_modifier_effect() -> model::skill::effects::StatModifierEffect {
    stat_modifier(
        Stat::PhysicalAttack,
        model::stats::StatModifierType::Per,
        1.2,
    )
}

pub(crate) fn learn_skill(world: &mut World, oid: i32, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    world.comp_mut::<SkillBook>(oid).0.insert(skill.id, 1);
}

pub(crate) fn effects_of(id: i32) -> Vec<data::model::skill::effects::SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

pub(crate) fn land(world: &mut World, caster: i32, target: i32, id: i32) {
    let skill = skill_by_id(world, id, 1).unwrap();
    effects::apply_skill_effects(world, caster, target, &skill);
}

/// Registers a magic skill of just the effects of `list`, aimed as `aim` says, and lands
/// it on `target`. `magic_level` feeds the `calcProbability` gate.
pub(crate) fn land_effects(
    world: &mut World,
    caster: i32,
    (skill_id, magic_level): (i32, i32),
    list: Vec<model::skill::effects::SkillEffect>,
    aim: TargetType,
    target: i32,
) {
    let skill = Skill {
        id: skill_id,
        name: format!("S{skill_id}"),
        is_debuff: aim == TargetType::Enemy,
        target_type: aim,
        magic_type: 1,
        magic_level,
        effects: list,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_skill_effects(world, caster, target, &skill);
}

pub(crate) fn affected(world: &World, oid: i32, skill_id: i32) -> bool {
    game_loop::skills::abnormal::has_buff(world, oid, skill_id)
}

/// `oid`'s copy of a buff, if it holds one.
pub(crate) fn buff_of(
    world: &World,
    oid: i32,
    skill_id: i32,
) -> Option<&model::skill::active_buff::ActiveBuff> {
    buffs_on(world, oid).find(|b| b.skill_id == skill_id)
}

/// The skill `oid` is casting.
pub(crate) fn casting_skill(world: &World, oid: i32) -> Option<i32> {
    world.comp_opt::<Casting>(oid).map(|c| c.0.skill_id)
}

/// Client 1 asks for `skill_id`, forced with `ctrl`, and 3001 is casting;
/// `what` says why they should.
#[track_caller]
pub(crate) fn assert_cast_starts(world: &mut World, skill_id: i32, ctrl: bool, what: &str) {
    handle_request_magic_skill_use(world, 1, &magic_skill_use_body(skill_id, ctrl));
    assert!(world.objects.has_component::<Casting>(&3001), "{what}");
}

/// Registers the datapack's skills of `list`, `(skill id, level)`.
pub(crate) fn insert_dist_skills(world: &mut World, list: &[(i32, i32)]) {
    for &(id, level) in list {
        let skill = dist::skills().get(id, level).unwrap().clone();
        world.data.skill_data.insert_for_test(skill);
    }
}
