//! `Disarm`, from the Essence branch.
//!
//! Disarm (485) takes the right-hand weapon off for the buff's length;
//! `DISARMED` makes `UseItem` refuse a weapon or shield, and the weapon goes
//! back on when the buff ends.

use super::*;
use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::{SLOT_L_HAND, SLOT_R_HAND};
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::model::skill::effects::SkillEffect;
use commons::network::PacketWriter;

const PLAYER: i32 = 3001;
const CID: u32 = 1;
const OTHER: i32 = 3002;
const DISARM: i32 = 485;

fn worn(world: &World, slot: PaperdollSlot) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .paperdoll_object_id(slot)
}

fn use_item(world: &mut World, object_id: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0);
    crate::game_loop::items::handle_use_item(world, CID, &w.into_bytes());
}

#[test]
fn disarm_takes_the_weapon_for_the_buff() {
    use super::skill_shield_tests::gear;
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _other = ingame_caster(&mut world, 2, OTHER, 50, 0);
    world
        .data
        .item_data
        .insert_for_test(gear(7701, ItemKind::Weapon, SLOT_R_HAND));
    world
        .data
        .item_data
        .insert_for_test(gear(7700, ItemKind::Armor, SLOT_L_HAND));
    let weapon = grant_and_equip(&mut world, PLAYER, CID, 7701);
    let shield = grant_and_equip(&mut world, PLAYER, CID, 7700);
    assert_eq!(worn(&world, PaperdollSlot::RHand), weapon);

    let disarm = dist::skills().get(DISARM, 1).unwrap().clone();
    assert!(
        disarm
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Disarm))
    );
    world.data.skill_data.insert_for_test(disarm.clone());
    // Disarm has an `activateRate`: pin the landing roll.
    world.force_rolls([0; 8]);
    effects::apply_continuous_effects(&mut world, OTHER, PLAYER, &disarm, None);
    assert_eq!(worn(&world, PaperdollSlot::RHand), 0);
    assert_eq!(worn(&world, PaperdollSlot::LHand), shield);

    drain(&mut rx);
    use_item(&mut world, weapon);
    assert_eq!(
        worn(&world, PaperdollSlot::RHand),
        0,
        "refused while disarmed"
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM
    ));

    effects::handle_buff_expire(&mut world, PLAYER, DISARM);
    assert_eq!(worn(&world, PaperdollSlot::RHand), weapon, "back on");
}
