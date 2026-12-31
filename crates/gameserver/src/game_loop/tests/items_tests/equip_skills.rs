use super::*;
use data::model::components::skills::OptionSkills;

const WEIGHT_LOSS_RING: i32 = 9899;
const STEALTH_RING: i32 = 9900;
const BEC_DE_CORBIN: i32 = 94;
const MAPHRS_SHIRT: i32 = 23307;

const PLAYER: i32 = 8910;

fn world_with_dist() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.id_pool = 0x4900_0000..0x4900_0200;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.player_mut(PLAYER).entered_world = true;
    (world, rx)
}

fn give(world: &mut World, item_id: i32) -> i32 {
    inventory::add_inventory_item(world, PLAYER, item_id, 1).unwrap();
    world
        .bag(PLAYER)
        .items()
        .iter()
        .filter(|i| i.item_id == item_id)
        .map(|i| i.object_id)
        .max()
        .unwrap()
}

fn granted(world: &World, skill_id: i32) -> Option<i32> {
    world.comp::<OptionSkills>(PLAYER).0.get(&skill_id).copied()
}

fn set_enchant(world: &mut World, item_oid: i32, level: i32) {
    world.bag_mut(PLAYER).set_item_enchant(item_oid, level);
}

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

#[test]
fn over_grade_gear_still_gets_its_passives() {
    let (mut world, _rx) = world_with_dist();
    let weapon = give(&mut world, BEC_DE_CORBIN);
    items::use_equipable_item(&mut world, 1, PLAYER, weapon);
    assert!(world.bag(PLAYER).paperdoll_slot_of(weapon).is_some());
    assert_eq!(granted(&world, 3599), Some(1));
}

#[test]
fn an_active_item_skill_starts_on_reuse() {
    let (mut world, _rx) = world_with_dist();
    let ring = give(&mut world, STEALTH_RING);
    items::use_equipable_item(&mut world, 1, PLAYER, ring);
    assert_eq!(granted(&world, 3407), Some(1));

    let skill = world.data.skill_data.get(3407, 1).unwrap().clone();
    let reuse = world
        .objects
        .get_component::<data::model::components::skills::Reuses>(&PLAYER)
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
            .get_component::<data::model::components::skills::DisabledSkills>(&PLAYER)
            .is_some_and(|d| d.0.contains_key(&skill.reuse_key())),
        "the equip delay locks it too"
    );
}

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

#[test]
fn enter_world_gives_worn_gear_its_passives_back() {
    let (mut world, _rx) = world_with_dist();
    let ring = give(&mut world, WEIGHT_LOSS_RING);
    let weapon = give(&mut world, BEC_DE_CORBIN);
    items::use_equipable_item(&mut world, 1, PLAYER, ring);
    items::use_equipable_item(&mut world, 1, PLAYER, weapon);
    world.comp_mut::<OptionSkills>(PLAYER).0.clear();

    crate::game_loop::items::item_skills::apply_at_enter_world(&mut world, PLAYER);
    assert_eq!(granted(&world, 3406), Some(1));
    assert_eq!(
        granted(&world, 3599),
        Some(1),
        "the passive of a C-grade weapon"
    );
}

#[test]
fn a_charm_summons_its_agathion_while_worn() {
    use data::model::components::stats::StatModifiers;
    use data::model::stats::Stat;

    const VIRGO_CHARM: i32 = 48048;
    let (mut world, mut rx) = world_with_dist();
    world
        .comp_mut::<StatModifiers>(PLAYER)
        .add
        .insert(Stat::AgathionSlots, 1.0);
    let charm = give(&mut world, VIRGO_CHARM);
    let agathion = |world: &World| world.player(PLAYER).agathion_id;
    drain(&mut rx);

    items::use_equipable_item(&mut world, 1, PLAYER, charm);
    assert_eq!(agathion(&world), 13553);
    let cubic_info = |packets: &[Vec<u8>]| {
        packets.iter().any(|p| {
            p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]])
                    == network::server_packets::opcodes::EX_USER_INFO_CUBIC
        })
    };
    assert!(cubic_info(&drain(&mut rx)), "ExUserInfoCubic to the owner");

    items::use_equipable_item(&mut world, 1, PLAYER, charm);
    assert_eq!(agathion(&world), 0, "Release Seal on unequip");
}
