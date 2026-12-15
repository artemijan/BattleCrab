//! An equipped item's own skills — `Inventory.ItemSkillsListener` and the
//! enter-world `giveSkillsToOwner` pass.

use super::*;
use crate::model::components::skills::OptionSkills;

const WEIGHT_LOSS_RING: i32 = 9899; // NORMAL passive 3406
const STEALTH_RING: i32 = 9900; // NORMAL A2 3407, equip_reuse_delay 30 s
const BEC_DE_CORBIN: i32 = 94; // C grade, NORMAL passive 3599
const MAPHRS_SHIRT: i32 = 23307; // ON_ENCHANT 9369: lv 1 at +7/+8, lv 2 at +9/+10

const PLAYER: i32 = 8910;

fn world_with_dist() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.id_pool = 0x4900_0000..0x4900_0200;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .entered_world = true;
    (world, rx)
}

fn give(world: &mut World, item_id: i32) -> i32 {
    inventory::add_inventory_item(world, PLAYER, item_id, 1).unwrap();
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .filter(|i| i.item_id == item_id)
        .map(|i| i.object_id)
        .max()
        .unwrap()
}

fn granted(world: &World, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .unwrap()
        .0
        .get(&skill_id)
        .copied()
}

fn set_enchant(world: &mut World, item_oid: i32, level: i32) {
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_item_enchant(item_oid, level);
}

/// A `NORMAL` skill is held while the item is worn, and kept while another
/// copy of the same item still is.
#[test]
fn a_worn_item_grants_its_skill_until_the_last_copy_comes_off() {
    let (mut world, _rx) = world_with_dist();
    let first = give(&mut world, WEIGHT_LOSS_RING);
    let second = give(&mut world, WEIGHT_LOSS_RING);

    items::use_equipable_item(&mut world, 1, PLAYER, first);
    assert_eq!(granted(&world, 3406), Some(1));
    items::use_equipable_item(&mut world, 1, PLAYER, second);

    items::use_equipable_item(&mut world, 1, PLAYER, first);
    assert_eq!(
        granted(&world, 3406),
        Some(1),
        "the other ring is still worn"
    );
    items::use_equipable_item(&mut world, 1, PLAYER, second);
    assert_eq!(granted(&world, 3406), None);
}

/// Over-grade gear's listener grants nothing (`notifyEquiped` returns
/// first), but the equip's `setItemLocation(PAPERDOLL)` has already run
/// `giveSkillsToOwner`, which puts the passives on with no grade check.
#[test]
fn over_grade_gear_still_gets_its_passives() {
    let (mut world, _rx) = world_with_dist();
    let weapon = give(&mut world, BEC_DE_CORBIN);
    items::use_equipable_item(&mut world, 1, PLAYER, weapon);
    assert!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .paperdoll_slot_of(weapon)
            .is_some()
    );
    assert_eq!(granted(&world, 3599), Some(1));
}

/// An active item skill starts locked for the item's `equip_reuse_delay`,
/// then takes the skill's own reuse (or `ItemEquipActiveSkillReuse`).
#[test]
fn an_active_item_skill_starts_on_reuse() {
    let (mut world, _rx) = world_with_dist();
    let ring = give(&mut world, STEALTH_RING);
    items::use_equipable_item(&mut world, 1, PLAYER, ring);
    assert_eq!(granted(&world, 3407), Some(1));

    let skill = world.data.skill_data.get(3407, 1).unwrap().clone();
    let reuse = world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&PLAYER)
        .and_then(|r| r.0.get(&skill.reuse_key()).copied())
        .expect("a reuse entry");
    let expected = if skill.reuse_delay > 0 {
        skill.reuse_delay
    } else {
        world.cfg.character.item_equip_active_skill_reuse_ms
    };
    assert_eq!(reuse.total_ms, expected);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::skills::DisabledSkills>(&PLAYER)
            .is_some_and(|d| d.0.contains_key(&skill.reuse_key())),
        "the equip delay locks it too"
    );
}

/// `ON_ENCHANT` skills follow the item's enchant: the highest line it reaches.
#[test]
fn on_enchant_skills_follow_the_enchant_level() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give(&mut world, MAPHRS_SHIRT);

    set_enchant(&mut world, shirt, 6);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(granted(&world, 9369), None, "+6 reaches no line");
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);

    set_enchant(&mut world, shirt, 10);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(granted(&world, 9369), Some(2));

    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(granted(&world, 9369), None, "taken off");
}

/// Java's `//set<slot>` takes the item off and puts it back on, so the
/// listener sees both levels.
#[test]
fn the_admin_enchant_re_equips() {
    let (mut world, _rx) = world_with_dist();
    let shirt = give(&mut world, MAPHRS_SHIRT);
    set_enchant(&mut world, shirt, 7);
    items::use_equipable_item(&mut world, 1, PLAYER, shirt);
    assert_eq!(granted(&world, 9369), Some(1));

    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 9);
    assert_eq!(granted(&world, 9369), Some(2));
    items::reequip_at_enchant(&mut world, 1, PLAYER, shirt, 0);
    assert_eq!(granted(&world, 9369), None);
}

/// At enter-world the restore's listener pass runs with expertise `NONE`, so
/// over-grade gear only gets its passives back, through `giveSkillsToOwner`.
#[test]
fn enter_world_gives_worn_gear_its_passives_back() {
    let (mut world, _rx) = world_with_dist();
    let ring = give(&mut world, WEIGHT_LOSS_RING);
    let weapon = give(&mut world, BEC_DE_CORBIN);
    items::use_equipable_item(&mut world, 1, PLAYER, ring);
    items::use_equipable_item(&mut world, 1, PLAYER, weapon);
    world
        .objects
        .get_component_mut::<OptionSkills>(&PLAYER)
        .unwrap()
        .0
        .clear();

    crate::game_loop::items::item_skills::apply_at_enter_world(&mut world, PLAYER);
    assert_eq!(granted(&world, 3406), Some(1));
    assert_eq!(
        granted(&world, 3599),
        Some(1),
        "the passive of a C-grade weapon"
    );
}

/// A charm's `ON_EQUIP` skill summons its agathion (`SummonAgathion`), and its
/// `ON_UNEQUIP` Release Seal sends it back; the owner is told with
/// `ExUserInfoCubic`.
#[test]
fn a_charm_summons_its_agathion_while_worn() {
    use crate::model::components::stats::StatModifiers;
    use crate::model::stats::Stat;

    const VIRGO_CHARM: i32 = 48048; // ON_EQUIP 28118 → npc 13553
    let (mut world, mut rx) = world_with_dist();
    world
        .objects
        .get_component_mut::<StatModifiers>(&PLAYER)
        .unwrap()
        .add
        .insert(Stat::AgathionSlots, 1.0);
    let charm = give(&mut world, VIRGO_CHARM);
    let agathion = |world: &World| {
        world
            .objects
            .get_component::<crate::model::Player>(&PLAYER)
            .unwrap()
            .agathion_id
    };
    drain(&mut rx);

    items::use_equipable_item(&mut world, 1, PLAYER, charm);
    assert_eq!(agathion(&world), 13553);
    let cubic_info = |packets: &[Vec<u8>]| {
        packets.iter().any(|p| {
            p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]])
                    == crate::network::server_packets::opcodes::EX_USER_INFO_CUBIC
        })
    };
    assert!(cubic_info(&drain(&mut rx)), "ExUserInfoCubic to the owner");

    items::use_equipable_item(&mut world, 1, PLAYER, charm);
    assert_eq!(agathion(&world), 0, "Release Seal on unequip");
}
