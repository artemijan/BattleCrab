use super::*;
use commons::number::ToNumber;

use crate::game_loop::commerce::crafting;
use data::item_data::SLOT_R_HAND;
use data::item_data::kinds::{ItemHandler, ItemKind};
use data::item_data::template::ItemTemplate;
use data::model::components::commerce::RecipeBook;
use data::model::components::skills::SkillBook;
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
        name: name.into(),
        is_stackable: stackable,
        price: 10,
        handler,
        ..gear(item_id, ItemKind::Etc, 0)
    }
}

fn weapon_template(item_id: i32, name: &str) -> ItemTemplate {
    ItemTemplate {
        name: name.into(),
        price: 10,
        ..gear(item_id, ItemKind::Weapon, SLOT_R_HAND)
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

/// The bare entry, level 1: no stats are pumped.
fn put_in_book(world: &mut World, oid: i32, skill_id: i32) {
    world.comp_mut::<SkillBook>(oid).0.insert(skill_id, 1);
}

/// Using a recipe item registers it and consumes the item. Without the craft
/// skill it is refused: no book change, and the item stays.
#[test]
fn a_recipe_item_is_learned_with_the_craft_skill_only() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    give_item(&mut world, 3001, 9001, RECIPE_ITEM, 1);
    drain(&mut rx);

    use_item(&mut world, 9001);
    assert!(
        world.comp::<RecipeBook>(3001).dwarven.is_empty(),
        "not registered"
    );
    assert_eq!(world.bag(3001).count_of(RECIPE_ITEM), 1, "recipe item kept");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THE_RECIPE_CANNOT_BE_REGISTERED_YOU_DO_NOT_HAVE_THE_ABILITY_TO_CREATE_ITEMS
    ));

    put_in_book(&mut world, 3001, 172); // Create Dwarven
    use_item(&mut world, 9001);
    assert_eq!(
        world.comp::<RecipeBook>(3001).dwarven,
        [RECIPE_LIST],
        "recipe registered"
    );
    assert_eq!(
        world.bag(3001).count_of(RECIPE_ITEM),
        0,
        "recipe item consumed"
    );
    assert!(
        has_sm(&drain(&mut rx), server_packets::sm_ids::S1_HAS_BEEN_ADDED),
        "S1_HAS_BEEN_ADDED sent"
    );
}

/// A player able to craft `recipe_id`, with material for five tries.
fn self_crafter(world: &mut World, recipe_id: i32) -> UnboundedReceiver<bytes::Bytes> {
    self_crafter_with(world, recipe_id, 10)
}

fn self_crafter_with(
    world: &mut World,
    recipe_id: i32,
    materials: i64,
) -> UnboundedReceiver<bytes::Bytes> {
    install_fixtures(world);
    let rx = ingame_caster(world, 1, 3001, 0, 0);
    put_in_book(world, 3001, 172);
    world.comp_mut::<RecipeBook>(3001).dwarven.push(recipe_id);
    give_item(world, 3001, 9001, MATERIAL, materials);
    rx
}

/// Client 1 opens a manufacture store with these (recipe, cost) lines.
fn open_workshop(world: &mut World, lines: &[(i32, i64)]) {
    let lines = lines
        .iter()
        .map(|&(recipe_id, cost)| cp::commerce::ManufactureLine { recipe_id, cost })
        .collect();
    crafting::handle_list_set(world, 1, Some(lines));
}

/// What one self-craft takes, makes and says. A missing material aborts before
/// anything is consumed; a failed roll consumes all the same; and
/// `getRandomProduct` draws one product from the group by chance: a draw of 60
/// walks past the first item's 50 and lands on the second.
#[test]
fn a_self_craft_takes_materials_and_mp_and_makes_one_product() {
    use server_packets::sm_ids;
    struct Case {
        label: &'static str,
        recipe: i32,
        materials: i64,
        /// Lady Luck, success, crafting critical, then the product.
        rolls: &'static [i32],
        made: [i64; 2],
        materials_left: i64,
        mp: f64,
        /// The byte of `RecipeItemMakeInfo`, sent only after a craft.
        result: Option<u8>,
        said: i16,
    }
    let cases = [
        Case {
            label: "success",
            recipe: RECIPE_LIST,
            materials: 10,
            rolls: &[999_999, 0, 99, 0],
            made: [1, 0],
            materials_left: 8,
            mp: 30.0,
            result: Some(1),
            said: sm_ids::YOU_HAVE_OBTAINED_S1,
        },
        Case {
            label: "one material short",
            recipe: RECIPE_LIST,
            materials: 1,
            rolls: &[],
            made: [0, 0],
            materials_left: 1,
            mp: 0.0,
            result: None,
            said: sm_ids::YOU_NEED_S2_MORE_S1_S,
        },
        Case {
            label: "a failed roll",
            recipe: RECIPE_LIST_FAIL,
            materials: 10,
            rolls: &[999_999, 99],
            made: [0, 0],
            materials_left: 8,
            mp: 30.0,
            result: Some(0),
            said: sm_ids::YOU_FAILED_AT_MIXING_THE_ITEM,
        },
        Case {
            label: "the second of the product group",
            recipe: RECIPE_LIST_RARE,
            materials: 10,
            rolls: &[999_999, 0, 99, 60],
            made: [0, 1],
            materials_left: 8,
            mp: 30.0,
            result: Some(1),
            said: sm_ids::YOU_HAVE_OBTAINED_S1,
        },
    ];
    for c in cases {
        let label = c.label;
        let (mut world, ..) = cast_test_world();
        let mut rx = self_crafter_with(&mut world, c.recipe, c.materials);
        let mp0 = mp_of(&world, 3001);
        world.force_rolls(c.rolls.iter().copied());
        drain(&mut rx);

        crafting::handle_make_self(&mut world, 1, c.recipe, &[]);

        let inv = world.bag(3001);
        let made = [PRODUCT, RARE_PRODUCT].map(|id| inv.count_of(id));
        assert_eq!(made, c.made, "{label}: products");
        assert_eq!(
            inv.count_of(MATERIAL),
            c.materials_left,
            "{label}: materials"
        );
        assert_eq!(mp0 - mp_of(&world, 3001), c.mp, "{label}: MP");
        let out = drain(&mut rx);
        let result = out
            .iter()
            .find(|p| p[0] == server_packets::opcodes::RECIPE_ITEM_MAKE_INFO)
            .map(|p| p[17]);
        assert_eq!(result, c.result, "{label}: RecipeItemMakeInfo");
        assert!(has_sm(&out, c.said), "{label}: message");
    }
}

/// `addItem`'s over-capacity drop: a product that leaves the bag past its
/// slot limit lands on the ground.
#[test]
fn a_product_into_a_full_bag_is_dropped() {
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    let used = world
        .bag(3001)
        .non_quest_size(&world.data.item_data)
        .to_i32();
    world.cfg.character.inventory_max_no_dwarf = used;
    world.cfg.character.inventory_max_dwarf = used;
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[]);

    let inv = world.bag(3001);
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

/// Manufacture store end-to-end: a customer buys a craft from another player's
/// store — product + materials on the customer, adena to the manufacturer, MP
/// off the manufacturer.
#[test]
fn manufacture_store_craft_for_customer() {
    let (mut world, ..) = cast_test_world();
    install_fixtures(&mut world);
    let mut m_rx = ingame_caster(&mut world, 1, 3001, 0, 0); // manufacturer
    let mut c_rx = ingame_caster(&mut world, 2, 3002, 20, 0); // customer nearby
    put_in_book(&mut world, 3001, 172);
    world.comp_mut::<RecipeBook>(3001).dwarven.push(RECIPE_LIST);
    give_item(&mut world, 3002, 9101, MATERIAL, 10); // customer holds materials
    give_item(&mut world, 3002, 9102, 57, 5000); // customer adena
    let mp0 = mp_of(&world, 3001);

    // Manufacturer opens a store selling the craft at 1000 adena.
    open_workshop(&mut world, &[(RECIPE_LIST, 1000)]);
    assert!(crafting::is_manufacture_owner(&world, 3001), "store active");
    drain(&mut m_rx);
    drain(&mut c_rx);

    crafting::handle_shop_make_item(&mut world, 2, &shop_request(3001, RECIPE_LIST, 1000));

    let cust = world.bag(3002);
    assert_eq!(cust.count_of(PRODUCT), 1, "product delivered to customer");
    assert_eq!(cust.count_of(MATERIAL), 8, "customer materials consumed");
    assert_eq!(cust.adena(), 4000, "customer paid 1000 adena");
    assert_eq!(world.bag(3001).adena(), 1000, "manufacturer received fee");
    assert!(
        world.unsaved_moves.take(3001).contains(&3002),
        "saved together"
    );
    assert_eq!(mp_of(&world, 3001), mp0 - 30.0, "manufacturer MP consumed");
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
    put_in_book(&mut world, 3001, 172);
    world.comp_mut::<RecipeBook>(3001).dwarven.push(RECIPE_LIST);
    give_item(&mut world, 3002, 9101, MATERIAL, 10);
    give_item(&mut world, 3002, 9102, 57, 5000);
    open_workshop(&mut world, &[(RECIPE_LIST, 1000)]);

    crafting::handle_shop_make_item(&mut world, 2, &shop_request(3001, RECIPE_LIST, 900));

    let cust = world.bag(3002);
    assert_eq!(cust.count_of(PRODUCT), 0);
    assert_eq!(cust.count_of(MATERIAL), 10);
    assert_eq!(cust.adena(), 5000);
}

/// `CRAFTING_CRITICAL` (Crafting Mastery) gives a successful craft's product
/// twice.
#[test]
fn a_crafting_critical_doubles_the_product() {
    use data::model::components::stats::StatModifiers;
    let (mut world, ..) = cast_test_world();
    let mut rx = self_crafter(&mut world, RECIPE_LIST);
    world
        .comp_mut::<StatModifiers>(3001)
        .add
        .insert(data::model::stats::Stat::CraftingCritical, 5.4);
    // No luck, success, critical (5.4 > 5), product.
    world.force_rolls([999_999, 0, 5, 0]);
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[]);

    let inv = world.bag(3001);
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
    use data::model::components::stats::BaseStats;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = data::dist::skills_owned();
    let mut rx = self_crafter(&mut world, RECIPE_LIST_FAIL);
    world.comp_mut::<BaseStats>(3001).luc = 10;
    // Lucky (0 < 3.448), then the critical roll and the product draw.
    world.force_rolls([0, 99, 0]);
    drain(&mut rx);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_FAIL, &[]);

    let inv = world.bag(3001);
    assert_eq!(inv.count_of(PRODUCT), 1, "0% recipe, crafted anyway");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::LADY_LUCK_SMILES_UPON_YOU
    ));
    advance_ticks(&mut world, 2); // the clover's trigger cast lands

    // MP back up first: the 30 left is not more than the 30 the recipe takes.
    world.vitals_mut(3001).cur_mp = 100.0;
    world.force_rolls([0, 99, 0]);
    crafting::handle_make_self(&mut world, 1, RECIPE_LIST_FAIL, &[]);
    let inv = world.bag(3001);
    assert_eq!(inv.count_of(PRODUCT), 2, "lucky again within the 1.5 s");

    // An unlucky roll fails as the recipe says.
    world.vitals_mut(3001).cur_mp = 100.0;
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
    open_workshop(&mut world, &[(RECIPE_LIST, 0)]);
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
    put_in_book(&mut world, 3001, 172); // Create Dwarven
    give_item(&mut world, 3001, 9001, RECIPE_ITEM, 1);

    // Fill the book to the config base limit with unrelated ids.
    let base = world.cfg.character.dwarf_recipe_limit;
    world.comp_mut::<RecipeBook>(3001).dwarven = (100..100 + base).collect();
    drain(&mut rx);

    use_item(&mut world, 9001);
    assert!(
        !world
            .comp::<RecipeBook>(3001)
            .dwarven
            .contains(&RECIPE_LIST),
        "refused at the base limit"
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::UP_TO_S1_RECIPES_CAN_BE_REGISTERED
    ));

    // Learn Expand Dwarven Craft lvl1 (+6, real dist data) and retry.
    put_in_book(&mut world, 3001, 1368);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(&mut world, 3001);
    give_item(&mut world, 3001, 9002, RECIPE_ITEM, 1);
    drain(&mut rx);

    use_item(&mut world, 9002);
    assert!(
        world
            .comp::<RecipeBook>(3001)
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

        world.comp_mut::<SkillBook>(OID).0.insert(skill_id, 1);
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
    world.player_mut(OID).clan_id = 77;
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
        let p = world.player_mut(OID);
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
    world.player_mut(OID).cursed_weapon_equipped_id = 8190;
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

/// The `RecipeShopManageList` in `out`: its type field, the book's recipe ids
/// and the shop list's recipe ids.
fn manage_list(out: &[Vec<u8>]) -> (i32, Vec<i32>, Vec<i32>) {
    let p = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::RECIPE_SHOP_MANAGE_LIST)
        .expect("a RecipeShopManageList");
    let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let kind = int(9);
    let recipes = usize::try_from(int(13)).unwrap();
    let book = (0..recipes).map(|i| int(17 + i * 8)).collect();
    let shop_at = 17 + recipes * 8;
    let shop = (0..usize::try_from(int(shop_at)).unwrap())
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
    open_workshop(&mut world, &[(RECIPE_LIST, 1000)]);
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
        .comp_mut::<RecipeBook>(3001)
        .common
        .push(RECIPE_LIST_COMMON);
    open_workshop(
        &mut world,
        &[(RECIPE_LIST, 1000), (RECIPE_LIST_COMMON, 500)],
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

    world.vitals_mut(3001).dead = true;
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
        .comp_mut::<RecipeBook>(3001)
        .common
        .push(RECIPE_LIST_COMMON);
    open_workshop(&mut world, &[(RECIPE_LIST_COMMON, 500)]);
    drain(&mut rx);

    crafting::open_manage(&mut world, 1);

    let (kind, book, shop) = manage_list(&drain(&mut rx));
    assert_eq!(kind, 0);
    assert_eq!(book, vec![RECIPE_LIST_COMMON]);
    assert!(shop.is_empty(), "common lines are filtered out");
}

/// **`RequestRecipeShopManagePrev` (0xC0) re-opens the seller's list**: the
/// browse window's back button. Java reads the customer's target. None, or one
/// beyond 250 units, is refused with `ActionFailed`, not answered with an empty
/// window; a target with no shop is answered with an empty
/// `RecipeShopSellList`.
#[test]
fn the_manufacture_back_button_resends_the_targets_list() {
    let (mut world, ..) = cast_test_world();
    let _near = self_crafter(&mut world, RECIPE_LIST);
    let _far = ingame_caster(&mut world, 3, 3003, 251, 0);
    let mut c_rx = ingame_caster(&mut world, 2, 3002, 0, 0);
    // The number of lines in the list sent, or `None` for a refusal.
    let mut back = |world: &mut World| {
        drain(&mut c_rx);
        on_packet(world, 2, &[cop::REQUEST_RECIPE_SHOP_MANAGE_PREV]);
        let out = drain(&mut c_rx);
        let list = out
            .iter()
            .find(|p| p[0] == server_packets::opcodes::RECIPE_SHOP_SELL_LIST)
            .map(|p| i32::from_le_bytes(p[21..25].try_into().unwrap()));
        assert_eq!(
            has_opcode(&out, server_packets::opcodes::ACTION_FAIL),
            list.is_none(),
            "a refused click is answered"
        );
        list
    };

    assert_eq!(back(&mut world), None, "no target");
    world.objects.add_components(&3002, TargetRef(Some(3003)));
    assert_eq!(back(&mut world), None, "251 away");
    world.objects.add_components(&3002, TargetRef(Some(3001)));
    assert_eq!(back(&mut world), Some(0), "no shop: an empty list");
    open_workshop(&mut world, &[(RECIPE_LIST, 1000)]);
    assert_eq!(back(&mut world), Some(1), "the shop's one line");
}

/// Destroying a negative count added to the offered stack.
#[test]
fn a_negative_offering_is_refused() {
    let (mut world, ..) = cast_test_world();
    let _rx = self_crafter(&mut world, RECIPE_LIST);
    let takes_offerings = RecipeHolder {
        max_offering: 100,
        max_offering_bonus: 10.0,
        ..recipe(RECIPE_LIST, 100, vec![product(PRODUCT, 100.0)])
    };
    world.data.recipes.insert_for_test(takes_offerings);

    crafting::handle_make_self(&mut world, 1, RECIPE_LIST, &[(9001, -5)]);

    assert_eq!(world.bag(3001).count_of(MATERIAL), 10);
    assert_eq!(world.bag(3001).count_of(PRODUCT), 0);
}
