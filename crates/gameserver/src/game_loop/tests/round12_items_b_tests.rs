//! Parity round 12, items B: `Item.isAvailable()` on the item rows, the
//! condition classes' `isPlayer()` gates, `Item.pickupMe`'s multisell reset
//! and the mana a newly created shadow item starts with.
//! (docs/salvation/parity-audit-2026-12-23-round12-items-b.md)

use super::*;
use crate::data::item_cond::{Cond, CondMessage, ItemCondition};
use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::template::ItemTemplate;
use crate::model::components::summons::ServitorOf;
use commons::network::PacketReader;

const ITEM_LIST: u8 = 0x11;
const INVENTORY_UPDATE: u8 = 0x21;
const PLAYER: i32 = 9900;
/// "Kamaelic Circlet": one `<cond>` block, `races="KAMAEL"`.
const KAMAELIC_CIRCLET: i32 = 9396;
const SWORD: i32 = 2551;
/// A plain (mask 0) item row: mask through the two protocol-140 bytes.
const ROW: usize = 43;
/// The "available" byte's offset inside a row.
const AVAILABLE_AT: usize = 40;

/// A Human holding a sword and the Kamaelic Circlet, on the real item data.
fn bag() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, KAMAELIC_CIRCLET, 1).unwrap();
    drain(&mut rx);
    (world, rx)
}

fn item_oid(world: &World, item_id: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .and_then(|inv| inv.first_of_item(item_id))
        .map(|it| it.object_id)
        .expect("held")
}

/// `(object id, available)` of `n` mask-0 rows, each behind `prefix` bytes.
fn rows(r: &mut PacketReader, n: usize, prefix: usize) -> Vec<(i32, u8)> {
    (0..n)
        .map(|_| {
            r.read_bytes(prefix);
            let row = r.read_bytes(ROW).expect("a whole row").to_vec();
            assert_eq!(row[0], 0, "a plain row, no mask blocks");
            let oid = i32::from_le_bytes(row[1..5].try_into().unwrap());
            (oid, row[AVAILABLE_AT])
        })
        .collect()
}

fn item_list_rows(out: &[Vec<u8>]) -> Vec<(i32, u8)> {
    let list = out
        .iter()
        .filter(|p| p[0] == ITEM_LIST)
        .nth(1)
        .expect("ItemList phase 2");
    let mut r = PacketReader::new(&list[1..]);
    assert_eq!(r.read_u8(), Some(2));
    let n = r.read_i32().unwrap() as usize;
    r.read_i32();
    rows(&mut r, n, 0)
}

fn inventory_update_rows(pkt: &[u8]) -> Vec<(i32, u8)> {
    let mut r = PacketReader::new(&pkt[1..]);
    r.read_bytes(1 + 4);
    let n = r.read_i32().unwrap() as usize;
    rows(&mut r, n, 2)
}

/// `AbstractItemPacket` writes `Item.isAvailable()`: the circlet's race gate
/// fails for a Human, so its row is red (0) and the sword's is not; for a
/// Kamael the same row is available.
#[test]
fn an_item_whose_conditions_fail_is_written_unavailable() {
    let (mut world, mut rx) = bag();
    let (sword, circlet) = (item_oid(&world, SWORD), item_oid(&world, KAMAELIC_CIRCLET));
    crate::game_loop::items::handle_request_item_list(&mut world, 1);
    let shown = item_list_rows(&drain(&mut rx));
    assert!(shown.contains(&(sword, 1)), "no conditions: available");
    assert!(shown.contains(&(circlet, 0)), "race gate fails: red");

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = crate::enums::Race::Kamael.ordinal();
    crate::game_loop::items::handle_request_item_list(&mut world, 1);
    let shown = item_list_rows(&drain(&mut rx));
    assert!(shown.contains(&(circlet, 1)), "a Kamael may wear it");
}

/// `InventoryUpdate` rows are `ItemInfo(Item)` too, so they carry the flag.
#[test]
fn an_inventory_update_row_carries_the_available_byte() {
    let (world, mut rx) = bag();
    let circlet = item_oid(&world, KAMAELIC_CIRCLET);
    let changes = inventory::modified_changes(&world, PLAYER, &[circlet]);
    inventory::send_inventory_update(&world, PLAYER, changes);
    let out = drain(&mut rx);
    let iu = out
        .iter()
        .find(|p| p[0] == INVENTORY_UPDATE)
        .expect("InventoryUpdate");
    assert_eq!(inventory_update_rows(iu), vec![(circlet, 0)]);
}

/// The enter-world lists go out before the player is in the world store, so
/// the red rows follow once spawned — and nothing follows when none is red.
#[test]
fn entering_the_world_resends_the_red_rows() {
    let (mut world, mut rx) = bag();
    let circlet = item_oid(&world, KAMAELIC_CIRCLET);
    crate::game_loop::items::conditions::on_enter_world(&world, PLAYER);
    let out = drain(&mut rx);
    let iu = out
        .iter()
        .find(|p| p[0] == INVENTORY_UPDATE)
        .expect("the red row is re-sent");
    assert_eq!(inventory_update_rows(iu), vec![(circlet, 0)]);

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = crate::enums::Race::Kamael.ordinal();
    crate::game_loop::items::conditions::on_enter_world(&world, PLAYER);
    assert!(drain(&mut rx).is_empty(), "nothing red, nothing sent");
}

fn gated(world: &mut World, item_id: i32, node: Cond) -> ItemTemplate {
    let t = ItemTemplate {
        item_id,
        name: format!("Gated {item_id}"),
        kind: ItemKind::Armor,
        body_part: crate::data::item_data::SLOT_HEAD,
        pre_conditions: vec![ItemCondition {
            node,
            message: CondMessage::Silent,
        }],
        ..ItemTemplate::for_test()
    };
    world.data.item_data.insert_for_test(t.clone());
    t
}

/// A summon of `PLAYER`'s, enough for `getActingPlayer()`/`isSummon()`.
fn summon(world: &mut World) -> i32 {
    const SUMMON: i32 = 7_700_001;
    add_test_npc(world, SUMMON, 12077, "Servitor", 5, 100, 0, 0);
    world.objects.add_components(
        &SUMMON,
        ServitorOf {
            owner_object_id: PLAYER,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    SUMMON
}

/// `Player.isFlyingMounted()` is a flying transform; a wyvern rider
/// (`isFlying()`) passes `flyMounted="false"`.
#[test]
fn a_wyvern_rider_is_not_fly_mounted() {
    let (mut world, _rx) = bag();
    let t = gated(&mut world, 8201, Cond::FlyMounted(false));
    let set = |world: &mut World, f: fn(&mut Player)| {
        f(world.objects.get_component_mut::<Player>(&PLAYER).unwrap());
    };
    set(&mut world, |p| p.mount_type = 2);
    assert!(items::check_condition(&world, PLAYER, &t, false), "wyvern");
    set(&mut world, |p| {
        p.mount_type = 0;
        p.transform_flying = true;
    });
    assert!(
        !items::check_condition(&world, PLAYER, &t, false),
        "a flying transform is fly-mounted"
    );
}

/// The residence and class conditions open with `effector.isPlayer()`, so a
/// pet fails them whatever its owner holds; `flyMounted` passes any
/// non-player.
#[test]
fn a_summon_does_not_borrow_its_owner_for_the_is_player_conditions() {
    let (mut world, _rx) = bag();
    let pet = summon(&mut world);
    let class = world
        .objects
        .get_component::<Player>(&PLAYER)
        .unwrap()
        .class_id;
    let clanless = gated(&mut world, 8202, Cond::HasClanHall(vec![0]));
    let no_castle = gated(&mut world, 8203, Cond::HasCastle(0));
    let classed = gated(&mut world, 8204, Cond::ClassIdRestriction(vec![class]));
    let grounded = gated(&mut world, 8205, Cond::FlyMounted(false));
    for t in [&clanless, &no_castle, &classed] {
        assert!(
            items::check_condition(&world, PLAYER, t, false),
            "the clanless owner of class {class} passes {}",
            t.item_id
        );
        assert!(
            !items::check_condition(&world, pet, t, false),
            "the pet fails {}",
            t.item_id
        );
    }
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .transform_flying = true;
    assert!(
        items::check_condition(&world, pet, &grounded, false),
        "`!effector.isPlayer()` passes the pet"
    );
}

/// `checkCondition`'s Olympiad gate sits inside `if (creature.isPlayer())`:
/// the owner's match does not bar a pet from a hero item.
#[test]
fn a_pet_is_not_held_to_its_owner_s_olympiad_match() {
    let (mut world, _rx) = bag();
    let pet = summon(&mut world);
    world.olympiad.in_mode.insert(PLAYER);
    // The hero id range, without the weapon's own `isHero` block: only the
    // Olympiad gate is under test.
    let mut hero = world.data.item_data.get(6611).expect("hero weapon").clone();
    hero.pre_conditions.clear();
    assert!(!items::check_condition(&world, PLAYER, &hero, false));
    assert!(items::check_condition(&world, pet, &hero, false));
}

/// `Item.pickupMe` drops a MaintainEnchantment multisell window; any other
/// window stays open.
#[test]
fn picking_up_closes_a_maintain_enchantment_multisell() {
    use crate::game_loop::items::ground_items;
    use crate::model::components::commerce::ActiveMultisell;
    let (mut world, _rx) = bag();
    for (list_id, maintain_enchantment) in [(901, true), (902, false)] {
        world
            .data
            .multisells
            .insert_for_test(crate::data::multisell_data::MultisellList {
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
        let ground = ground_items::spawn_ground_item(
            &mut world,
            SWORD,
            1,
            0,
            0,
            0,
            0,
            0,
            ground_items::DropSource::Npc,
        );
        ground_items::pickup_ground_item(&mut world, 1, PLAYER, ground);
        assert_eq!(
            !world.objects.has_component::<ActiveMultisell>(&PLAYER),
            closes,
            "list {list_id}"
        );
    }
}

/// A new `Item` stamps `_mana = template.getDuration()`: a shadow item sent
/// by system mail starts with its mana instead of being permanent.
#[test]
fn a_mailed_shadow_item_starts_with_its_mana() {
    let (mut world, _rx) = bag();
    let (shadow, duration) = world
        .data
        .item_data
        .all()
        .find(|t| t.duration > 0)
        .map(|t| (t.item_id, t.duration))
        .expect("the dist ships shadow items");
    assert!(crate::game_loop::mail::send_system_mail(
        &mut world,
        PLAYER,
        "s".into(),
        "t".into(),
        crate::model::mail::MailType::Regular,
        (shadow, 1),
    ));
    let mana = world
        .mail
        .attachments
        .values()
        .flat_map(|inv| inv.items())
        .find(|it| it.item_id == shadow)
        .map(|it| it.mana_left);
    assert_eq!(mana, Some(duration));
}
