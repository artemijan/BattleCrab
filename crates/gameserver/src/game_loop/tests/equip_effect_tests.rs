//! `AttackAttributeAdd`, `StatBonusSkillCritical`, `Disarmor`, `ConvertItem`,
//! `Compelling` and `BlinkSwap`, from the Essence branch.

use super::*;
use crate::model::components::stats::StatModifiers;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatQualifier};

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    // Battle Ditty: one qualified +10 per element.
    let ditty: Vec<_> = effects_of(11615)
        .into_iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => match m.qualifier {
                Some(StatQualifier::StrongestAttackAttribute(el)) => Some((el, m.stat, m.amount)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(ditty.len(), 6);
    assert!(
        ditty
            .iter()
            .all(|(el, stat, amount)| *stat == el.attribute_stat(false) && *amount == 10.0)
    );
    // Superior Light Armor Mastery: DEX's Java ordinal, light armor only.
    assert!(effects_of(10503).iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == Stat::StatBonusSkillCritical && m.amount == 2.0 && m.armor_condition != 0
    )));
    assert!(effects_of(10703).iter().any(|e| matches!(
        e,
        SkillEffect::Disarmor { slot } if *slot == crate::data::item_data::slot_mask("chest")
    )));
    assert!(
        effects_of(1473)
            .iter()
            .any(|e| matches!(e, SkillEffect::ConvertItem))
    );
    assert!(
        effects_of(19504)
            .iter()
            .any(|e| matches!(e, SkillEffect::Compelling))
    );
    assert!(
        effects_of(11272)
            .iter()
            .any(|e| matches!(e, SkillEffect::BlinkSwap))
    );
}

/// The bonus goes to the strongest attack element folded so far, or FIRE
/// when none is positive.
#[test]
fn attack_attribute_add_feeds_the_strongest_element() {
    let ditty = effects_of(11615);
    let fold = |mods: &mut StatModifiers| {
        for e in &ditty {
            if let SkillEffect::StatModifier(m) = e {
                crate::model::stat_finalize::apply_modifier(mods, m);
            }
        }
    };
    let mut none = StatModifiers::default();
    fold(&mut none);
    assert_eq!(none.add.get(&Stat::FirePower), Some(&10.0));
    assert_eq!(none.add.len(), 1);

    let mut water = StatModifiers::default();
    water.add.insert(Stat::WaterPower, 50.0);
    water.add.insert(Stat::WindPower, 50.0);
    fold(&mut water);
    // A tie keeps the first in `AttributeType` order.
    assert_eq!(water.add.get(&Stat::WaterPower), Some(&60.0));
    assert_eq!(water.add.get(&Stat::WindPower), Some(&50.0));
    assert!(!water.add.contains_key(&Stat::FirePower));
}

fn world() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, ..) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let b = ingame_caster(&mut world, 2, OTHER, 50, 0);
    (world, [a, b])
}

fn worn(world: &World, oid: i32, slot: PaperdollSlot) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .unwrap()
        .paperdoll_object_id(slot)
}

/// Armor Breaker: the chest comes off and stays off, then goes back on.
#[test]
fn disarmor_takes_the_chest_off_for_the_buff() {
    let (mut world, [_a, mut b]) = world();
    let chest = grant_and_equip(&mut world, OTHER, 2, 23);
    assert_eq!(worn(&world, OTHER, PaperdollSlot::Chest), chest);
    let mut skill = dist::skills().get(10703, 1).unwrap().clone();
    skill
        .effects
        .retain(|e| matches!(e, SkillEffect::Disarmor { .. }));
    // The land roll is not what this tests: unpinned, it missed ~1 run in 7.
    skill.activate_rate = -1;
    world.data.skill_data.insert_for_test(skill.clone());
    drain(&mut b);
    effects::apply_continuous_effects(&mut world, PLAYER, OTHER, &skill, None);
    assert_eq!(worn(&world, OTHER, PaperdollSlot::Chest), 0);
    assert!(has_sm(
        &drain(&mut b),
        server_packets::sm_ids::S1_HAS_BEEN_UNEQUIPPED
    ));

    // The slot is blocked while it lasts.
    crate::game_loop::items::handle_use_item(&mut world, 2, &use_item_body(chest));
    assert_eq!(worn(&world, OTHER, PaperdollSlot::Chest), 0);
    assert!(has_sm(
        &drain(&mut b),
        server_packets::sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM
    ));

    effects::handle_buff_expire(&mut world, OTHER, 10703);
    assert_eq!(worn(&world, OTHER, PaperdollSlot::Chest), chest);
    assert!(has_sm(&drain(&mut b), server_packets::sm_ids::EQUIPPED_S1));
}

/// Change Weapon: a Saber becomes its `change_weaponId`, the Rapier, at the
/// same enchant, and is worn.
#[test]
fn convert_item_swaps_the_weapon() {
    let (mut world, [_a, mut b]) = world();
    let saber = grant_and_equip(&mut world, OTHER, 2, 123);
    world
        .objects
        .get_component_mut::<Inventory>(&OTHER)
        .unwrap()
        .set_enchant_level(saber, 3);
    drain(&mut b);
    let skill = dist::skills().get(1473, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, OTHER, OTHER, &skill);
    let inv = world.objects.get_component::<Inventory>(&OTHER).unwrap();
    assert!(inv.by_object_id(saber).is_none(), "the saber is gone");
    let rapier = inv.paperdoll_item(PaperdollSlot::RHand).unwrap();
    assert_eq!((rapier.item_id, rapier.enchant_level), (9209, 3));
    let out = drain(&mut b);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S1_S2_HAS_BEEN_UNEQUIPPED
    ));
    assert!(has_sm(&out, server_packets::sm_ids::EQUIPPED_S1_S2));
}

/// Tempted: a mob runs at the caster; when it ends, it thinks again.
#[test]
fn compelling_sends_a_mob_to_the_caster() {
    let (mut world, _rx) = world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 400, 0, 0);
    let mut skill = dist::skills().get(19504, 1).unwrap().clone();
    skill
        .effects
        .retain(|e| matches!(e, SkillEffect::Compelling));
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_continuous_effects(&mut world, PLAYER, NPC_OID, &skill, None);
    let ai = world
        .objects
        .get_component::<crate::model::npc::NpcAi>(&NPC_OID)
        .unwrap();
    assert_eq!(ai.intention, crate::model::npc::NpcIntention::MoveTo);
    effects::handle_buff_expire(&mut world, NPC_OID, 19504);
    let ai = world
        .objects
        .get_component::<crate::model::npc::NpcAi>(&NPC_OID)
        .unwrap();
    assert_eq!(ai.intention, crate::model::npc::NpcIntention::Active);
}

/// Replace: caster and target trade places.
#[test]
fn blink_swap_trades_places() {
    let (mut world, _rx) = world();
    let at = |w: &World, oid| {
        let p = crate::game_loop::space::position::maybe_position(w, oid).unwrap();
        (p.x, p.y)
    };
    let (a, b) = (at(&world, PLAYER), at(&world, OTHER));
    let mut skill = dist::skills().get(11272, 1).unwrap().clone();
    skill
        .effects
        .retain(|e| matches!(e, SkillEffect::BlinkSwap));
    effects::apply_skill_effects(&mut world, PLAYER, OTHER, &skill);
    assert_eq!((at(&world, PLAYER), at(&world, OTHER)), (b, a));
}
