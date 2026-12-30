//! `GiveFame`, `RecoverVitalityInPeaceZone`, `StatBonusSpeed` and
//! `PhysicalDamageSaveHp`, from Salvation's Java (Essence has none of them).

use super::*;
use data::model::components::stats::{BaseStats, Speeds};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::OperateType;
use data::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;

fn player_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    (world, rx)
}

pub(crate) fn player(world: &World) -> &data::model::Player {
    world
        .objects
        .get_component::<data::model::Player>(&PLAYER)
        .unwrap()
}

/// A skill of one instant effect.
fn instant(id: i32, effect: SkillEffect) -> Skill {
    Skill {
        id,
        level: 1,
        effects: vec![effect],
        ..Default::default()
    }
}

/// `GiveFame.instant`: the fame goes to the **effector**, on top of what it
/// has, and nothing comes of a dead effected.
#[test]
fn give_fame_credits_the_effector() {
    const OTHER: i32 = 3002;
    let (mut world, _rx) = player_world();
    let _other = ingame_caster(&mut world, 2, OTHER, 50, 0);
    let fame = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<data::model::Player>(&oid)
            .unwrap()
            .fame
    };
    for (oid, amount) in [(PLAYER, 100), (OTHER, 40)] {
        world
            .objects
            .get_component_mut::<data::model::Player>(&oid)
            .unwrap()
            .fame = amount;
    }
    let scroll = instant(9843, SkillEffect::GiveFame { fame: 250 });
    effects::apply_skill_effects(&mut world, PLAYER, OTHER, &scroll);
    assert_eq!((fame(&world, PLAYER), fame(&world, OTHER)), (350, 40));

    world
        .objects
        .get_component_mut::<Vitals>(&OTHER)
        .unwrap()
        .dead = true;
    effects::apply_skill_effects(&mut world, PLAYER, OTHER, &scroll);
    assert_eq!(fame(&world, PLAYER), 350);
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
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .vitality_points = 1000;

    let chain = effects::damage::tick_chain(&world, PLAYER, 9840);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 9840, 1, chain);
    assert_eq!(player(&world).vitality_points, 1000, "outside town");

    world
        .objects
        .get_component_mut::<data::model::components::space::ZoneFlags>(&PLAYER)
        .unwrap()
        .mask |= data::zone_data::ZoneKind::Peace.bit();
    let chain = effects::damage::tick_chain(&world, PLAYER, 9840);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 9840, 1, chain);
    assert_eq!(player(&world).vitality_points, 1100, "in town");
}

fn dex_buff(id: i32, with_speed_bonus: bool) -> Skill {
    let m = |stat: Stat, amount: f64| {
        SkillEffect::StatModifier(data::model::skill::effects::StatModifierEffect {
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

/// A made-up revelation skill, and the ability passive that raises it from
/// level 3 to 5.
const UNBIND: i32 = 29_904;
const GUIDANCE: i32 = 29_244;

fn set_book(world: &mut World, skills: &[(i32, i32)]) {
    for level in [3, 4, 5] {
        world.data.skill_data.insert_for_test(Skill {
            id: UNBIND,
            level,
            ..Default::default()
        });
    }
    world.data.skill_data.insert_for_test(Skill {
        operate_type: OperateType::Passive,
        ..instant(
            GUIDANCE,
            SkillEffect::AddSkillBySkill {
                existing_id: UNBIND,
                existing_level: 3,
                added_id: UNBIND,
                added_level: 5,
            },
        )
    });
    let book = &mut world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0;
    book.clear();
    book.extend(skills.iter().copied());
}

fn unbind_level(world: &World) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .get(&UNBIND)
        .copied()
}

/// The ability raises Unbind unsaved, and losing the ability puts the level
/// before it back (F34: Java removes Unbind outright).
#[test]
fn add_skill_by_skill_raises_and_restores() {
    let (mut world, _rx) = player_world();
    set_book(&mut world, &[(UNBIND, 3), (GUIDANCE, 1)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(5));
    assert_eq!(
        crate::game_loop::skills::added::saved_level(&world, PLAYER, UNBIND, 5),
        Some(3),
        "the save keeps level 3"
    );

    set_book(&mut world, &[(UNBIND, 5)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(3));
}

/// No pump while transformed, and none without the existing skill at exactly
/// its level.
#[test]
fn add_skill_by_skill_needs_the_existing_skill_untransformed() {
    let (mut world, _rx) = player_world();
    set_book(&mut world, &[(GUIDANCE, 1)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), None);

    set_book(&mut world, &[(UNBIND, 4), (GUIDANCE, 1)]);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(4), "another level");

    set_book(&mut world, &[(UNBIND, 3), (GUIDANCE, 1)]);
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .transform_id = 1;
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(unbind_level(&world), Some(3));
}

/// `TeleportToNpc` (Power of Sayha) takes its caster to the last portal they
/// summoned, and nowhere without one of their own. How they get there depends on
/// the distance (`teleport_to_npc_hops_inside_900_and_teleports_at_900`).
#[test]
fn power_of_sayha_goes_to_the_summoned_portal() {
    use crate::game_loop::npc::spawn::spawn_npc_at;
    use data::model::components::summons::SummonerRef;
    const PORTAL: i32 = 81_030;
    let (mut world, _rx) = player_world();
    register_npc_kind(&mut world, PORTAL, "Folk");
    let sayha = instant(
        9844,
        SkillEffect::TeleportToNpc {
            npc_id: PORTAL,
            party: false,
        },
    );
    let at = |world: &World| {
        let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
        (p.x, p.y)
    };
    let strangers = spawn_npc_at(&mut world, PORTAL, 300, 0, 0, 0).unwrap();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
    assert_eq!(at(&world), (0, 0), "not theirs");
    world
        .objects
        .add_components(&strangers, SummonerRef(PLAYER));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
    assert_eq!(at(&world), (300, 0), "theirs now");
    let far = spawn_npc_at(&mut world, PORTAL, 1200, 0, 0, 0).unwrap();
    world.objects.add_components(&far, SummonerRef(PLAYER));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
    assert_eq!(at(&world), (1200, 0), "the later one");
}

/// `Restoration` with an enchant level (the "+N … Pack" skills): the item
/// comes enchanted (F274; Java's handler reads item 0 and gives nothing).
#[test]
fn an_item_pack_gives_its_enchanted_item() {
    use data::item_data::{kinds::ItemKind, template::ItemTemplate};
    const HELM: i32 = 9_301;
    let (mut world, _rx) = player_world();
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: HELM,
        name: "Test Helm".into(),
        kind: ItemKind::Armor,
        ..ItemTemplate::for_test()
    });
    let pack = instant(
        9845,
        SkillEffect::GiveItem {
            item_id: HELM,
            item_count: 1,
            item_enchant_level: 4,
        },
    );
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &pack);
    let given: Vec<_> = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .filter(|i| i.item_id == HELM)
        .map(|i| (i.count, i.enchant_level))
        .collect();
    assert_eq!(given, [(1, 4)]);
}
