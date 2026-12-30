use super::*;

use crate::game_loop::commerce::crafting;
use data::item_data::SLOT_R_HAND;
use data::item_data::kinds::{CrystalType, EtcItemType, ItemHandler, ItemKind};
use data::item_data::template::ItemTemplate;
use data::model::components::commerce::RecipeBook;
use data::model::components::skills::SkillBook;
use data::model::inventory::Inventory;
use data::recipe_data::{RecipeHolder, RecipeProduct};

const MATERIAL: i32 = 1869; // Iron Ore (stackable)
const PRODUCT: i32 = 3; // Broadsword (weapon)
const RECIPE_ITEM: i32 = 1786; // "Recipe: Broadsword" etc item
const RECIPE_LIST: i32 = 2; // dwarven, 100% success
const RECIPE_LIST_FAIL: i32 = 20; // dwarven, 0% success
const RECIPE_LIST_RARE: i32 = 30; // dwarven, a two-item product group
const RARE_PRODUCT: i32 = 4;

fn etc_template(item_id: i32, name: &str, stackable: bool, handler: ItemHandler) -> ItemTemplate {
    ItemTemplate {
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        commission_item_type: data::item_data::kinds::COMMISSION_OTHER_ITEM,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        elementable: false,
        attributes: Default::default(),
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: data::item_data::kinds::ActionType::Other,
        item_id,
        name: name.into(),
        kind: ItemKind::Etc,
        body_part: 0,
        weight: 0,
        is_stackable: stackable,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 10,
        handler,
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
        enchant_options: Default::default(),
        is_appearanceable: false,
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        is_magic_weapon: false,
        is_force_equip: false,
    }
}

fn weapon_template(item_id: i32, name: &str) -> ItemTemplate {
    ItemTemplate {
        kind: ItemKind::Weapon,
        body_part: SLOT_R_HAND,
        ..etc_template(item_id, name, false, ItemHandler::None)
    }
}

fn product(item_id: i32, chance: f64) -> RecipeProduct {
    RecipeProduct {
        item_id,
        count: 1,
        chance,
    }
}

fn recipe(id: i32, success_rate: i32, product_group: Vec<RecipeProduct>) -> RecipeHolder {
    RecipeHolder {
        id,
        level: 1,
        recipe_item_id: RECIPE_ITEM,
        name: format!("mk_{id}"),
        success_rate: f64::from(success_rate),
        is_common_recipe: false,
        max_offering_bonus: 0.0,
        max_offering: 0,
        materials: vec![(MATERIAL, 2)],
        product_group,
        npc_fee: Vec::new(),
        stat_use: vec![("CUR_MP".to_string(), 30.0)],
    }
}
/// Insert the item + recipe fixtures into a `cast_test_world`, and give the
/// world a live object-id pool so crafted items can be allocated.
fn install_fixtures(world: &mut World) {
    world.id_pool = 0x4000_0000..0x4000_0100;
    world
        .data
        .item_data
        .insert_for_test(etc_template(57, "Adena", true, ItemHandler::None));
    world.data.item_data.insert_for_test(etc_template(
        MATERIAL,
        "Iron Ore",
        true,
        ItemHandler::None,
    ));
    world.data.item_data.insert_for_test(etc_template(
        RECIPE_ITEM,
        "Recipe: Broadsword",
        false,
        ItemHandler::Recipes,
    ));
    world
        .data
        .item_data
        .insert_for_test(weapon_template(PRODUCT, "Broadsword"));
    world
        .data
        .item_data
        .insert_for_test(weapon_template(RARE_PRODUCT, "Broadsword*"));
    world
        .data
        .recipes
        .insert_for_test(recipe(RECIPE_LIST, 100, vec![product(PRODUCT, 100.0)]));
    world
        .data
        .recipes
        .insert_for_test(recipe(RECIPE_LIST_FAIL, 0, vec![product(PRODUCT, 100.0)]));
    world.data.recipes.insert_for_test(recipe(
        RECIPE_LIST_RARE,
        100,
        vec![product(PRODUCT, 50.0), product(RARE_PRODUCT, 50.0)],
    ));
    // The recipe item (1786) teaches whichever list `by_recipe_item_id` resolves;
    // insert_for_test keys `by_item` by the last recipe with that recipe_item_id.
    // Re-insert the canonical teaching target so learning maps to RECIPE_LIST.
    world
        .data
        .recipes
        .insert_for_test(recipe(RECIPE_LIST, 100, vec![product(PRODUCT, 100.0)]));
}

fn learn_skill(world: &mut World, oid: i32, skill_id: i32) {
    world
        .objects
        .get_component_mut::<SkillBook>(&oid)
        .unwrap()
        .0
        .insert(skill_id, 1);
}

/// Using a recipe item registers it and consumes the item.
#[test]
fn using_recipe_item_registers_recipe() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    learn_skill(&mut world, 3001, 172); // Create Dwarven
    give_item(&mut world, 3001, 9001, RECIPE_ITEM, 1);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(9001));

    assert!(
        world
            .objects
            .get_component::<RecipeBook>(&3001)
            .unwrap()
            .dwarven
            .contains(&RECIPE_LIST),
        "recipe registered"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .count_of(RECIPE_ITEM),
        0,
        "recipe item consumed"
    );
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::S1_HAS_BEEN_ADDED),
        "S1_HAS_BEEN_ADDED sent"
    );
}

/// Learning without the craft skill is refused (no book change).
#[test]
fn learn_refused_without_craft_ability() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_item(&mut world, 3001, 9001, RECIPE_ITEM, 1);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(9001));

    assert!(
        world
            .objects
            .get_component::<RecipeBook>(&3001)
            .unwrap()
            .dwarven
            .is_empty(),
        "not registered"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .count_of(RECIPE_ITEM),
        1,
        "recipe item kept"
    );
    let out = drain(&mut rx);
    assert!(has_sm(&out, server_packets::sm_ids::THE_RECIPE_CANNOT_BE_REGISTERED_YOU_DO_NOT_HAVE_THE_ABILITY_TO_CREATE_ITEMS));
}

/// Self-craft success: materials + MP consumed, product created, make-info +
/// "obtained" message sent.
#[test]
fn self_craft_success_consumes_and_rewards() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST);
    give_item(&mut world, 3001, 9001, MATERIAL, 10);
    let mp0 = pvit(&world, 3001).cur_mp;
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 1, "product crafted");
    assert_eq!(inv.count_of(MATERIAL), 8, "2 materials consumed");
    assert_eq!(pvit(&world, 3001).cur_mp, mp0 - 30.0, "MP consumed");
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::RECIPE_ITEM_MAKE_INFO && p[17] == 1),
        "RecipeItemMakeInfo success=1 sent"
    );
    assert!(
        has_sm(&out, server_packets::sm_ids::YOU_HAVE_OBTAINED_S1),
        "obtained message"
    );
}

/// `addItem`'s over-capacity drop: a product that leaves the bag past its
/// slot limit lands on the ground.
#[test]
fn a_product_into_a_full_bag_is_dropped() {
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    let used = world
        .objects
        .get_component::<Inventory>(&3001)
        .unwrap()
        .non_quest_size(&world.data.item_data) as i32;
    world.cfg.character.inventory_max_no_dwarf = used;
    world.cfg.character.inventory_max_dwarf = used;
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 0, "not in the bag");
    let mut grounded = false;
    world
        .objects
        .for_each_mut::<(&data::model::components::commerce::GroundItem,)>(|(g,)| {
            grounded |= g.item_id == PRODUCT;
        });
    assert!(grounded, "the product is on the ground");
    let out = drain(&mut rx);
    assert!(has_sm(&out, server_packets::sm_ids::YOU_HAVE_OBTAINED_S1));
    assert!(has_sm(&out, server_packets::sm_ids::YOU_HAVE_DROPPED_S1));
}

/// A missing material aborts before any consumption.
#[test]
fn self_craft_missing_material_aborts() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST);
    give_item(&mut world, 3001, 9001, MATERIAL, 1); // need 2, only 1
    let mp0 = pvit(&world, 3001).cur_mp;
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 0, "nothing crafted");
    assert_eq!(inv.count_of(MATERIAL), 1, "material not consumed");
    assert_eq!(pvit(&world, 3001).cur_mp, mp0, "MP not consumed");
    let out = drain(&mut rx);
    assert!(
        has_sm(&out, server_packets::sm_ids::YOU_NEED_S2_MORE_S1_S),
        "need-more message"
    );
}

/// Failure roll (0% success) still consumes materials but produces nothing.
#[test]
fn self_craft_failure_consumes_materials_no_product() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST_FAIL);
    give_item(&mut world, 3001, 9001, MATERIAL, 10);
    world.force_rolls([999_999]); // Lady Luck stays away
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_FAIL, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 0, "no product on failure");
    assert_eq!(inv.count_of(MATERIAL), 8, "materials still consumed");
    let out = drain(&mut rx);
    assert!(
        has_sm(&out, server_packets::sm_ids::YOU_FAILED_AT_MIXING_THE_ITEM),
        "mixing-failed message"
    );
}

/// `getRandomProduct`: the product is drawn from the group by chance — a draw
/// of 60 walks past the first item's 50 and lands on the second.
#[test]
fn self_craft_draws_from_the_product_group() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST_RARE);
    give_item(&mut world, 3001, 9001, MATERIAL, 10);
    // Roll order: Lady Luck, success, crafting critical, then the product.
    world.force_rolls([999_999, 0, 99, 60]);
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_RARE, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(
        inv.count_of(RARE_PRODUCT),
        1,
        "the second product was drawn"
    );
    assert_eq!(inv.count_of(PRODUCT), 0, "only one product per craft");
}

/// Manufacture store end-to-end: a customer buys a craft from another player's
/// store — product + materials on the customer, adena to the manufacturer, MP
/// off the manufacturer.
#[test]
fn manufacture_store_craft_for_customer() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut m_rx = ingame_caster(&mut world, 1, 3001, 0, 0); // manufacturer
    let mut c_rx = ingame_caster(&mut world, 2, 3002, 20, 0); // customer nearby
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST);
    give_item(&mut world, 3002, 9101, MATERIAL, 10); // customer holds materials
    give_item(&mut world, 3002, 9102, 57, 5000); // customer adena
    let mp0 = pvit(&world, 3001).cur_mp;

    // Manufacturer opens a store selling the craft at 1000 adena.
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![cp::commerce::ManufactureLine {
            recipe_id: RECIPE_LIST,
            cost: 1000,
        }]),
    );
    assert!(crafting::is_manufacture_owner(&world, 3001), "store active");
    drain(&mut m_rx);
    drain(&mut c_rx);

    crafting::handle_shop_make_item(&mut world, 2, &shop_request(3001, RECIPE_LIST, 1000));

    let cust = world.objects.get_component::<Inventory>(&3002).unwrap();
    assert_eq!(cust.count_of(PRODUCT), 1, "product delivered to customer");
    assert_eq!(cust.count_of(MATERIAL), 8, "customer materials consumed");
    assert_eq!(cust.adena(), 4000, "customer paid 1000 adena");
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&3001)
            .unwrap()
            .adena(),
        1000,
        "manufacturer received fee"
    );
    assert!(
        world.unsaved_moves.take(3001).contains(&3002),
        "saved together"
    );
    assert_eq!(
        pvit(&world, 3001).cur_mp,
        mp0 - 30.0,
        "manufacturer MP consumed"
    );
    let out = drain(&mut c_rx);
    assert!(has_sm(&out, server_packets::sm_ids::YOU_HAVE_OBTAINED_S1));
    assert!(has_sm(
        &out,
        server_packets::sm_ids::C1_CREATED_S2_AFTER_RECEIVING_S3_ADENA
    ));
    assert!(has_sm(
        &drain(&mut m_rx),
        server_packets::sm_ids::S2_HAS_BEEN_CREATED_FOR_C1_AFTER_THE_PAYMENT_OF_S3_ADENA_WAS_RECEIVED
    ));
}

fn shop_request(manufacturer: i32, recipe_id: i32, price: i64) -> cp::commerce::RecipeShopMakeItem {
    cp::commerce::RecipeShopMakeItem {
        manufacturer,
        recipe_id,
        price,
        offerings: Vec::new(),
    }
}

/// The buyer names the price they saw; a shop that changed it since refuses
/// the craft outright.
#[test]
fn a_manufacture_craft_at_a_stale_price_is_refused() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let _m_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _c_rx = ingame_caster(&mut world, 2, 3002, 20, 0);
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST);
    give_item(&mut world, 3002, 9101, MATERIAL, 10);
    give_item(&mut world, 3002, 9102, 57, 5000);
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![cp::commerce::ManufactureLine {
            recipe_id: RECIPE_LIST,
            cost: 1000,
        }]),
    );

    crafting::handle_shop_make_item(&mut world, 2, &shop_request(3001, RECIPE_LIST, 900));

    let cust = world.objects.get_component::<Inventory>(&3002).unwrap();
    assert_eq!(cust.count_of(PRODUCT), 0);
    assert_eq!(cust.count_of(MATERIAL), 10);
    assert_eq!(cust.adena(), 5000);
}

fn self_crafter(world: &mut World, recipe_id: i32) -> UnboundedReceiver<bytes::Bytes> {
    install_fixtures(world);
    let rx = ingame_caster(world, 1, 3001, 0, 0);
    learn_skill(world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(recipe_id);
    give_item(world, 3001, 9001, MATERIAL, 10);
    rx
}

/// `CRAFTING_CRITICAL` (Crafting Mastery) gives a successful craft's product
/// twice.
#[test]
fn a_crafting_critical_doubles_the_product() {
    use data::model::components::stats::StatModifiers;
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    world
        .objects
        .get_component_mut::<StatModifiers>(&3001)
        .unwrap()
        .add
        .insert(data::model::stats::Stat::CraftingCritical, 5.4);
    // No luck, success, critical (5.4 > 5), product.
    world.force_rolls([999_999, 0, 5, 0]);
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 2);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::CRAFTING_CRITICAL
    ));
}

/// Lady Luck (`tryLuck`) turns a recipe that can never succeed into a
/// success, and fires Lucky Clover. The clover's trigger cast only disables
/// it, while `tryLuck` looks for a reuse timestamp, so she can smile again
/// straight away (Java's quirk, kept).
#[test]
fn lady_luck_saves_a_hopeless_craft() {
    use data::model::components::stats::{BaseStats, Vitals};
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = data::dist::skills_owned();
    let mut rx = self_crafter(&mut world, RECIPE_LIST_FAIL);
    world
        .objects
        .get_component_mut::<BaseStats>(&3001)
        .unwrap()
        .luc = 10;
    // Lucky (0 < 3.448), then the critical roll and the product draw.
    world.force_rolls([0, 99, 0]);
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_FAIL, &[]);

    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 1, "0% recipe, crafted anyway");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::LADY_LUCK_SMILES_UPON_YOU
    ));
    advance_ticks(&mut world, 2); // the clover's trigger cast lands

    // MP back up first: the 30 left is not more than the 30 the recipe takes.
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .cur_mp = 100.0;
    world.force_rolls([0, 99, 0]);
    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_FAIL, &[]);
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert_eq!(inv.count_of(PRODUCT), 2, "lucky again within the 1.5 s");

    // An unlucky roll fails as the recipe says.
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .cur_mp = 100.0;
    world.force_rolls([999_999, 99]);
    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_FAIL, &[]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_FAILED_AT_MIXING_THE_ITEM
    ));
}

/// A manufacturer can't craft for hire past the shop's own guards: the
/// book stays closed while the workshop is open.
#[test]
fn the_recipe_book_stays_shut_while_manufacturing() {
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![cp::commerce::ManufactureLine {
            recipe_id: RECIPE_LIST,
            cost: 0,
        }]),
    );
    drain(&mut rx);

    crafting::request_book_open(&mut world, 1, true);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_MAY_NOT_ALTER_YOUR_RECIPE_BOOK_WHILE_ENGAGED_IN_MANUFACTURING
    ));
    assert!(
        !out.iter()
            .any(|p| p[0] == server_packets::opcodes::RECIPE_BOOK_ITEM_LIST)
    );
}

/// G19 `EnlargeSlot`: Expand Dwarven Craft (1368, real dist data) raises
/// `dwarf_recipe_limit` via `Stat::RecipeDwarven`. Before this slice the
/// effect fell through (unregistered `<effect name>`) and the skill did
/// nothing — a book capped at the config base stayed capped forever.
/// Learning it goes through the same `recompute_conditioned_passives` path
/// `handle_request_acquire_skill` now calls, so this also exercises that a
/// freshly learned passive contributes its stat immediately.
#[test]
fn enlarge_slot_expand_dwarven_craft_raises_recipe_limit() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    world.data.skill_data = dist::skills_owned();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    learn_skill(&mut world, 3001, 172); // Create Dwarven
    give_item(&mut world, 3001, 9001, RECIPE_ITEM, 1);

    // Fill the book to the config base limit with unrelated ids.
    let base = world.cfg.character.dwarf_recipe_limit;
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven = (100..100 + base).collect();
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert!(
        !world
            .objects
            .get_component::<RecipeBook>(&3001)
            .unwrap()
            .dwarven
            .contains(&RECIPE_LIST),
        "refused at the base limit"
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::UP_TO_S1_RECIPES_CAN_BE_REGISTERED
    ));

    // Learn Expand Dwarven Craft lvl1 (+6, real dist data) and retry.
    learn_skill(&mut world, 3001, 1368);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, 3001);
    give_item(&mut world, 3001, 9002, RECIPE_ITEM, 1);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(9002));
    assert!(
        world
            .objects
            .get_component::<RecipeBook>(&3001)
            .unwrap()
            .dwarven
            .contains(&RECIPE_LIST),
        "registered once the passive raises the limit past the book's current size"
    );
}

/// The `UserInfo` STATUS block's third byte is Salvation's
/// `getCrystallizeGrade() != ItemGrade.NONE`: Crystallize (248) sets it, and
/// Create Item (172), which Interlude also counted, no longer does. The byte
/// is read off the `Crystallize` effect of the known skill's level, so the
/// world carries the dist skills.
///
/// Rather than hard-code a byte offset into a block-structured packet, this
/// builds the same `UserInfo` twice and compares.
#[test]
fn user_info_advertises_crystallize() {
    const OID: i32 = 7401;

    let build = |world: &World| {
        let v = model::PlayerView::of(&world.objects, OID).expect("a live player");
        network::user_info::user_info(&v, &world.data, &world.cfg.character, 0)
    };

    for (skill_id, flips) in [(248, true), (172, false)] {
        let (mut world, ..) = cast_test_world();
        world.data.skill_data = data::dist::skills_owned();
        let _rx = ingame_caster(&mut world, 1, OID, 0, 0);
        let before = build(&world);

        world
            .objects
            .get_component_mut::<SkillBook>(&OID)
            .unwrap()
            .0
            .insert(skill_id, 1);
        let after = build(&world);

        assert_eq!(before.len(), after.len(), "same packet shape");
        let diffs: Vec<usize> = (0..before.len())
            .filter(|&i| before[i] != after[i])
            .collect();
        if flips {
            assert_eq!(
                diffs.len(),
                1,
                "skill {skill_id} flips one byte, got {diffs:?}"
            );
            assert_eq!((before[diffs[0]], after[diffs[0]]), (0, 1));
        } else {
            assert!(
                diffs.is_empty(),
                "skill {skill_id} changes nothing, got {diffs:?}"
            );
        }
    }
}

/// Three more `UserInfo` fields that were hard-coded 0 while the state backing
/// them existed: the **large clan crest** (mirrored onto the player like the
/// small one, because the builder cannot reach `World.clans`), the **raid-boss
/// points**, and the **cursed-weapon stage** that colours a wielder's name.
///
/// Each is read at its place in its own block, sent alone.
#[test]
fn user_info_carries_the_crest_raid_points_and_cursed_stage() {
    use data::enums::UserInfoType;
    const OID: i32 = 7402;

    // One block's body, past the packet's 14-byte header and the block's
    // own length.
    let block = |world: &World, kind: UserInfoType| -> Vec<u8> {
        let v = crate::game_loop::character::player_info::player_view(world, OID)
            .expect("a live player");
        network::user_info::user_info_of(&v, &world.data, &world.cfg.character, 0, &[kind])[16..]
            .to_vec()
    };
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, OID, 0, 0);

    // --- the large clan crest: Java `getClanCrestLargeId` shows it only for
    // a clan holding a castle or a clan hall ---
    world
        .objects
        .get_component_mut::<Player>(&OID)
        .unwrap()
        .clan_id = 77;
    world.clans.insert(77, {
        let mut c = test_clan(77, OID);
        c.crest_large_id = 0x0A0B_0C0D;
        c
    });
    // CLAN: title, pledge type, clan id, large crest.
    let clan_and_large_crest = |world: &World| {
        let body = block(world, UserInfoType::Clan);
        let mut r = commons::network::PacketReader::new(&body);
        r.read_sized_string().unwrap();
        r.read_i16().unwrap();
        (r.read_i32().unwrap(), r.read_i32().unwrap())
    };
    assert_eq!(
        clan_and_large_crest(&world),
        (77, 0),
        "no castle and no hall: the crest is held back"
    );
    world.clans.get_mut(&77).unwrap().castle_id = 3;
    assert_eq!(clan_and_large_crest(&world), (77, 0x0A0B_0C0D));

    // --- raid-boss points ---
    {
        let p = world.objects.get_component_mut::<Player>(&OID).unwrap();
        p.fame = 0x0102_0304;
        p.raidboss_points = 0x1112_1314;
    }
    // VITA_FAME: vitality points, vitality bonus, fame, raid points.
    let body = block(&world, UserInfoType::VitaFame);
    let mut r = commons::network::PacketReader::new(&body);
    r.read_i32().unwrap();
    r.read_u8().unwrap();
    assert_eq!(
        (r.read_i32(), r.read_i32()),
        (Some(0x0102_0304), Some(0x1112_1314))
    );

    // --- the cursed-weapon stage: the last byte of INVENTORY_LIMIT ---
    let stage = |world: &World| *block(world, UserInfoType::InventoryLimit).last().unwrap();
    world
        .objects
        .get_component_mut::<Player>(&OID)
        .unwrap()
        .cursed_weapon_equipped_id = 8190;
    assert_eq!(
        stage(&world),
        0,
        "an unknown cursed weapon reports no stage"
    );
    // Load the real Zariche/Akamanah definitions, then mark one wielded.
    world.data.cursed_weapons = data::CursedWeaponData::load_from(data::DIST_GAME).into();
    world.cursed_weapons = world.data.cursed_weapons.weapons.clone();
    let cw = world
        .cursed_weapons
        .iter_mut()
        .find(|c| c.item_id == 8190)
        .expect("Zariche 8190 is in the dist");
    cw.is_activated = true;
    cw.nb_kills = 12;
    cw.stage_kills = 3;
    cw.skill_max_level = 10;
    assert_eq!(stage(&world), 4, "12/3 = stage 4 (`CursedWeapon.getLevel`)");
}

/// **`RequestRecipeShopManagePrev` (0xC0) re-opens the seller's list.** The
/// browse window's back button — the customer already has the store open and
/// asks for the list again.
#[test]
fn the_manufacture_browse_back_button_resends_the_list() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let _m_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut c_rx = ingame_caster(&mut world, 2, 3002, 20, 0);
    learn_skill(&mut world, 3001, 172);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .dwarven
        .push(RECIPE_LIST);
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![cp::commerce::ManufactureLine {
            recipe_id: RECIPE_LIST,
            cost: 1000,
        }]),
    );
    // The customer is targeting the shop owner, which is what Java reads.
    world.objects.add_components(&3002, TargetRef(Some(3001)));
    drain(&mut c_rx);

    on_packet(&mut world, 2, vec![cop::REQUEST_RECIPE_SHOP_MANAGE_PREV]);

    assert!(
        has_opcode(
            &drain(&mut c_rx),
            server_packets::opcodes::RECIPE_SHOP_SELL_LIST
        ),
        "the sell list goes back out"
    );
}

/// **With no target the back button is refused**, not answered with an empty
/// window — Java's `getTarget() == null` arm sends `ActionFailed`.
#[test]
fn the_manufacture_back_button_needs_a_targeted_player() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut c_rx = ingame_caster(&mut world, 2, 3002, 20, 0);
    drain(&mut c_rx);

    on_packet(&mut world, 2, vec![cop::REQUEST_RECIPE_SHOP_MANAGE_PREV]);

    let out = drain(&mut c_rx);
    assert!(
        !has_opcode(&out, server_packets::opcodes::RECIPE_SHOP_SELL_LIST),
        "no list without a target"
    );
    assert!(
        has_opcode(&out, server_packets::opcodes::ACTION_FAIL),
        "the click is answered"
    );
}

/// The `RecipeShopManageList` in `out`: its type field, the book's recipe ids
/// and the shop list's recipe ids.
fn manage_list(out: &[Vec<u8>]) -> (i32, Vec<i32>, Vec<i32>) {
    let p = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::RECIPE_SHOP_MANAGE_LIST)
        .expect("a RecipeShopManageList");
    let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let kind = int(9);
    let recipes = int(13) as usize;
    let book = (0..recipes).map(|i| int(17 + i * 8)).collect();
    let shop_at = 17 + recipes * 8;
    let shop = (0..int(shop_at) as usize)
        .map(|i| int(shop_at + 4 + i * 16))
        .collect();
    (kind, book, shop)
}

/// A common recipe next to the dwarven fixtures.
const RECIPE_LIST_COMMON: i32 = 40;

fn install_common_recipe(world: &mut World) {
    let mut common = recipe(RECIPE_LIST_COMMON, 100, vec![product(PRODUCT, 100.0)]);
    common.is_common_recipe = true;
    world.data.recipes.insert_for_test(common);
}

/// Java keeps `_manufactureItems` after the store closes, so the setup window
/// lists the previous shop when it is opened again.
#[test]
fn the_manufacture_setup_shows_the_previous_shop() {
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![cp::commerce::ManufactureLine {
            recipe_id: RECIPE_LIST,
            cost: 1000,
        }]),
    );
    crafting::handle_manage_quit(&mut world, 1);
    assert!(
        !crafting::is_manufacture_owner(&world, 3001),
        "store closed"
    );
    drain(&mut rx);

    crafting::open_manage(&mut world, 1);

    let (kind, book, shop) = manage_list(&drain(&mut rx));
    assert_eq!(kind, 0, "the dwarven workshop");
    assert_eq!(book, vec![RECIPE_LIST]);
    assert_eq!(shop, vec![RECIPE_LIST], "the last shop is listed again");
}

/// Action 51 sends `RecipeShopManageList(player, false)`: a dwarf gets the
/// common book, type 1, and only the common lines of the last shop.
#[test]
fn general_manufacture_opens_the_common_workshop_for_a_dwarf() {
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    install_common_recipe(&mut world);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .common
        .push(RECIPE_LIST_COMMON);
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![
            cp::commerce::ManufactureLine {
                recipe_id: RECIPE_LIST,
                cost: 1000,
            },
            cp::commerce::ManufactureLine {
                recipe_id: RECIPE_LIST_COMMON,
                cost: 500,
            },
        ]),
    );
    drain(&mut rx);

    crafting::open_general_manufacture(&mut world, 1);

    assert!(
        !crafting::is_manufacture_owner(&world, 3001),
        "the open store closes"
    );
    let (kind, book, shop) = manage_list(&drain(&mut rx));
    assert_eq!(kind, 1, "the common workshop");
    assert_eq!(book, vec![RECIPE_LIST_COMMON]);
    assert_eq!(shop, vec![RECIPE_LIST_COMMON]);
}

/// Action 51 has none of `RequestRecipeShopManageList`'s refusals: an empty
/// book still opens the window. Playing dead is refused.
#[test]
fn general_manufacture_checks_only_alike_dead() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    drain(&mut rx);

    crafting::open_general_manufacture(&mut world, 1);
    let (kind, book, shop) = manage_list(&drain(&mut rx));
    assert_eq!(kind, 1);
    assert!(book.is_empty() && shop.is_empty());

    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .dead = true;
    crafting::open_general_manufacture(&mut world, 1);
    let out = drain(&mut rx);
    assert!(has_opcode(&out, server_packets::opcodes::ACTION_FAIL));
    assert!(!has_opcode(
        &out,
        server_packets::opcodes::RECIPE_SHOP_MANAGE_LIST
    ));
}

/// `RequestRecipeShopManageList` always builds `RecipeShopManageList(player,
/// true)`: without Create Item the common book is sent, but the type field
/// stays 0 and the shop list is filtered to dwarven recipes.
#[test]
fn the_manufacture_setup_without_create_item_keeps_the_dwarven_type() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    install_common_recipe(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world
        .objects
        .get_component_mut::<RecipeBook>(&3001)
        .unwrap()
        .common
        .push(RECIPE_LIST_COMMON);
    crafting::handle_list_set(
        &mut world,
        1,
        Some(vec![cp::commerce::ManufactureLine {
            recipe_id: RECIPE_LIST_COMMON,
            cost: 500,
        }]),
    );
    drain(&mut rx);

    crafting::open_manage(&mut world, 1);

    let (kind, book, shop) = manage_list(&drain(&mut rx));
    assert_eq!(kind, 0);
    assert_eq!(book, vec![RECIPE_LIST_COMMON]);
    assert!(shop.is_empty(), "common lines are filtered out");
}

/// The back button is refused beyond 250 units, and a target with no shop is
/// answered with an empty `RecipeShopSellList`.
#[test]
fn the_manufacture_back_button_checks_range_not_the_shop() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let _near = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _far = ingame_caster(&mut world, 3, 3003, 251, 0);
    let mut c_rx = ingame_caster(&mut world, 2, 3002, 0, 0);
    drain(&mut c_rx);

    world.objects.add_components(&3002, TargetRef(Some(3003)));
    on_packet(&mut world, 2, vec![cop::REQUEST_RECIPE_SHOP_MANAGE_PREV]);
    let out = drain(&mut c_rx);
    assert!(has_opcode(&out, server_packets::opcodes::ACTION_FAIL));
    assert!(!has_opcode(
        &out,
        server_packets::opcodes::RECIPE_SHOP_SELL_LIST
    ));

    world.objects.add_components(&3002, TargetRef(Some(3001)));
    on_packet(&mut world, 2, vec![cop::REQUEST_RECIPE_SHOP_MANAGE_PREV]);
    let out = drain(&mut c_rx);
    let list = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::RECIPE_SHOP_SELL_LIST)
        .expect("the list goes out without a shop");
    assert_eq!(
        i32::from_le_bytes(list[21..25].try_into().unwrap()),
        0,
        "an empty list"
    );
}
