use super::*;
use commons::number::ToNumber;
use data::item_data::kinds::{ActionType, CrystalType, EtcItemType, ItemHandler, ItemKind};
use data::item_data::template::ItemTemplate;
use data::item_data::template::TradeFlags;
use data::model::attributes::ItemAttributes;
use data::model::components::commerce::GroundItem;
use data::model::inventory::ItemAppearance;
use std::collections::BTreeMap;

pub(crate) fn item_row_at(
    object_id: i32,
    item_id: i32,
    count: i64,
    loc: &str,
    loc_data: i32,
) -> data::model::char_data::ItemRow {
    data::model::char_data::ItemRow {
        object_id,
        item_id,
        count,
        enchant_level: 0,
        loc: loc.into(),
        loc_data,
        custom_type1: 0,
        custom_type2: 0,
        mana_left: -1,
        time: 0,
        augment_mineral: 0,
        augment_option1: 0,
        augment_option2: 0,
        ensoul_options: [0; 2],
        ensoul_special_option: 0,
        appearance: ItemAppearance::default(),
        attributes: ItemAttributes::default(),
    }
}

pub(crate) fn paperdoll_row(
    object_id: i32,
    item_id: i32,
    slot: i32,
) -> data::model::char_data::ItemRow {
    item_row_at(object_id, item_id, 1, "PAPERDOLL", slot)
}

pub(crate) fn inventory_rows(inv: &Inventory) -> Vec<data::model::char_data::ItemRow> {
    inv.items()
        .iter()
        .map(|it| {
            let slot = inv.paperdoll_slot_of(it.object_id);
            item_row_at(
                it.object_id,
                it.item_id,
                it.count,
                if slot.is_some() {
                    "PAPERDOLL"
                } else {
                    "INVENTORY"
                },
                slot.map_or(0, ToNumber::to_i32),
            )
        })
        .collect()
}

pub(crate) fn item_row(
    object_id: i32,
    item_id: i32,
    count: i64,
    slot: model::inventory::PaperdollSlot,
) -> data::model::char_data::ItemRow {
    item_row_at(object_id, item_id, count, "PAPERDOLL", slot as i32)
}

pub(crate) fn give_item(world: &mut World, oid: i32, obj_id: i32, item_id: i32, count: i64) {
    let World { objects, data, .. } = world;
    objects
        .get_component_mut::<Inventory>(&oid)
        .unwrap()
        .add_item(&data.item_data, obj_id, item_id, count);
}

pub(crate) fn inv_count(world: &World, item_id: i32) -> i64 {
    let bag = world.comp_opt::<Inventory>(100);
    bag.map_or(0, |i| i.count_of(item_id))
}

pub(crate) fn insert_adena_template(world: &mut World) {
    insert_etc_item(world, 57, "Adena");
}

pub(crate) fn insert_etc_item(world: &mut World, item_id: i32, name: &str) {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id,
            name: name.into(),
            kind: data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            ..data::item_data::template::ItemTemplate::for_test()
        });
}

pub(crate) fn adena_of(world: &World, oid: i32) -> i64 {
    world.bag(oid).adena()
}

pub(crate) fn inv_item(
    world: &World,
    oid: i32,
    item_id: i32,
) -> Option<&model::inventory::ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&oid)?
        .items()
        .iter()
        .find(|it| it.item_id == item_id)
}

pub(crate) fn item_oid(world: &World, oid: i32, item_id: i32) -> i32 {
    inv_item(world, oid, item_id)
        .unwrap_or_else(|| panic!("{oid} has no item {item_id} to take an object id from"))
        .object_id
}

pub(crate) fn count_of_item(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .bag(oid)
        .items()
        .iter()
        .filter(|i| i.item_id == item_id)
        .map(|i| i.count)
        .sum()
}

pub(crate) fn add_quest_items(world: &mut World, ids: &[(i32, &str, bool)]) {
    for &(item_id, name, is_quest_item) in ids {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: data::item_data::kinds::ItemKind::Etc,
                body_part: 0,
                is_stackable: true,
                type1: 4,
                type2: if is_quest_item { 3 } else { 5 },
                is_quest_item,
                ..data::item_data::template::ItemTemplate::for_test()
            });
    }
}

pub(crate) fn add_shot_item(
    world: &mut World,
    item_id: i32,
    name: &str,
    handler: data::item_data::kinds::ItemHandler,
    default_action: data::item_data::kinds::ActionType,
) {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            default_action,
            item_id,
            name: name.into(),
            kind: data::item_data::kinds::ItemKind::Etc,
            body_part: 0,
            is_stackable: true,
            type1: 4,
            type2: 5,
            is_quest_item: false,
            handler,
            ..data::item_data::template::ItemTemplate::for_test()
        });
}

pub(crate) fn enchant_level(world: &World, owner: i32, item_oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(item_oid))
        .map(|it| it.enchant_level)
}

pub(crate) fn item_count(world: &World, player: i32, item_id: i32) -> i64 {
    world.bag(player).count_of(item_id)
}

pub(crate) fn shot_template(
    item_id: i32,
    grade: data::item_data::kinds::CrystalType,
    handler: data::item_data::kinds::ItemHandler,
    skill_id: i32,
) -> data::item_data::template::ItemTemplate {
    data::item_data::template::ItemTemplate {
        item_id,
        name: format!("shot{item_id}"),
        kind: data::item_data::kinds::ItemKind::Etc,
        crystal_type: grade,
        body_part: data::item_data::SLOT_NONE,
        is_stackable: true,
        is_quest_item: false,
        handler,
        item_skills: vec![(skill_id, 1)],
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: BTreeMap::default(),
        is_appearanceable: false,
        ..data::item_data::template::ItemTemplate::for_test()
    }
}

pub(crate) fn shot_weapon(
    world: &mut World,
    item_id: i32,
    grade: data::item_data::kinds::CrystalType,
    ss: i32,
    sps: i32,
) {
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id,
            name: format!("weapon{item_id}"),
            kind: data::item_data::kinds::ItemKind::Weapon,
            crystal_type: grade,
            body_part: data::item_data::SLOT_R_HAND,
            is_stackable: false,
            is_quest_item: false,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .item_data
        .set_weapon_shots_for_test(item_id, ss, sps);
}

pub(crate) fn grant_and_equip(
    world: &mut World,
    player_oid: i32,
    client_id: u32,
    item_id: i32,
) -> i32 {
    let oid = inventory::add_inventory_item(world, player_oid, item_id, 1).unwrap()[0];
    items::use_equipable_item(world, client_id, player_oid, oid);
    oid
}

/// Wednesday 12:00 UTC, outside the Mon/Tue 20:00-24:00 half-price window, so
/// fee assertions do not depend on when the suite runs.
pub(crate) const FULL_PRICE_CLOCK: i64 = 1_767_787_200_000;

pub(crate) fn ground_item_count(world: &World) -> usize {
    world
        .ground_item_regions
        .values()
        .map(std::vec::Vec::len)
        .sum()
}

pub(crate) fn carrying(
    player: i32,
    items: &[(i32, i64)],
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut rx) = with_dist_items(admin_world().0, player);
    world.id_pool = 0x4000_0000..0x4000_0200;
    for &(item, count) in items {
        game_loop::character::inventory::add_inventory_item(&mut world, player, item, count)
            .unwrap();
    }
    drain(&mut rx);
    (world, rx)
}

pub(crate) fn ground_items_of(world: &World, item_id: i32) -> Vec<&GroundItem> {
    let lying = world.ground_item_regions.values().flatten();
    lying
        .map(|&oid| world.comp::<GroundItem>(oid))
        .filter(|g| g.item_id == item_id)
        .collect()
}

pub(crate) fn use_item(world: &mut World, object_id: i32) {
    items::handle_use_item(world, 1, &use_item_body(object_id));
}

pub(crate) fn gear(item_id: i32, kind: ItemKind, body_part: i64) -> ItemTemplate {
    ItemTemplate {
        trade_flags: TradeFlags::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        commission_item_type: data::item_data::kinds::COMMISSION_OTHER_ITEM,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        elementable: false,
        attributes: ItemAttributes::default(),
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: ActionType::Other,
        item_id,
        name: format!("gear{item_id}"),
        kind,
        body_part,
        weight: 0,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        crystal_type: CrystalType::None,
        blessed: false,
        is_dragon_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        reduced_soulshot: 0,
        reduced_soulshot_chance: 0,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: BTreeMap::default(),
        is_appearanceable: false,
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        is_magic_weapon: false,
        is_force_equip: false,
    }
}

pub(crate) fn spent_skill_item(item_id: i32, skill_id: i32) -> ItemTemplate {
    let mut t = ItemTemplate::default();
    t.item_id = item_id;
    t.name = format!("Item {item_id}");
    t.is_stackable = true;
    t.handler = data::item_data::kinds::ItemHandler::ItemSkills;
    t.item_skills = vec![(skill_id, 1)];
    t.default_action = data::item_data::kinds::ActionType::SkillReduce;
    t.immediate_effect = true;
    t
}

pub(crate) fn insert_skill_item(world: &mut World, item_id: i32, skill_id: i32) {
    let item = spent_skill_item(item_id, skill_id);
    world.data.item_data.insert_for_test(item);
    stub_skill(world, skill_id, 1);
}

pub(crate) fn drop_on_ground(
    world: &mut World,
    item_id: i32,
    count: i64,
    (x, y, z): (i32, i32, i32),
) -> i32 {
    let source = items::ground_items::DropSource::Player;
    items::ground_items::spawn_ground_item(world, item_id, count, 0, x, y, z, 0, source)
}
