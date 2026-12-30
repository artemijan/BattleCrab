//! Pet gear: wearing armour, the species gate on what it may equip, and
//! fetching a ground item into its own bag.

use super::*;

const WOLF_ARMOR: i32 = 3891;

/// Register Wolf's Hide Armor — a real chest-slot pet armour with defence.
fn register_pet_armor(world: &mut World) {
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = WOLF_ARMOR;
    t.name = "Wolf's Hide Armor".into();
    t.kind = data::item_data::kinds::ItemKind::Armor;
    t.body_part = data::item_data::SLOT_CHEST;
    // As the real 3891 declares it: the pet window refuses anything else.
    t.for_npc = true;
    world.data.item_data.insert_for_test(t);
    world
        .data
        .item_data
        .insert_stats_for_test(WOLF_ARMOR, vec![(Stat::PhysicalDefence, 31.0)]);
}

/// A pet's armour goes on its **own** paperdoll, and its defence counts.
/// Clicking a worn item takes it off again (Java `useEquippableItem`
/// toggles), and the defence goes with it.
#[test]
fn a_pet_puts_armour_on_and_off_with_its_defence() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_pet_armor(&mut world);
    let pet_oid = summoned_pet(&mut world);
    let armor = give_pet_item(&mut world, 7_600_001, WOLF_ARMOR, 1);
    let naked = pcs(&world, pet_oid).p_def;

    crate::game_loop::servitor::equip_pet_item(&mut world, OWNER, pet_oid, armor);
    assert!(pet_wears(&world, armor), "the armour is worn");
    let worn = pcs(&world, pet_oid).p_def;
    assert!(worn > naked, "and its defence counts ({naked} → {worn})");

    crate::game_loop::servitor::equip_pet_item(&mut world, OWNER, pet_oid, armor);
    assert!(!pet_wears(&world, armor), "taken off");
    assert_eq!(
        pcs(&world, pet_oid).p_def,
        naked,
        "and the defence went with it"
    );
}

/// Worn pet armour persists as `PET_EQUIP`, carried items as `PET` — and the
/// slot survives the round trip, so a pet's armour comes back **on** rather
/// than loose in its bag. This closes the deferral slice 8 left behind.
#[test]
fn pet_equipment_round_trips_through_its_own_location() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_pet_armor(&mut world);
    register_food(&mut world, 100);
    let pet_oid = summoned_pet(&mut world);
    let armor = give_pet_item(&mut world, 7_600_001, WOLF_ARMOR, 1);
    put_food_in_pet(&mut world, 3);
    crate::game_loop::servitor::equip_pet_item(&mut world, OWNER, pet_oid, armor);

    let rows = world.comp::<PetInventory>(OWNER).to_rows();
    let worn = rows
        .iter()
        .find(|r| r.item_id == WOLF_ARMOR)
        .expect("armour row");
    let carried = rows
        .iter()
        .find(|r| r.item_id == WOLF_FOOD)
        .expect("food row");
    assert_eq!(worn.loc, "PET_EQUIP", "worn gear gets its own location");
    assert_ne!(worn.loc_data, 0, "and keeps the slot it was in");
    assert_eq!(carried.loc, "PET", "carried items stay in the bag");

    // Back again.
    let restored = PetInventory::from_rows(&rows);
    assert!(
        restored.0.paperdoll_slot_of(worn.object_id).is_some(),
        "the pet's armour comes back on, not loose in its bag"
    );
}

// ---------------------------------------------------------------------------
// Reconnect resummon (slice 26)
// ---------------------------------------------------------------------------

/// **`RequestPetGetItem` (0x98) walks the pet to the item, then puts it in the
/// pet's own bag.**
///
/// The two-stage shape is the point: the order only sets the errand, and the
/// lift happens on a later think once the pet is within 36 units. A test that
/// dropped the item under the pet's feet would pass without the walk ever
/// working.
#[test]
fn a_pet_fetches_a_ground_item_into_its_own_bag() {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);

    // Adena on the floor, well out of reach.
    let item = spawn_ground_item(&mut world, 57, 100, 0, 600, 0, 0, 0, DropSource::Npc);

    let mut body = vec![cop::REQUEST_PET_GET_ITEM];
    body.extend_from_slice(&item.to_le_bytes());
    on_packet(&mut world, CID, body);

    // The errand is running and the pet stopped trailing its owner.
    assert!(
        world
            .objects
            .has_component::<model::components::summons::SummonPickup>(&pet),
        "the fetch order is pending"
    );
    assert!(
        !world.comp::<ServitorOf>(pet).following,
        "and the pet stopped following"
    );
    assert!(
        world.objects.get_component::<Movement>(&pet).is_some(),
        "it is walking to the item"
    );

    // Put the pet on top of the item and think again — now it lifts.
    {
        let p = world.position_mut(pet);
        p.x = 600;
        p.y = 0;
    }
    crate::game_loop::servitor::pet_pickup_think(&mut world, pet);

    assert!(
        !world
            .objects
            .has_component::<model::components::summons::SummonPickup>(&pet),
        "the errand is over"
    );
    assert!(
        world.comp::<ServitorOf>(pet).following,
        "and the pet trails its owner again"
    );
    assert_eq!(
        world.comp::<PetInventory>(OWNER).0.count_of(57),
        100,
        "the adena is in the pet's bag, not the owner's"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::commerce::GroundItem>(&item),
        "and off the floor"
    );
}

/// **A starving pet refuses the errand and says why.** The one guard in this
/// packet that sends a message rather than a bare `ActionFailed`.
#[test]
fn a_starving_pet_will_not_fetch() {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);
    // `isUncontrollable()` — the hunger gauge at zero.
    world.comp_mut::<PetOf>(pet).fed = 0;
    let item = spawn_ground_item(&mut world, 57, 100, 0, 10, 0, 0, 0, DropSource::Npc);
    drain(&mut rx);

    let mut body = vec![cop::REQUEST_PET_GET_ITEM];
    body.extend_from_slice(&item.to_le_bytes());
    on_packet(&mut world, CID, body);

    assert!(
        !world
            .objects
            .has_component::<model::components::summons::SummonPickup>(&pet),
        "no errand was taken"
    );
    assert!(
        has_sm(
            &drain(&mut rx),
            server_packets::sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET
        ),
        "and the owner is told why"
    );
}

// ---------------------------------------------------------------------------
// Item conditions on the pet window (`ItemTemplate.checkCondition` with the
// **pet** as the effector).
// ---------------------------------------------------------------------------

/// A pet armour gated on a category, the way every real one is.
fn register_gated_pet_armor(world: &mut World, category: &str) {
    use data::item_cond::{Cond, CondMessage, ItemCondition};
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = WOLF_ARMOR;
    t.name = "Gated Hide Armor".into();
    t.kind = data::item_data::kinds::ItemKind::Armor;
    t.body_part = data::item_data::SLOT_CHEST;
    t.for_npc = true;
    t.pre_conditions = vec![ItemCondition {
        node: Cond::CategoryType(vec![category.to_string()]),
        message: CondMessage::Sm {
            id: 1518,
            add_name: false,
        },
    }];
    world.data.item_data.insert_for_test(t);
}

fn pet_use_item(world: &mut World, item_object_id: i32) {
    crate::game_loop::servitor::handle_pet_use_item(world, CID, &item_object_id.to_le_bytes());
}

fn pet_wears(world: &World, item_object_id: i32) -> bool {
    world
        .comp::<PetInventory>(OWNER)
        .0
        .paperdoll_slot_of(item_object_id)
        .is_some()
}

/// What `RequestPetUseItem.useItem` puts on a pet. `for_npc` is Java's
/// **first** gate (508 items declare it); an equippable item with **no**
/// conditions is refused too, as pet gear is defined by being gated (else the
/// pet window would wear a player's helmet). `ConditionCategoryType` reads
/// `Creature.getId()`, for a summon its **npc** id, not the owner's class: the
/// mechanism behind `categoryType="STRIDER"` on a saddle. A refused summon
/// gets its own line, not the block's message.
#[test]
fn pet_gear_must_be_for_npc_gated_and_of_the_pets_species() {
    let cases: [(&str, bool, bool, &[i32], bool); 4] = [
        ("no <cond>", false, true, &[WOLF_NPC], false),
        ("not for_npc", true, false, &[WOLF_NPC], false),
        ("the wrong species", true, true, &[], false),
        ("the right species", true, true, &[WOLF_NPC], true),
    ];
    for (case, gated, for_npc, striders, worn) in cases {
        let (mut world, _db, _l) = servitor_world();
        let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
        if gated {
            register_gated_pet_armor(&mut world, "STRIDER_GROUP");
        } else {
            register_pet_armor(&mut world);
        }
        let mut t = world.data.item_data.get(WOLF_ARMOR).unwrap().clone();
        t.for_npc = for_npc;
        world.data.item_data.insert_for_test(t);
        world
            .data
            .categories
            .insert_for_test("STRIDER_GROUP", striders);
        summoned_pet(&mut world);
        let armor = give_pet_item(&mut world, 7_600_001, WOLF_ARMOR, 1);
        drain(&mut rx);

        pet_use_item(&mut world, armor);
        assert_eq!(pet_wears(&world, armor), worn, "{case}");
        assert_eq!(
            has_system_message(
                &drain(&mut rx),
                server_packets::sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM
            ),
            !worn,
            "{case}"
        );
    }
}

/// `PetInventory.restore`'s "check for equipped items from other pets": the
/// owner keeps one item store, so gear worn by the last pet is re-judged
/// against the one being summoned now.
#[test]
fn a_summoned_pet_sheds_gear_that_belonged_to_another_species() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_gated_pet_armor(&mut world, "STRIDER_GROUP");
    world
        .data
        .categories
        .insert_for_test("STRIDER_GROUP", &[WOLF_NPC]);
    let pet_oid = summoned_pet(&mut world);
    let armor = give_pet_item(&mut world, 7_600_001, WOLF_ARMOR, 1);
    crate::game_loop::servitor::equip_pet_item(&mut world, OWNER, pet_oid, armor);
    assert!(pet_wears(&world, armor), "worn while the species matched");

    // The wolf stops being a strider — as it would be by putting the saddle on
    // a wolf after a strider took it off — and is summoned again.
    unsummon(&mut world, pet_oid);
    world.data.categories.insert_for_test("STRIDER_GROUP", &[]);
    let collar = crate::game_loop::servitor::active_pet_collar(&world, OWNER)
        .or_else(|| world.bag(OWNER).items().first().map(|i| i.object_id))
        .expect("collar");
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).expect("re-summoned");

    assert!(
        !pet_wears(&world, armor),
        "the saddle came off at summon time"
    );
}

/// `RequestPetUseItem.useItem`: `YOUR_PET_PUT_ON_S1` / `YOUR_PET_TOOK_OFF_S1`.
#[test]
fn equipping_through_the_pet_window_says_so() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_gated_pet_armor(&mut world, "WOLF_GROUP");
    world
        .data
        .categories
        .insert_for_test("WOLF_GROUP", &[WOLF_NPC]);
    let _pet = summoned_pet(&mut world);
    let armor = give_pet_item(&mut world, 7_600_001, WOLF_ARMOR, 1);
    drain(&mut rx);

    pet_use_item(&mut world, armor);
    assert!(pet_wears(&world, armor));
    let put_on = server_packets::system_message_with(
        server_packets::sm_ids::YOUR_PET_PUT_ON_S1,
        &[server_packets::SmParam::ItemName(WOLF_ARMOR)],
    );
    assert!(drain(&mut rx).contains(&put_on));

    pet_use_item(&mut world, armor);
    assert!(!pet_wears(&world, armor));
    let took_off = server_packets::system_message_with(
        server_packets::sm_ids::YOUR_PET_TOOK_OFF_S1,
        &[server_packets::SmParam::ItemName(WOLF_ARMOR)],
    );
    assert!(drain(&mut rx).contains(&took_off));
}

/// Drop `count` of `item_id` under the pet and have it lift the item.
fn pet_lifts(world: &mut World, pet: i32, item_id: i32, count: i64, enchant: i32) -> i32 {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};
    let at = *world.position(pet);
    let item = spawn_ground_item(
        world,
        item_id,
        count,
        enchant,
        at.x,
        at.y,
        at.z,
        0,
        DropSource::Npc,
    );
    let mut body = vec![cop::REQUEST_PET_GET_ITEM];
    body.extend_from_slice(&item.to_le_bytes());
    on_packet(world, CID, body);
    item
}

/// `Pet.doPickupItem`'s four messages: Adena, an enchanted item, a stack and
/// a single item.
#[test]
fn a_pet_pickup_names_what_it_lifted() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);
    use server_packets::{SmParam, sm_ids, system_message_with};

    drain(&mut rx);
    pet_lifts(&mut world, pet, 57, 100, 0);
    assert!(drain(&mut rx).contains(&system_message_with(
        sm_ids::YOUR_PET_PICKED_UP_S1_ADENA,
        &[SmParam::Long(100)]
    )));

    pet_lifts(&mut world, pet, 3891, 1, 3);
    assert!(drain(&mut rx).contains(&system_message_with(
        sm_ids::YOUR_PET_PICKED_UP_S1_S2,
        &[SmParam::Int(3), SmParam::ItemName(3891)]
    )));
    assert_eq!(
        world
            .comp::<PetInventory>(OWNER)
            .0
            .first_of_item(3891)
            .unwrap()
            .enchant_level,
        3,
        "the enchant reaches the pet's bag"
    );

    pet_lifts(&mut world, pet, 1061, 5, 0);
    assert!(drain(&mut rx).contains(&system_message_with(
        sm_ids::YOUR_PET_PICKED_UP_S2_S1_S,
        &[SmParam::Long(5), SmParam::ItemName(1061)]
    )));

    pet_lifts(&mut world, pet, 1062, 1, 0);
    assert!(drain(&mut rx).contains(&system_message_with(
        sm_ids::YOUR_PET_PICKED_UP_S1,
        &[SmParam::ItemName(1062)]
    )));
}

/// In a party that is not finders-keepers the lifted item goes to
/// `Party.distributeItem`, not the pet's bag.
#[test]
fn a_pet_pickup_in_a_sharing_party_is_distributed() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mate = OWNER + 5;
    let _rx2 = ingame_caster(&mut world, CID + 5, mate, 20, 0);
    let pet = plain_wolf(&mut world);
    make_party(&mut world, &[OWNER, mate], LootRule::Random);

    // An even pile: `distributeAdena` rolls only for a remainder.
    pet_lifts(&mut world, pet, 57, 100, 0);

    assert_eq!(
        world.comp::<PetInventory>(OWNER).0.count_of(57),
        0,
        "nothing went into the pet's bag"
    );
    let adena = |oid: i32| world.bag(oid).count_of(57);
    assert_eq!((adena(OWNER), adena(mate)), (50, 50));
}

/// A pet never lifts a cursed weapon: `YOU_HAVE_FAILED_TO_PICK_UP_S1` and the
/// item stays on the ground.
#[test]
fn a_pet_does_not_lift_a_cursed_weapon() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);
    world.data.cursed_weapons = data::CursedWeaponData::load_from(data::DIST_GAME).into();
    world.cursed_weapons = crate::game_loop::items::cursed_weapon::from_config(&world.data);
    let zariche = world.cursed_weapons[0].item_id;
    drain(&mut rx);

    let item = pet_lifts(&mut world, pet, zariche, 1, 0);

    assert!(
        world
            .objects
            .has_component::<model::components::commerce::GroundItem>(&item),
        "still on the ground"
    );
    assert!(
        drain(&mut rx).contains(&server_packets::system_message_with(
            server_packets::sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[server_packets::SmParam::ItemName(zariche)]
        ))
    );
}

/// `calcWeaponBaseValue`'s pet branch: the weapon's P./M.Atk, P.Atk speed,
/// critical rate, range and random damage add to the pet's bases. Mithril
/// Canine carries no `mAtkSpd`, and the port adds nothing for it (J, fixed:
/// Java adds the base again).
#[test]
fn a_pet_weapon_adds_to_the_pet_bases() {
    const PET_FANG: i32 = 3903;
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = PET_FANG;
    t.name = "Mithril Canine".into();
    t.kind = data::item_data::kinds::ItemKind::Weapon;
    t.body_part = data::item_data::SLOT_R_HAND;
    t.for_npc = true;
    world.data.item_data.insert_for_test(t);
    world.data.item_data.set_item_stats_for_test(
        PET_FANG,
        data::item_data::template::ItemStats {
            bonuses: vec![
                (Stat::PhysicalAttack, 16.0),
                (Stat::MagicalAttack, 14.0),
                (Stat::CriticalRate, 8.0),
                (Stat::PhysicalAttackSpeed, 277.0),
            ],
            atk_range: Some(40),
            random_damage: Some(10),
            ..Default::default()
        },
    );
    let pet = summoned_pet(&mut world);
    let fang = give_pet_item(&mut world, 7_600_101, PET_FANG, 1);
    let before = pcs(&world, pet);

    crate::game_loop::servitor::equip_pet_item(&mut world, OWNER, pet, fang);

    let after = pcs(&world, pet);
    assert_eq!(
        crate::game_loop::combat::attack::active_weapon_id(&world, pet),
        PET_FANG
    );
    // The bases go through the finalizers: `(level + 89) / 100` is 0.9 at
    // level 1, M.Atk takes its 2.2072nd power, and the critical rate is ×10.
    let near = |got: f64, want: f64| (got - want).abs() < 1e-6;
    assert!(
        near(after.p_atk - before.p_atk, 16.0 * 0.9),
        "P.Atk base + 16"
    );
    assert!(
        near(after.m_atk - before.m_atk, 14.0 * 0.9f64.powf(2.2072)),
        "M.Atk base + 14"
    );
    assert_eq!(after.p_atk_spd, before.p_atk_spd + 277);
    assert!(
        near(after.crit_hit - before.crit_hit, 80.0),
        "critical rate base + 8"
    );
    assert_eq!(after.atk_range, before.atk_range + 40);
    assert_eq!(after.random_dmg, before.random_dmg + 10);
    assert_eq!(
        after.m_atk_spd, before.m_atk_spd,
        "no mAtkSpd, nothing added"
    );
}
