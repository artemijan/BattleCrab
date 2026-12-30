//! My Teleports (`Player.teleportBookmark*`, Ex `0x4E`,
//! `AddTeleportBookmarkSlot`, `CanBookmarkAddSlot`), from Salvation's Java.

use super::*;
use crate::game_loop::character::bookmarks;
use crate::game_loop::client::dispatch::on_packet;
use data::model::skill::condition::SkillCondition;
use data::model::skill::effects::SkillEffect;
use network::client_packets as cp;
use network::server_packets::sm_ids;

const ME: i32 = 3001;
const BOOK: i32 = 13015;
const SCROLL: i32 = 13016;
const FLAG: i32 = 20033;
/// `ExGetBookMarkInfoPacket`.
const INFO: i16 = 0x85;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, ME, 1000, 2000);
    for id in [BOOK, SCROLL, FLAG] {
        let t = dist::items().get(id).unwrap().clone();
        world.data.item_data.insert_for_test(t);
    }
    world.cfg.general.bookmark_consume_item_id = FLAG;
    (world, rx)
}

fn player(world: &World) -> &Player {
    world.objects.get_component::<Player>(&ME).unwrap()
}

fn give(world: &mut World, item_id: i32, count: i64) {
    inventory::add_inventory_item(world, ME, item_id, count);
}

fn count(world: &World, item_id: i32) -> i64 {
    inventory::count_of(world, ME, item_id)
}

fn request(world: &mut World, sub: i32, f: impl FnOnce(&mut PacketWriter)) {
    let mut w = PacketWriter::new();
    w.write_i32(sub);
    f(&mut w);
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::EX_BOOKMARK_PACKET, &w.into_bytes()),
    );
}

fn save(world: &mut World, name: &str, icon: i32, tag: &str) {
    request(world, 1, |w| {
        w.write_string(name);
        w.write_i32(icon);
        w.write_string(tag);
    });
}

fn go(world: &mut World, id: i32) {
    request(world, 4, |w| w.write_i32(id));
}

/// The book adds three slots, sends the window and its line; the condition
/// refuses once three more would pass 18.
#[test]
fn the_book_adds_slots_up_to_eighteen() {
    let (mut world, mut rx) = world();
    let book = Skill {
        id: 90_587,
        effects: vec![SkillEffect::AddTeleportBookmarkSlot { amount: 3 }],
        ..Default::default()
    };
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .bookmark_slot = 2;
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, ME, ME, &book);
    assert_eq!(player(&world).bookmark_slot, 5);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, INFO)));
    assert!(has_sm(
        &out,
        sm_ids::THE_NUMBER_OF_MY_TELEPORTS_SLOTS_HAS_BEEN_INCREASED
    ));

    let cond = [SkillCondition::CanBookmarkAddSlot { slots: 3 }];
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .bookmark_slot = 15;
    assert!(crate::game_loop::skills::conditions::check_for_test(
        &world, ME, ME, &cond
    ));
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .bookmark_slot = 16;
    assert!(!crate::game_loop::skills::conditions::check_for_test(
        &world, ME, ME, &cond
    ));
}

/// Saving needs a free slot and a My Teleport Flag, spends the flag, and
/// stores the spot under the lowest free id; the window lists it.
#[test]
fn saving_a_location() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    save(&mut world, "Home", 1, "H");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_NO_SPACE_TO_SAVE_THE_TELEPORT_LOCATION
    ));

    bookmarks::add_slots(&mut world, ME, 3);
    drain(&mut rx);
    save(&mut world, "Home", 1, "H");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_BOOKMARK_THIS_LOCATION_BECAUSE_YOU_DO_NOT_HAVE_A_MY_TELEPORT_FLAG
    ));
    assert!(player(&world).bookmarks.is_empty());

    give(&mut world, FLAG, 2);
    drain(&mut rx);
    save(&mut world, "Home", 1, "H");
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S1_DISAPPEARED));
    let info = out.iter().find(|p| is_ex(p, INFO)).expect("the window");
    // dummy, slots, count.
    assert_eq!(&info[3..15], &[0, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(count(&world, FLAG), 1);
    let b = &player(&world).bookmarks[&1];
    assert_eq!(
        (b.x, b.y, b.name.as_str(), b.tag.as_str()),
        (1000, 2000, "Home", "H")
    );

    // Modify renames; delete frees id 1 for the next save.
    request(&mut world, 2, |w| {
        w.write_i32(1);
        w.write_string("Town");
        w.write_i32(4);
        w.write_string("T");
    });
    assert_eq!(player(&world).bookmarks[&1].name, "Town");
    assert_eq!(player(&world).bookmarks[&1].icon, 4);
    give(&mut world, FLAG, 1);
    save(&mut world, "Second", 2, "");
    request(&mut world, 3, |w| w.write_i32(1));
    assert!(!player(&world).bookmarks.contains_key(&1));
    save(&mut world, "Third", 3, "");
    assert_eq!(player(&world).bookmarks[&1].name, "Third");
    assert_eq!(player(&world).bookmarks[&2].name, "Second");
}

/// Going spends a scroll and teleports; with no scroll it refuses. F44: an
/// unknown id neither takes the scroll nor says it disappeared.
#[test]
fn going_to_a_location() {
    let (mut world, mut rx) = world();
    bookmarks::add_slots(&mut world, ME, 3);
    world.cfg.general.bookmark_consume_item_id = 0;
    crate::game_loop::character::bookmarks::add(&mut world, ME, 5000, 6000, 0, 1, "", "Far");
    assert!(player(&world).bookmarks.contains_key(&1));

    drain(&mut rx);
    go(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_TELEPORT_BECAUSE_YOU_DO_NOT_HAVE_A_TELEPORT_ITEM
    ));

    give(&mut world, SCROLL, 2);
    drain(&mut rx);
    go(&mut world, 7);
    assert!(!has_sm(&drain(&mut rx), sm_ids::S1_DISAPPEARED));
    assert_eq!(count(&world, SCROLL), 2);

    go(&mut world, 1);
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_DISAPPEARED));
    assert_eq!(count(&world, SCROLL), 1);
    let pos = world.objects.get_component::<Position>(&ME).unwrap();
    assert_eq!((pos.x, pos.y), (5000, 6000));
}

/// `teleportBookmarkCondition` refuses in combat and when dead, before any
/// item is looked at.
#[test]
fn combat_and_death_refuse() {
    let (mut world, mut rx) = world();
    bookmarks::add_slots(&mut world, ME, 3);
    give(&mut world, FLAG, 1);
    world.objects.add_components(
        &ME,
        model::components::combat::AttackState {
            attack_end_tick: 0,
            stance_until_tick: world.tick + 150,
            swing_seq: 0,
            finish_cancelled: false,
            auto_attacking: true,
        },
    );
    drain(&mut rx);
    save(&mut world, "Home", 1, "");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_DURING_A_BATTLE
    ));
    assert!(player(&world).bookmarks.is_empty());

    world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&ME)
        .unwrap()
        .stance_until_tick = 0;
    world.objects.get_component_mut::<Vitals>(&ME).unwrap().dead = true;
    go(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_WHILE_YOU_ARE_DEAD
    ));
    assert_eq!(count(&world, FLAG), 1);
}

/// A `ConditionZone` declaring `NoBookmark`: saving there says "cannot reach
/// this area", going from there "cannot use in this area", and neither spends
/// its item. The zone without the flag allows both.
#[test]
fn no_bookmark_zones_refuse() {
    use data::zone_data::{ConditionZoneParams, ZoneKind};
    let (mut world, mut rx) = world();
    bookmarks::add_slots(&mut world, ME, 3);
    give(&mut world, FLAG, 2);
    give(&mut world, SCROLL, 1);
    insert_zone(&mut world, ZoneKind::Condition, 5000, 6000, 5000, 6000);
    set_position(&mut world, ME, (5500, 5500, 0));
    save(&mut world, "Before", 1, "");
    assert!(
        player(&world).bookmarks.contains_key(&1),
        "a zone without the flag"
    );
    assert_eq!(count(&world, FLAG), 1);

    let mut lair = world
        .data
        .zone_data
        .zones_at(5500, 5500, 0)
        .next()
        .expect("the zone")
        .clone();
    lair.condition = Some(ConditionZoneParams {
        no_bookmark: true,
        ..Default::default()
    });
    world.data.zone_data.insert(lair);
    drain(&mut rx);
    save(&mut world, "Lair", 1, "");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_TO_REACH_THIS_AREA
    ));
    go(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_IN_THIS_AREA
    ));
    assert_eq!(player(&world).bookmarks.len(), 1);
    assert_eq!((count(&world, FLAG), count(&world, SCROLL)), (1, 1));
}
