//! `GiveFame`, `RecoverVitalityInPeaceZone`, `StatBonusSpeed` and
//! `PhysicalDamageSaveHp`, from Salvation's Java (Essence has none of them).

use super::*;
use crate::model::components::stats::{BaseStats, Speeds};
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    assert!(
        effects_of(9439)
            .iter()
            .any(|e| matches!(e, SkillEffect::GiveFame { fame: 10_000 }))
    );
    assert!(effects_of(16423).iter().any(|e| matches!(
        e,
        SkillEffect::RecoverVitalityInPeaceZone { amount, ticks: 10 } if *amount == 100.0
    )));
    // Superior Light Armor Mastery: DEX's Java ordinal, light armor only.
    assert!(effects_of(10503).iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == Stat::StatBonusSpeed && m.amount == 2.0 && m.armor_condition != 0
    )));
    assert!(effects_of(10803).iter().any(|e| matches!(
        e,
        SkillEffect::PhysicalDamageSaveHp { save_hp, .. } if *save_hp == 10.0
    )));
}

fn player_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    (world, rx)
}

fn player(world: &World) -> &crate::model::Player {
    world
        .objects
        .get_component::<crate::model::Player>(&PLAYER)
        .unwrap()
}

/// A fame scroll credits its user.
#[test]
fn give_fame_credits_the_effector() {
    let (mut world, _rx) = player_world();
    let scroll = dist::skills().get(9439, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll);
    assert_eq!(player(&world).fame, 10_000);
}

fn treat() -> Skill {
    Skill {
        id: 9840,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: "TEST_VITALITY_TREAT".into(),
        activate_rate: -1,
        effects: vec![SkillEffect::RecoverVitalityInPeaceZone {
            amount: 100.0,
            ticks: 10,
        }],
        ..Default::default()
    }
}

/// A tick adds `amount` vitality inside a peace zone and nothing outside one.
#[test]
fn vitality_recovers_only_in_a_peace_zone() {
    let (mut world, _rx) = player_world();
    world.cfg.character.enable_vitality = true;
    let skill = treat();
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .vitality_points = 1000;

    let chain = effects::damage::tick_chain(&world, PLAYER, 9840);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 9840, 1, chain);
    assert_eq!(player(&world).vitality_points, 1000, "outside town");

    world
        .objects
        .get_component_mut::<crate::model::components::space::ZoneFlags>(&PLAYER)
        .unwrap()
        .mask |= crate::data::zone_data::ZoneKind::Peace.bit();
    let chain = effects::damage::tick_chain(&world, PLAYER, 9840);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 9840, 1, chain);
    assert_eq!(player(&world).vitality_points, 1100, "in town");
}

fn dex_buff(id: i32, with_speed_bonus: bool) -> Skill {
    let m = |stat: Stat, amount: f64| {
        SkillEffect::StatModifier(crate::model::skill::effects::StatModifierEffect {
            stat,
            mode: StatModifierType::Diff,
            amount,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        })
    };
    let mut effects = vec![m(Stat::StatDex, 60.0)];
    if with_speed_bonus {
        effects.push(m(Stat::StatBonusSpeed, 2.0));
    }
    Skill {
        id,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: format!("TEST_DEX_{id}"),
        activate_rate: -1,
        effects,
        ..Default::default()
    }
}

/// `STAT_BONUS_SPEED` naming DEX adds DEX − 55 to the base run speed.
#[test]
fn stat_bonus_speed_adds_dex_over_55() {
    let run = |with: bool| {
        let (mut world, _rx) = player_world();
        let buff = dex_buff(9841, with);
        world.data.skill_data.insert_for_test(buff.clone());
        effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &buff);
        let dex = world
            .objects
            .get_component::<BaseStats>(&PLAYER)
            .unwrap()
            .dex;
        let spd = world
            .objects
            .get_component::<Speeds>(&PLAYER)
            .unwrap()
            .run_spd;
        (dex, spd)
    };
    let (dex, plain) = run(false);
    let (_, bonus) = run(true);
    assert!(dex > 55, "{dex}");
    assert!(
        (bonus - plain - f64::from(dex - 55)).abs() < 1e-9,
        "{plain} {bonus} {dex}"
    );
}

/// Time Bomb never takes its target below 10% of max HP.
#[test]
fn physical_damage_save_hp_keeps_ten_percent() {
    let (mut world, _rx) = player_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 1, 50, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&NPC_OID).unwrap();
        (v.max_hp, v.cur_hp) = (1000, 500.0);
    }
    let bomb = Skill {
        effects: vec![SkillEffect::PhysicalDamageSaveHp {
            power: 1e9,
            critical_chance: 0.0,
            ignore_shield_defence: true,
            save_hp: 10.0,
        }],
        ..dist::skills().get(10803, 1).unwrap().clone()
    };
    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &bomb);
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&NPC_OID)
            .unwrap()
            .cur_hp,
        100.0
    );

    // Already under the line: F33 floors the cut at 0 rather than healing.
    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .cur_hp = 50.0;
    effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &bomb);
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&NPC_OID)
            .unwrap()
            .cur_hp,
        50.0
    );
}

fn set_book(world: &mut World, skills: &[(i32, i32)]) {
    for (id, level) in [(19244, 1), (1904, 1), (1904, 2)] {
        let skill = dist::skills().get(id, level).unwrap().clone();
        world.data.skill_data.insert_for_test(skill);
    }
    let book = &mut world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0;
    book.clear();
    book.extend(skills.iter().copied());
}

fn unbind_level(world: &World) -> Option<i32> {
    world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .get(&1904)
        .copied()
}

/// Guardian's Guidance raises Unbind 1 → 2 unsaved, and losing the ability
/// puts level 1 back (F34: Java removes Unbind outright).
#[test]
fn add_skill_by_skill_raises_and_restores() {
    let (mut world, _rx) = player_world();
    assert!(effects_of(19244).iter().any(|e| matches!(
        e,
        SkillEffect::AddSkillBySkill {
            existing_id: 1904,
            existing_level: 1,
            added_id: 1904,
            added_level: 2
        }
    )));
    set_book(&mut world, &[(1904, 1), (19244, 1)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(2));
    assert_eq!(
        crate::game_loop::skills::added::saved_level(&world, PLAYER, 1904, 2),
        Some(1),
        "the save keeps level 1"
    );

    set_book(&mut world, &[(1904, 2)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(1));
}

/// No pump while transformed, and none without the existing skill.
#[test]
fn add_skill_by_skill_needs_the_existing_skill_untransformed() {
    let (mut world, _rx) = player_world();
    set_book(&mut world, &[(19244, 1)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), None);

    set_book(&mut world, &[(1904, 1), (19244, 1)]);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .transform_id = 1;
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(1));
}

/// Power of Sayha (9373) takes its caster to the T-shirt Portal they
/// summoned: a hop when it is near, a teleport when it is far; and nowhere
/// without one of their own.
#[test]
fn power_of_sayha_goes_to_the_summoned_portal() {
    use crate::model::components::summons::SummonerRef;
    let (mut world, _rx) = player_world();
    world.data.npc_data = dist::npcs_owned();
    assert!(effects_of(9373).iter().any(|e| matches!(
        e,
        SkillEffect::TeleportToNpc {
            npc_id: 13354,
            party: false
        }
    )));
    let sayha = dist::skills().get(9373, 1).unwrap().clone();
    let at = |world: &World| {
        let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
        (p.x, p.y)
    };
    let strangers = crate::game_loop::npc::spawn_npc_at(&mut world, 13354, 300, 0, 0, 0).unwrap();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
    assert_eq!(at(&world), (0, 0), "not theirs");
    world
        .objects
        .add_components(&strangers, SummonerRef(PLAYER));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
    assert_eq!(at(&world), (300, 0), "a hop");
    let far = crate::game_loop::npc::spawn_npc_at(&mut world, 13354, 5000, 0, 0, 0).unwrap();
    world.objects.add_components(&far, SummonerRef(PLAYER));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
    assert_eq!(at(&world), (5000, 0), "a teleport");
}

/// The "+N … Pack" skills nest their item under `<items>`: the pack gives
/// it, enchanted (F274; Java's handler reads item 0 and gives nothing).
#[test]
fn an_item_pack_gives_its_enchanted_item() {
    assert!(effects_of(27318).iter().any(|e| matches!(
        e,
        SkillEffect::GiveItem {
            item_id: 18011,
            item_count: 1,
            item_enchant_level: 4
        }
    )));
    let (mut world, _rx) = player_world();
    world.data.item_data = dist::items_owned();
    let pack = dist::skills().get(27318, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &pack);
    let inv = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap();
    let item = inv
        .items()
        .iter()
        .find(|i| i.item_id == 18011)
        .expect("given");
    assert_eq!(item.enchant_level, 4);
}
