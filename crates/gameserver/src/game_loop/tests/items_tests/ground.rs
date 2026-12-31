//! Dropping and picking up: where an item lands, the refusals (range, zone,
//! casting, bound, seated), and how long it survives on the ground.

use super::*;
use crate::game_loop::items::ground_items::{
    DropSource, drop_item_from_npc, ground_item_view, pickup_ground_item, spawn_ground_item,
};
use commons::number::ToNumber;
use data::item_data::kinds::ItemKind;
use data::item_data::template::{ItemTemplate, TradeFlags};
use data::model::components::commerce::GroundItem;
use network::server_packets::sm_ids;

const PLAYER: i32 = 9200;
const ADENA: i32 = 57;
/// Not stackable, so each one is an instance of its own.
const SWORD: i32 = 50_001;
const HERB: i32 = 50_002;

/// Where the drop tests aim: within `RequestDropItem`'s 150/50 box of the
/// dummy character's `(1, 2, 3)`, the way a real client's cursor position is.
const DROP_AT: (i32, i32, i32) = (61, 72, 13);

/// A plain user in game as client 1, with adena, a sword and a herb known.
fn ground_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    insert_adena_template(&mut world);
    let items = &mut world.data.item_data;
    items.insert_for_test(gear(SWORD, ItemKind::Weapon, data::item_data::SLOT_R_HAND));
    items.insert_for_test(ItemTemplate {
        ex_immediate_effect: true,
        ..gear(HERB, ItemKind::Etc, data::item_data::SLOT_NONE)
    });
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

/// Give the player `count` of `item_id`; its object id in the bag.
fn give(world: &mut World, item_id: i32, count: i64) -> i32 {
    inventory::add_inventory_item(world, PLAYER, item_id, count).expect("given");
    item_oid(world, PLAYER, item_id)
}

/// `RequestDropItem` at [`DROP_AT`]; the object id the ground item gets.
fn drop_here(world: &mut World, bag_oid: i32, count: i64) -> i32 {
    let ground_oid = world.next_npc_object_id;
    let (x, y, z) = DROP_AT;
    on_packet(world, 1, &drop_packet_for(bag_oid, count, x, y, z));
    ground_oid
}

/// Whether the item lies on the ground; the region index must agree.
fn on_ground(world: &World, ground_oid: i32) -> bool {
    let lies = world.objects.has_component::<GroundItem>(&ground_oid);
    let indexed = world
        .ground_item_regions
        .values()
        .flatten()
        .any(|&id| id == ground_oid);
    assert_eq!(lies, indexed, "the region index");
    lies
}

/// Giving adena (the item-creation menu's "Create Coin", quest rewards) sends
/// the adena counter (`ExAdenaInvenCount` 0x13E) and weight bar
/// (`ExUserInfoInvenWeight` 0x166) alongside the `InventoryUpdate`, matching
/// Java `Player.sendInventoryUpdate` — so the status-bar adena refreshes. The
/// bare-InventoryUpdate path left it stale.
#[test]
fn giving_adena_refreshes_the_adena_counter() {
    let (mut world, mut rx) = ground_world();

    inventory::give_item_with_earned_message(&mut world, 1, PLAYER, ADENA, 100_000);

    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| is_ex(p, 0x13E)),
        "ExAdenaInvenCount (status-bar adena) sent"
    );
    assert!(
        pkts.iter().any(|p| is_ex(p, 0x166)),
        "ExUserInfoInvenWeight sent"
    );
    assert_eq!(adena_of(&world, PLAYER), 100_000, "adena actually added");
}

/// `Player.addAdena`: a gain past `MaxAdena` earns what fits and then says
/// the purse is full; a gain with no room says "failed to earn".
#[test]
fn adena_past_the_cap_earns_what_fits_then_fails() {
    let (mut world, mut rx) = ground_world();
    world.cfg.character.max_adena = 1_000;
    give(&mut world, ADENA, 900);
    drain(&mut rx);

    inventory::give_item_with_earned_message(&mut world, 1, PLAYER, ADENA, 500);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert!(has_sm(
        &out,
        sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT
    ));
    assert_eq!(adena_of(&world, PLAYER), 1_000);

    inventory::give_item_with_earned_message(&mut world, 1, PLAYER, ADENA, 10);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_FAILED_TO_EARN_S1_ADENA));
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert_eq!(adena_of(&world, PLAYER), 1_000);
}

/// Drop → the item leaves the inventory and becomes a `GroundItem` world entity
/// (`DropItem` broadcast) **where the client asked**, not at the player's feet:
/// Java reads `_x/_y/_z` off the packet and hands them to `Player.dropItem` →
/// `Item.dropMe`. A click (`Action`) picks it back up.
#[test]
fn drop_and_pickup_ground_item() {
    let (mut world, mut rx) = ground_world();
    let adena = give(&mut world, ADENA, 1000);
    drain(&mut rx);

    let ground = drop_here(&mut world, adena, 400);
    assert_eq!(adena_of(&world, PLAYER), 600, "400 left the inventory");
    let g = world.comp::<GroundItem>(ground);
    assert_eq!((g.item_id, g.count), (ADENA, 400));
    assert!(on_ground(&world, ground));
    assert_eq!(at(&world, ground), DROP_AT, "the requested point");
    assert_ne!(at(&world, PLAYER), DROP_AT, "not the player's own");
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::DROP_ITEM),
        "DropItem broadcast"
    );

    // The stack landed ~90 units out, so the click only starts the approach:
    // `thinkPickUp` lifts it on arrival.
    send(&mut world, 1, cop::ACTION, action_body(ground, 0));
    advance_world(&mut world, 300);
    assert_eq!(adena_of(&world, PLAYER), 1000, "adena back in the bag");
    assert!(!on_ground(&world, ground), "ground item removed");
}

/// An enchanted weapon keeps its `+N` across drop → pickup. Java moves the same
/// `Item` instance between containers; this port mints a fresh one on the give
/// path, and once silently returned a `+7` weapon at `+0`.
///
/// `Player.doPickupItem` says "Attention: $c1 has picked up +$s2 $s3." to the
/// picker and onlookers, and the picker's own line is `addItem(PICKUP, item)`'s
/// "You have obtained +$s1 $s2.", not the quest reward's "You have earned …".
#[test]
fn an_enchanted_weapon_keeps_its_level_and_is_announced_when_picked_up() {
    let (mut world, mut rx) = ground_world();
    let sword = give(&mut world, SWORD, 1);
    world.bag_mut(PLAYER).set_item_enchant(sword, 7);

    let ground = drop_here(&mut world, sword, 1);
    assert!(inv_item(&world, PLAYER, SWORD).is_none(), "dropped");
    assert_eq!(
        world.comp::<GroundItem>(ground).enchant,
        7,
        "the drop side records the enchant"
    );
    drain(&mut rx);

    send(&mut world, 1, cop::ACTION, action_body(ground, 0));
    advance_world(&mut world, 300);
    let sword = item_oid(&world, PLAYER, SWORD);
    assert_eq!(
        enchant_level(&world, PLAYER, sword),
        Some(7),
        "and the pickup restores it"
    );
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2_S3));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_A_S1_S2));
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1));
}

/// `doPickupItem` refuses with "Your inventory is full." when the item would
/// need a slot the bag does not have (outside a party, or under finders
/// keepers), and leaves it on the ground.
#[test]
fn a_full_bag_refuses_the_pickup() {
    let (mut world, mut rx) = ground_world();
    let sword = give(&mut world, SWORD, 1);
    let ground = drop_here(&mut world, sword, 1);
    drain(&mut rx);
    // No room for one more non-quest item.
    world.cfg.character.inventory_max_no_dwarf = 0;
    world.cfg.character.inventory_max_dwarf = 0;
    world.cfg.character.inventory_max_gm = 0;

    pickup_ground_item(&mut world, 1, PLAYER, ground);
    assert!(has_sm(&drain(&mut rx), sm_ids::YOUR_INVENTORY_IS_FULL));
    assert!(on_ground(&world, ground), "still on the ground");
}

/// Every refusal of `RequestDropItem` tells the client why, leaves the item in
/// the bag and puts nothing on the ground.
#[test]
fn a_refused_drop_keeps_the_item() {
    const WIND_STRIKE: i32 = 1177;
    struct Case {
        label: &'static str,
        item_id: i32,
        held: i64,
        count: i64,
        spot: (i32, i32, i32),
        prepare: fn(&mut World, i32),
        told: i16,
        text: Option<&'static str>,
    }
    fn nothing(_: &mut World, _: i32) {}
    let adena = Case {
        label: "",
        item_id: ADENA,
        held: 100,
        count: 100,
        spot: DROP_AT,
        prepare: nothing,
        told: sm_ids::THAT_ITEM_CANNOT_BE_DISCARDED,
        text: None,
    };
    let sword = Case {
        item_id: SWORD,
        held: 1,
        count: 1,
        ..adena
    };
    let cases = [
        // `!player.isInsideRadius2D(_x, _y, 0, 150)`: a client could post
        // items across the map from where it stands.
        Case {
            label: "400 units away",
            spot: (401, 2, 3),
            told: sm_ids::YOU_CANNOT_DISCARD_SOMETHING_THAT_FAR_AWAY_FROM_YOU,
            ..adena
        },
        // `Math.abs(_z - player.getZ()) > 50`: near enough in 2D.
        Case {
            label: "303 units below",
            spot: (11, 12, -300),
            told: sm_ids::YOU_CANNOT_DISCARD_SOMETHING_THAT_FAR_AWAY_FROM_YOU,
            ..adena
        },
        // `player.isInsideZone(ZoneId.NO_ITEM_DROP)` (`no_drop_item.xml`).
        Case {
            label: "in a no-drop zone",
            prepare: |world, _| {
                let everywhere = Territory {
                    form: data::spawn_data::ZoneForm::Cuboid {
                        x1: -1000,
                        x2: 1000,
                        y1: -1000,
                        y2: 1000,
                    },
                    min_z: -1000,
                    max_z: 1000,
                };
                world.data.zone_data.insert(data::zone_data::Zone {
                    condition: Some(data::zone_data::ConditionZoneParams {
                        no_item_drop: true,
                        no_bookmark: false,
                    }),
                    ..test_zone(data::zone_data::ZoneKind::Condition, everywhere)
                });
            },
            ..adena
        },
        // "Do not drop items when casting known skills to avoid exploits":
        // the line names the skill.
        Case {
            label: "casting a known skill",
            prepare: |world, _| {
                world
                    .data
                    .skill_data
                    .insert_name_for_test(WIND_STRIKE, "Wind Strike");
                world.comp_mut::<SkillBook>(PLAYER).0.insert(WIND_STRIKE, 1);
                let cast = Casting(cast_of(WIND_STRIKE, 0));
                world.objects.add_components(&PLAYER, cast);
            },
            told: sm_ids::S1_2,
            text: Some("You cannot drop an item while casting Wind Strike."),
            ..adena
        },
        // `_count > item.getCount()` refuses, it does not clamp: a forged
        // count must not walk away with the whole stack.
        Case {
            label: "more than is held",
            count: 500,
            ..adena
        },
        // `is_dropable="false"`, as the bound reward boxes have it.
        Case {
            label: "a bound item",
            prepare: |world, _| {
                let bound = ItemTemplate {
                    trade_flags: TradeFlags {
                        dropable: false,
                        ..Default::default()
                    },
                    ..world.data.item_data.get(SWORD).unwrap().clone()
                };
                world.data.item_data.insert_for_test(bound);
            },
            ..sword
        },
        // `Item.isDropable()` at `AltAllowAugmentTrade = False`.
        Case {
            label: "an augmented item",
            prepare: |world, oid| world.bag_mut(PLAYER).set_augmentation(oid, 0, 111, 222),
            told: sm_ids::THE_AUGMENTED_ITEM_CANNOT_BE_DISCARDED,
            ..sword
        },
        // `Item.isDropable()` ends with `getVisualId() == 0`.
        Case {
            label: "an item wearing another's look",
            prepare: |world, oid| {
                world.bag_mut(PLAYER).set_item_appearance(
                    oid,
                    model::inventory::ItemAppearance {
                        visual_id: 2,
                        stone_id: 0,
                        life_time: 0,
                    },
                );
            },
            ..sword
        },
    ];
    for case in cases {
        let label = case.label;
        let (mut world, mut rx) = ground_world();
        let oid = give(&mut world, case.item_id, case.held);
        (case.prepare)(&mut world, oid);
        let ground = world.next_npc_object_id;
        drain(&mut rx);

        let (x, y, z) = case.spot;
        on_packet(&mut world, 1, &drop_packet_for(oid, case.count, x, y, z));

        assert_eq!(
            item_count(&world, PLAYER, case.item_id),
            case.held,
            "{label}: still held"
        );
        assert!(!on_ground(&world, ground), "{label}: on the ground");
        let out = drain(&mut rx);
        assert!(has_sm(&out, case.told), "{label}: told");
        if let Some(text) = case.text {
            assert_eq!(texts(&out), [text], "{label}");
        }
    }
}

/// With `AltAllowAugmentTrade = True` an augmented item drops like any other.
#[test]
fn an_augmented_item_drops_when_augment_trade_is_allowed() {
    let (mut world, _rx) = ground_world();
    world.cfg.character.alt_allow_augment_trade = true;
    let sword = give(&mut world, SWORD, 1);
    world.bag_mut(PLAYER).set_augmentation(sword, 0, 111, 222);
    let ground = drop_here(&mut world, sword, 1);
    assert!(inv_item(&world, PLAYER, SWORD).is_none(), "left the bag");
    assert!(on_ground(&world, ground));
}

/// Java never lifts a ground item on the click itself: `ItemAction` only sets
/// `AI_INTENTION_PICK_UP`, `CreatureAI.onIntentionPickUp` fires `moveToPawn`,
/// and `Player.doPickupItem` runs later from `PlayerAI.thinkPickUp` — once
/// `maybeMoveToPawn(target, 36)` reports the walk has arrived. So clicking loot
/// across the field must walk the character over, not teleport the item into
/// the bag.
#[test]
fn distant_ground_item_is_walked_to_before_pickup() {
    let (mut world, mut rx) = ground_world();
    let start = *world.position(PLAYER);

    // 500 units away — far outside `maybeMoveToPawn`'s 36 + collision radius.
    let item_oid = spawn_ground_item(
        &mut world,
        ADENA,
        400,
        0,
        start.x + 500,
        start.y,
        start.z,
        0,
        DropSource::Npc,
    );
    assert_eq!(adena_of(&world, PLAYER), 0, "no adena to start with");
    drain(&mut rx);

    // The click starts the approach and nothing else.
    handle_action(&mut world, 1, &action_body(item_oid, 0));
    assert_eq!(
        adena_of(&world, PLAYER),
        0,
        "the click alone must not pick it up"
    );
    assert!(
        on_ground(&world, item_oid),
        "the item is still on the ground"
    );
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&PLAYER).copied(),
            Some(Intent(model::PlayerIntent::PickUp { item_object_id })) if item_object_id == item_oid
        ),
        "AI_INTENTION_PICK_UP is set"
    );
    assert!(
        world.objects.has_component::<Movement>(&PLAYER),
        "and the character is walking to it (moveToPawn)"
    );
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::MOVE_TO_PAWN),
        "MoveToPawn broadcast"
    );

    // Walk it out: `thinkPickUp` lifts the item on the tick it arrives.
    advance_world(&mut world, 300);
    assert_eq!(adena_of(&world, PLAYER), 400, "picked up on arrival");
    assert!(!on_ground(&world, item_oid), "ground item removed");
    assert!(
        !world.objects.has_component::<Intent>(&PLAYER),
        "thinkPickUp's setIntention(AI_INTENTION_IDLE) clears the intention"
    );
    let end = *world.position(PLAYER);
    assert!(
        f64::from(end.x - start.x).hypot(f64::from(end.y - start.y)) > 400.0,
        "the character actually travelled to the loot"
    );
}

/// `CreatureAI.onIntentionPickUp`'s REST branch: a seated player's click on
/// loot is refused outright with a bare `ActionFailed` — no walk is started
/// and the item stays put.
#[test]
fn seated_player_cannot_pick_up() {
    let (mut world, mut rx) = ground_world();
    let start = *world.position(PLAYER);
    world.player_mut(PLAYER).sitting = true;
    // At the player's feet, so only the REST gate can refuse it.
    let item_oid = spawn_ground_item(
        &mut world,
        ADENA,
        400,
        0,
        start.x,
        start.y,
        start.z,
        0,
        DropSource::Npc,
    );
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(item_oid, 0));
    assert!(
        on_ground(&world, item_oid),
        "loot stays on the floor while seated"
    );
    assert!(
        !world.objects.has_component::<Intent>(&PLAYER),
        "no pick-up intention is started"
    );
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::ACTION_FAIL),
        "clientActionFailed"
    );
}

/// How long an item stays on the ground (`ItemsAutoDestroyTaskManager`).
///
/// Whether it is ever swept depends on who dropped it. `Npc.dropItem` tests
/// `(AUTODESTROY_ITEM_AFTER > 0 && !hasExImmediateEffect()) ||
/// (HERB_AUTO_DESTROY_TIME > 0 && hasExImmediateEffect())`: either clock stands
/// on its own. `Player.dropItem` wants `AutoDestroyDroppedItemAfter > 0` and
/// `DestroyPlayerDroppedItem` for every item, herbs included. The delay is then
/// the item's own `auto_destroy_time`, else the herb's, else the ordinary one.
#[test]
fn ground_items_are_swept_on_their_own_clocks() {
    const ORDINARY: u64 = 600;
    const HERB_TIME: u64 = 60;
    #[derive(Clone, Copy, PartialEq)]
    enum By {
        Player,
        Npc,
    }
    // Label, item, dropped by, AutoDestroyDroppedItemAfter,
    // DestroyPlayerDroppedItem, its own time (s), and when it goes (s).
    type Row = (&'static str, i32, By, u64, bool, Option<u64>, Option<u64>);
    #[rustfmt::skip]
    let rows: [Row; 11] = [
        ("a player's drop", ADENA, By::Player, ORDINARY, true, None, Some(ORDINARY)),
        ("a player's drop, flag off (the dist)", ADENA, By::Player, ORDINARY, false, None, None),
        ("an NPC's drop, whatever the player flag", ADENA, By::Npc, ORDINARY, false, None, Some(ORDINARY)),
        ("an NPC's drop, destroyer off", ADENA, By::Npc, 0, false, None, None),
        ("an NPC's herb", HERB, By::Npc, ORDINARY, false, None, Some(HERB_TIME)),
        ("an NPC's herb, destroyer off", HERB, By::Npc, 0, false, None, Some(HERB_TIME)),
        ("a player's herb", HERB, By::Player, ORDINARY, true, None, Some(HERB_TIME)),
        ("a player's herb, flag off", HERB, By::Player, ORDINARY, false, None, None),
        ("a player's herb, destroyer off", HERB, By::Player, 0, true, None, None),
        ("an item with its own time", ADENA, By::Npc, ORDINARY, false, Some(10), Some(10)),
        ("an item with its own time, destroyer off", ADENA, By::Npc, 0, false, Some(10), None),
    ];
    for (label, item_id, by, ordinary, player_flag, own, goes_after) in rows {
        let (mut world, _rx) = ground_world();
        let general = &mut world.cfg.general;
        general.autodestroy_item_after = ordinary;
        general.destroy_dropped_player_item = player_flag;
        general.herb_auto_destroy_time = HERB_TIME;
        world.data.item_data.insert_side_flags_for_test(
            item_id,
            true,
            false,
            own.map(|s| s.to_i32() * 1000),
        );
        let ground = if by == By::Player {
            let oid = give(&mut world, item_id, 1);
            drop_here(&mut world, oid, 1)
        } else {
            spawn_ground_item(&mut world, item_id, 1, 0, 100, 200, 0, 0, DropSource::Npc)
        };

        // Just short of its time, or of twice the longest, it still lies there.
        world.tick += goes_after.unwrap_or(2 * ORDINARY) * 10 - 1;
        apply_due_tasks(&mut world);
        assert!(on_ground(&world, ground), "{label}: too early");
        world.tick += 51; // the next 5 s sweep beat
        apply_due_tasks(&mut world);
        assert_eq!(on_ground(&world, ground), goes_after.is_none(), "{label}");
    }
}

/// `SpawnItem`/`DropItem` end with `getAugmentation() != null` and
/// `getSpecialAbilities().size()`: a player's dropped instance keeps both, a
/// new item writes 0 and 0.
#[test]
fn a_dropped_instance_shows_its_augment_and_soul_crystals() {
    let (mut world, ..) = admin_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let ground = spawn_ground_item(&mut world, 2551, 1, 0, 100, 200, -3000, 0, DropSource::Npc);
    let view = ground_item_view(&world, ground).unwrap();
    assert!(!view.augmented);
    assert_eq!(view.special_abilities, 0);

    let mut carried = model::inventory::ItemInstance::detached(ground, 2551, 1, 0);
    carried.augment_option1 = 111;
    carried.ensoul_options = [0, 77];
    carried.ensoul_special_option = 88;
    world.comp_mut::<GroundItem>(ground).carried = Some(carried);
    let view = ground_item_view(&world, ground).unwrap();
    assert!(view.augmented);
    assert_eq!(view.special_abilities, 1, "the regular slots only");
    let pkt = server_packets::spawn_item(&view);
    assert_eq!(pkt[pkt.len() - 2..], [1, 1]);
}

/// `Npc.dropItem(creature, …)` → `DropProtection.protect(creature)`: for 15 s
/// only the killer and the killer's party may pick the drop up — even with
/// `AutoLoot` on, where `createItem` sets no owner at all. Then it is anyone's.
#[test]
fn an_npc_drop_is_protected_for_the_killers_party_for_15_seconds() {
    const LOOT: i32 = 50_003;
    const NPC: i32 = 91_702;
    const STRANGER: i32 = 9201;
    const MATE: i32 = 9202;
    let (mut world, _killer_rx) = ground_world();
    world.cfg.character.auto_loot = true;
    add_quest_items(&mut world, &[(LOOT, "Loot", false)]);
    add_test_npc(&mut world, NPC, 20001, "Monster", 10, 0, 0, 0);
    let mut stranger_rx = ingame_player(&mut world, 2, STRANGER, 0, 0, 0);
    let _mate_rx = ingame_player(&mut world, 3, MATE, 0, 0, 0);
    make_party(
        &mut world,
        &[PLAYER, MATE],
        data::model::party::LootRule::FindersKeepers,
    );
    let drop_loot = |world: &mut World| {
        world.force_rolls([70, 70]); // the landing spot
        drop_item_from_npc(world, NPC, LOOT, 1, PLAYER).expect("the drop")
    };
    let mut stranger_takes = |world: &mut World, ground: i32| {
        drain(&mut stranger_rx);
        pickup_ground_item(world, 2, STRANGER, ground);
        let refused = has_sm(
            &drain(&mut stranger_rx),
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
        );
        (count_of_item(world, STRANGER, LOOT), refused)
    };

    let ground = drop_loot(&mut world);
    let g = world.comp::<GroundItem>(ground);
    assert_eq!(g.owner_id, 0, "AutoLoot on: createItem names no owner");
    assert_eq!(
        (g.protect_owner, g.protect_until_tick),
        (PLAYER, world.tick + 150)
    );
    assert_eq!(stranger_takes(&mut world, ground), (0, true), "at once");
    pickup_ground_item(&mut world, 3, MATE, ground);
    assert_eq!(count_of_item(&world, MATE, LOOT), 1, "the party mate may");

    let ground = drop_loot(&mut world);
    world.tick += 149;
    assert_eq!(stranger_takes(&mut world, ground), (0, true), "14.9 s");
    world.tick += 1;
    assert_eq!(stranger_takes(&mut world, ground), (1, false), "15 s");
}

/// `Item.pickupMe` drops a `MaintainEnchantment` multisell window; any other
/// window stays open.
#[test]
fn picking_up_closes_a_maintain_enchantment_multisell() {
    use data::model::components::commerce::ActiveMultisell;
    let (mut world, _rx) = ground_world();
    for (list_id, maintain_enchantment) in [(901, true), (902, false)] {
        world
            .data
            .multisells
            .insert_for_test(data::multisell_data::MultisellList {
                list_id,
                is_chance_multisell: false,
                apply_taxes: false,
                maintain_enchantment,
                ingredient_multiplier: 1.0,
                product_multiplier: 1.0,
                entries: Vec::new(),
                npcs_allowed: None,
            });
    }
    for (list_id, closes) in [(901, true), (902, false)] {
        world.objects.add_components(
            &PLAYER,
            ActiveMultisell {
                list_id,
                npc_oid: 0,
                tax_rate: 0.0,
                rows: Vec::new(),
            },
        );
        let ground = spawn_ground_item(&mut world, SWORD, 1, 0, 0, 0, 0, 0, DropSource::Npc);
        pickup_ground_item(&mut world, 1, PLAYER, ground);
        assert_eq!(
            !world.objects.has_component::<ActiveMultisell>(&PLAYER),
            closes,
            "list {list_id}"
        );
    }
}

/// An NPC's drop keeps its real drop time even with no decay armed
/// (`setProtected(false)`); only a protected player drop stores -1.
#[test]
fn an_npc_drop_keeps_its_stamp() {
    let (mut world, _rx) = ground_world();
    world.cfg.general.autodestroy_item_after = 0;
    world.cfg.general.herb_auto_destroy_time = 0;
    world.cfg.general.destroy_dropped_player_item = false;
    let mut stamp = |source: DropSource| {
        let oid = spawn_ground_item(&mut world, ADENA, 1, 0, 0, 0, 0, 0, source);
        world.comp::<GroundItem>(oid).drop_time_ms
    };
    assert!(stamp(DropSource::Npc) > 0, "a real stamp, not -1");
    assert_eq!(stamp(DropSource::Player), -1, "a protected player drop");
}
