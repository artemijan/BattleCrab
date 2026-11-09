//! `ArmorBonusPhysicalDefence` / `ArmorBonusMagicalDefence` and the
//! `ExUserInfoAddPDefend` / `ExUserInfoAddMDefend` pair that reports them.
//!
//! Driven against the real dist data: skill 50723 "Blue Dragon's Rune" (a
//! passive whose level 16 adds five physical slots at 10 each on level 16) and 50724 "Dragon's
//! Magic Resistance" (an A2 buff, EAR/NECK/FINGER at 30 each on level 1).

use super::*;

use crate::model::components::skills::Buffs;
use crate::model::components::stats::StatModifiers;
use crate::model::inventory::Inventory;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::{PumpGate, SkillEffect, StatModifierEffect};
use crate::model::stats::Stat;

const PLAYER: i32 = 8001;
const CID: u32 = 1;
const BREASTPLATE: i32 = 58;
const NECKLACE: i32 = 91117;
const PHYSICAL_RUNE: i32 = 50723;
const MAGICAL_RUNE: i32 = 50724;

fn world_with_dist() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    (world, db, l)
}

fn equip(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, item_id: i32) {
    let oid = 9000 + item_id;
    {
        let World { objects, data, .. } = world;
        let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
        inv.add_item(&data.item_data, oid, item_id, 1);
    }
    drain(rx);
    items::handle_use_item(world, CID, &use_item_body(oid));
}

fn modifiers(world: &World, skill_id: i32, level: i32) -> Vec<StatModifierEffect> {
    world
        .data
        .skill_data
        .get(skill_id, level)
        .expect("the dist skill")
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => Some(*m),
            _ => None,
        })
        .collect()
}

fn push_and_rebuild(world: &mut World, skill_id: i32, level: i32) {
    let effects = modifiers(world, skill_id, level);
    world
        .objects
        .get_component_mut::<Buffs>(&PLAYER)
        .unwrap()
        .0
        .push(ActiveBuff::passive_pump(skill_id, level, effects));
    crate::game_loop::stats::context::with_stat_ctx(world, PLAYER, |ctx| ctx.rebuild());
}

fn mods(world: &World) -> &StatModifiers {
    world
        .objects
        .get_component::<StatModifiers>(&PLAYER)
        .unwrap()
}

/// `(magical, types)` of every AddP/AddM packet in `packets`.
fn defend_packets(packets: &[Vec<u8>]) -> Vec<(bool, Vec<i32>)> {
    packets
        .iter()
        .filter(|p| p.len() >= 3 && p[0] == 0xFE)
        .filter_map(|p| {
            let magical = match u16::from_le_bytes([p[1], p[2]]) {
                0x34D => false,
                0x34E => true,
                _ => return None,
            };
            let len = i16::from_le_bytes([p[7], p[8]]) as usize;
            let types = (0..len)
                .map(|i| i32::from_le_bytes(p[11 + i * 4..15 + i * 4].try_into().unwrap()))
                .collect();
            Some((magical, types))
        })
        .collect()
}

/// The parser keeps each `<slot>` as the effect's gate.
#[test]
fn the_rune_parses_into_slot_gated_bonuses() {
    let (world, _db, _l) = world_with_dist();
    let physical: Vec<_> = modifiers(&world, PHYSICAL_RUNE, 16)
        .into_iter()
        .filter(|m| m.gate.is_some())
        .collect();
    assert_eq!(physical.len(), 5, "CHEST, LEGS, HEAD, FEET, GLOVES");
    assert!(
        physical
            .iter()
            .all(|m| m.stat == Stat::ArmorBonusPhysicalDefence
                && m.amount == 10.0
                && matches!(m.gate, Some(PumpGate::ArmorBonus(s)) if !s.is_magical()))
    );
    let magical = modifiers(&world, MAGICAL_RUNE, 1);
    assert_eq!(magical.len(), 3);
    assert!(
        magical
            .iter()
            .all(|m| m.stat == Stat::ArmorBonusMagicalDefence
                && matches!(m.gate, Some(PumpGate::ArmorBonus(s)) if s.is_magical()))
    );
}

/// `canPump` needs the slot worn: nothing worn, nothing pumped; the
/// breastplate lights up the CHEST type (ordinal 0) and its stat, and the
/// stat pump reports the change in an `ExUserInfoAddPDefend`.
#[test]
fn a_worn_chest_pumps_its_physical_bonus_and_reports_it() {
    let (mut world, _db, _l) = world_with_dist();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    push_and_rebuild(&mut world, PHYSICAL_RUNE, 16);
    assert_eq!(mods(&world).physical_defence_types, [0; 14]);
    assert!(
        !mods(&world)
            .add
            .contains_key(&Stat::ArmorBonusPhysicalDefence)
    );

    equip(&mut world, &mut rx, BREASTPLATE);
    crate::game_loop::stats::stat_pump::run(&mut world, PLAYER);
    let types = mods(&world).physical_defence_types;
    assert_eq!(types[0], 10, "CHEST");
    assert_eq!(types.iter().sum::<i32>(), 10, "only the worn slot");
    assert_eq!(
        mods(&world).add.get(&Stat::ArmorBonusPhysicalDefence),
        Some(&10.0)
    );
    let sent = defend_packets(&drain(&mut rx));
    assert!(
        sent.iter().any(|(m, t)| !m && t.len() == 14 && t[0] == 10),
        "an AddPDefend with the chest's 10: {sent:?}"
    );
}

/// The magical one merges `amount × equipped count` instead of the plain pump,
/// and its NECKLACE type is ordinal 4.
#[test]
fn a_worn_necklace_pumps_its_magical_bonus() {
    let (mut world, _db, _l) = world_with_dist();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    equip(&mut world, &mut rx, NECKLACE);
    push_and_rebuild(&mut world, MAGICAL_RUNE, 1);
    let types = mods(&world).magical_defence_types;
    assert_eq!(types[4], 30, "NECKLACE");
    assert_eq!(types.iter().sum::<i32>(), 30, "no earrings or rings worn");
    assert_eq!(
        mods(&world).add.get(&Stat::ArmorBonusMagicalDefence),
        Some(&30.0)
    );
    drain(&mut rx);
    crate::game_loop::character::player_info::send_defence_type_changes(&mut world, PLAYER);
    let sent = defend_packets(&drain(&mut rx));
    assert!(
        sent.iter().any(|(m, t)| *m && t.len() == 9 && t[4] == 30),
        "an AddMDefend with the necklace's 30: {sent:?}"
    );
}
